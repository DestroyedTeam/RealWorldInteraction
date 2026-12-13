//! Single-IPC batched macOS AX attribute reader (`RWI-PROP-20261210-001`).
//!
//! Uses Apple's public `AXUIElementCopyMultipleAttributeValues(options = 0)` to
//! fetch non-sensitive scalar and geometry attributes in one Mach IPC round-trip,
//! automatically falling back to single-attribute reads when an accessibility
//! provider does not support batching. `AXValue` is strictly excluded from the
//! batch list so secure or unclassified text fields are never pre-read before
//! `TextClass::classify`.
use super::*;
use core_foundation::{array::CFArray, base::TCFType, string::CFString};

/// Apple SDK `AXValue.h`: `kAXValueTypeAXError = 5`.
pub(super) const AX_VALUE_TYPE_AX_ERROR: u32 = 5;
/// Apple SDK `AXError.h`: `kAXErrorInvalidUIElement = -25202`.
pub(super) const AX_ERROR_INVALID_UI_ELEMENT: i32 = -25202;
/// Apple SDK `AXError.h`: `kAXErrorAPIDisabled = -25211`.
pub(super) const AX_ERROR_API_DISABLED: i32 = -25211;
/// Apple SDK `AXError.h`: `kAXErrorNoValue = -25212`.
pub(super) const AX_ERROR_NO_VALUE: i32 = -25212;

/// Non-sensitive scalar and geometry attributes eligible for single-IPC batching.
/// `AXValue` MUST NEVER be added to this array: it is read on demand only after
/// `TextClass::classify` confirms the element is readable.
/// `AXPlaceholderValue` is read as the 13th attribute at zero extra Mach IPC (`RWI-PROP-20261213-003`)
/// solely as a bounded fallback for `Element.description` (never conflated into `Element.value`).
pub(super) const BATCH_ATTR_NAMES: [&str; 13] = [
    "AXRole",
    "AXSubrole",
    "AXPosition",
    "AXSize",
    "AXIdentifier",
    "AXTitle",
    "AXDescription",
    "AXEnabled",
    "AXHelp",
    "AXSelected",
    "AXExpanded",
    "AXDisclosing",
    "AXPlaceholderValue",
];

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCopyMultipleAttributeValues(
        element: ffi::Ref,
        attributes: ffi::Ref,
        options: u32,
        values: *mut ffi::Ref,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFNullGetTypeID() -> usize;
}

thread_local! {
    static BATCH_ATTR_KEYS: CFArray<CFString> = {
        let keys: Vec<CFString> = BATCH_ATTR_NAMES.iter().map(|name| CFString::new(name)).collect();
        CFArray::from_CFTypes(&keys)
    };
}

pub(super) struct ElementAttrs {
    pub(super) role: String,
    pub(super) subrole_result: Result<String>,
    pub(super) rect: Rect,
    pub(super) identifier_result: Result<String>,
    pub(super) title: Option<String>,
    pub(super) description: Option<String>,
    pub(super) help: Option<String>,
    pub(super) placeholder: Option<String>,
    pub(super) enabled: Option<bool>,
    pub(super) selected: Option<bool>,
    pub(super) expanded: Option<bool>,
}

/// Bounded (`<= 64` chars) description fallback for unlabeled controls (`RWI-PROP-20261213-003`).
/// Falls back `AXDescription -> AXHelp -> AXPlaceholderValue` ONLY when `name` is blank, and
/// NEVER populates `Element.value`.
pub(super) fn resolve_description_fallback(
    name: &str,
    description: Option<String>,
    help: Option<String>,
    placeholder: Option<String>,
) -> Option<String> {
    if !name.trim().is_empty() {
        return None;
    }
    [description, help, placeholder]
        .into_iter()
        .flatten()
        .find(|text| !text.trim().is_empty())
        .map(|text| text.trim().chars().take(64).collect::<String>())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BatchDisposition {
    Decode,
    FallbackSingleReads,
    FastFail(i32),
}

pub(super) fn classify_batch_call(status: i32, array_len: Option<usize>) -> BatchDisposition {
    if status == 0 {
        if array_len == Some(BATCH_ATTR_NAMES.len()) {
            BatchDisposition::Decode
        } else {
            BatchDisposition::FallbackSingleReads
        }
    } else if matches!(status, AX_ERROR_INVALID_UI_ELEMENT | AX_ERROR_API_DISABLED) {
        BatchDisposition::FastFail(status)
    } else {
        BatchDisposition::FallbackSingleReads
    }
}

pub(super) fn is_selectable_role(role: &str) -> bool {
    matches!(
        role,
        "AXRadioButton" | "AXCheckBox" | "AXTab" | "AXMenuItem" | "AXRow" | "AXButton"
    )
}

pub(super) fn is_expandable_role(role: &str) -> bool {
    matches!(
        role,
        "AXDisclosureTriangle"
            | "AXRow"
            | "AXPopUpButton"
            | "AXComboBox"
            | "AXMenuButton"
            | "AXOutline"
    )
}

/// Decode one borrowed `CFArrayGetValueAtIndex` slot from
/// `AXUIElementCopyMultipleAttributeValues(options = 0)` into an owned `Result<Cf>`.
///
/// - Null pointer: fails closed as `native_unavailable` (not absent).
/// - `kCFNull`: maps to `kAXErrorNoValue (-25212)` per Apple `AXUIElement.h`.
/// - `AXValueRef(kAXValueTypeAXError)`: unpacks the exact `AXError` into
///   `attribute_read_fault(attr_name, code)` so absent (`-25205`/`-25212`) and
///   real IPC errors (`-25204`/`-25202`/...) preserve exact `ReadStatus` and
///   `AXExpanded` fallback semantics; malformed or zero error sentinels fail closed.
/// - Any other `CFTypeRef`: retained (+1) into RAII `Cf`.
pub(super) unsafe fn decode_raw_slot(raw: ffi::Ref, attr_name: &str) -> Result<Cf> {
    if raw.is_null() {
        return Err(fault(
            "native_unavailable",
            "Batched AX attribute slot returned a null pointer.",
        ));
    }
    let type_id = unsafe { ffi::CFGetTypeID(raw) };
    if type_id == unsafe { CFNullGetTypeID() } {
        return Err(ffi::attribute_read_fault(attr_name, AX_ERROR_NO_VALUE));
    }
    if type_id == unsafe { ffi::AXValueGetTypeID() }
        && unsafe { ffi::AXValueGetType(raw) } == AX_VALUE_TYPE_AX_ERROR
    {
        let mut ax_error: i32 = 0;
        if unsafe {
            ffi::AXValueGetValue(
                raw,
                AX_VALUE_TYPE_AX_ERROR,
                (&mut ax_error as *mut i32).cast(),
            )
        } == 0
            || ax_error == 0
        {
            return Err(fault(
                "native_type_mismatch",
                "Malformed AXError sentinel inside batched AX attribute response.",
            ));
        }
        return Err(ffi::attribute_read_fault(attr_name, ax_error));
    }
    unsafe { Cf::owned(ffi::CFRetain(raw)) }
}

pub(super) fn decode_batch_slots(slots: [Result<Cf>; 13]) -> Result<ElementAttrs> {
    let [
        role,
        subrole,
        position,
        size,
        identifier,
        title,
        description,
        enabled,
        help,
        selected,
        expanded,
        disclosing,
        placeholder,
    ] = slots;
    let role = role?.string()?;
    let subrole_result = subrole.and_then(|value| value.string());
    let p = position?.point()?;
    let s = size?.size()?;
    let rect = Rect {
        x: p.x,
        y: p.y,
        w: s.width,
        h: s.height,
    };
    if !rect.valid() {
        return Err(fault(
            "ax_geometry_unknown",
            "Invalid native element bounds.",
        ));
    }
    let identifier_result = identifier.and_then(|value| value.string());
    let title = title.ok().and_then(|v| v.string().ok());
    let description = description.ok().and_then(|v| v.string().ok());
    let help = help.ok().and_then(|v| v.string().ok());
    let placeholder = placeholder.ok().and_then(|v| v.string().ok());
    let enabled = enabled.ok().and_then(|v| v.boolean());
    let selected = if is_selectable_role(&role) {
        selected.ok().and_then(|v| v.boolean())
    } else {
        None
    };
    let expanded = if is_expandable_role(&role) {
        ax_walk::passive_text::classify_expanded_fallback(
            &role,
            expanded.as_ref().map(|v| v.boolean()),
            || disclosing.ok().and_then(|v| v.boolean()),
        )
    } else {
        None
    };
    Ok(ElementAttrs {
        role,
        subrole_result,
        rect,
        identifier_result,
        title,
        description,
        help,
        placeholder,
        enabled,
        selected,
        expanded,
    })
}

pub(super) fn read_element_attrs_with<T>(
    batch_call: impl FnOnce() -> (i32, Option<T>),
    array_len: impl FnOnce(&T) -> Option<usize>,
    decode_batch: impl FnOnce(T) -> Result<ElementAttrs>,
    fallback_single: impl FnOnce() -> Result<ElementAttrs>,
) -> Result<ElementAttrs> {
    let (status, payload) = batch_call();
    let len = payload.as_ref().and_then(array_len);
    match classify_batch_call(status, len) {
        BatchDisposition::Decode => {
            let value = payload.expect("Decode requires non-empty payload");
            decode_batch(value)
        }
        BatchDisposition::FastFail(code) => Err(ffi::attribute_read_fault("AXRole", code)),
        BatchDisposition::FallbackSingleReads => {
            drop(payload);
            fallback_single()
        }
    }
}

fn read_single_attrs(el: &Cf) -> Result<ElementAttrs> {
    let role = el.attr("AXRole")?.string()?;
    let subrole_result = el.attr("AXSubrole").and_then(|value| value.string());
    let rect = ax_rect(el)?;
    let identifier_result = el.attr("AXIdentifier").and_then(|value| value.string());
    let title = el.attr("AXTitle").ok().and_then(|v| v.string().ok());
    let description = el.attr("AXDescription").ok().and_then(|v| v.string().ok());
    let enabled = el.attr("AXEnabled").ok().and_then(|v| v.boolean());
    let help = if title.as_deref().is_none_or(|s| s.trim().is_empty())
        && description.as_deref().is_none_or(|s| s.trim().is_empty())
    {
        el.attr("AXHelp").ok().and_then(|v| v.string().ok())
    } else {
        None
    };
    let placeholder = if title.as_deref().is_none_or(|s| s.trim().is_empty())
        && description.as_deref().is_none_or(|s| s.trim().is_empty())
        && help.as_deref().is_none_or(|s| s.trim().is_empty())
    {
        el.attr("AXPlaceholderValue")
            .ok()
            .and_then(|v| v.string().ok())
    } else {
        None
    };
    let selected = if is_selectable_role(&role) {
        el.attr("AXSelected").ok().and_then(|v| v.boolean())
    } else {
        None
    };
    let expanded = ax_walk::passive_text::read_ax_expanded(el, &role);
    Ok(ElementAttrs {
        role,
        subrole_result,
        rect,
        identifier_result,
        title,
        description,
        help,
        placeholder,
        enabled,
        selected,
        expanded,
    })
}

/// Fetch non-sensitive scalar and geometry attributes in one `AXUIElementCopyMultipleAttributeValues`
/// Mach IPC call, falling back cleanly to single-attribute reads when unsupported.
pub(super) fn read_element_attrs(el: &Cf) -> Result<ElementAttrs> {
    read_element_attrs_with(
        || {
            let mut out: ffi::Ref = std::ptr::null();
            let status = BATCH_ATTR_KEYS.with(|keys| unsafe {
                AXUIElementCopyMultipleAttributeValues(
                    el.0,
                    keys.as_concrete_TypeRef().cast(),
                    0,
                    &mut out,
                )
            });
            let owned = if out.is_null() {
                None
            } else {
                unsafe { Cf::owned(out).ok() }
            };
            (status, owned)
        },
        |array| array.array_len().ok(),
        |array| {
            let slots: [Result<Cf>; 13] = std::array::from_fn(|i| unsafe {
                let raw = ffi::CFArrayGetValueAtIndex(array.0, i as isize);
                decode_raw_slot(raw, BATCH_ATTR_NAMES[i])
            });
            decode_batch_slots(slots)
        },
        || read_single_attrs(el),
    )
}

#[cfg(test)]
#[path = "ax_batch_tests.rs"]
mod tests;
