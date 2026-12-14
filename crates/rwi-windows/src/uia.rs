//! Per-call MTA and bounded cached UIA walk. COM objects never cross threads.
pub(crate) mod actions;
mod focus;
mod input;
mod layered_text_native;
mod observation;
mod target;
pub(crate) mod text_effect;
mod value;
mod wake_host;
mod walk_ext;
use crate::desktop::{api, hit_window, rect, window_id};
pub(crate) use input::InputScope;
use rwi_core::{
    Element, Result, digest, fault,
    operation::{checkpoint, native_call},
};
use serde::Serialize;
use std::{
    mem::size_of,
    time::{Duration, Instant},
};
pub(crate) use target::read as revalidate_target;
use value::bounded_document_value;
use windows::{
    Win32::{
        Foundation::*,
        System::{
            Com::*,
            Ole::*,
            Variant::{VT_BOOL, VT_BSTR, VT_I4},
        },
        UI::Accessibility::*,
    },
    core::{IUnknown, Interface},
};

struct Apartment;
impl Apartment {
    fn new() -> Result<Self> {
        api(
            "uia_apartment_unavailable",
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok(),
        )?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
struct Array(*mut SAFEARRAY);
impl Drop for Array {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = SafeArrayDestroy(self.0);
            }
        }
    }
}
fn runtime_id(e: &IUIAutomationElement) -> Result<Vec<i32>> {
    let a = Array(api("uia_runtime_id_unavailable", unsafe {
        e.GetRuntimeId()
    })?);
    if a.0.is_null()
        || unsafe { SafeArrayGetDim(a.0) } != 1
        || unsafe { SafeArrayGetElemsize(a.0) } != size_of::<i32>() as u32
        || api("uia_runtime_id_unavailable", unsafe {
            SafeArrayGetVartype(a.0)
        })? != VT_I4
    {
        return Err(fault(
            "uia_runtime_id_unavailable",
            "Expected a one-dimensional VT_I4 native runtime ID.",
        ));
    }
    let lo = api("uia_runtime_id_unavailable", unsafe {
        SafeArrayGetLBound(a.0, 1)
    })?;
    let hi = api("uia_runtime_id_unavailable", unsafe {
        SafeArrayGetUBound(a.0, 1)
    })?;
    if hi < lo || i64::from(hi) - i64::from(lo) >= 64 {
        return Err(fault(
            "uia_runtime_id_unavailable",
            "Runtime ID exceeded 64 integers.",
        ));
    }
    let mut result = vec![];
    for i in lo..=hi {
        let mut v = 0i32;
        api("uia_runtime_id_unavailable", unsafe {
            SafeArrayGetElement(a.0, &i, (&mut v as *mut i32).cast())
        })?;
        result.push(v);
    }
    Ok(result)
}
struct Client {
    automation: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    walker: IUIAutomationTreeWalker,
    _apartment: Option<Apartment>,
}
impl Client {
    fn full_cache_request(automation: &IUIAutomation) -> Result<IUIAutomationCacheRequest> {
        let cache = api("uia_cache_unavailable", unsafe {
            automation.CreateCacheRequest()
        })?;
        api("uia_cache_unavailable", unsafe {
            cache.SetTreeScope(TreeScope_Element)
        })?;
        // Never cache ValueValue or LegacyIAccessibleValue; unknown/password controls are not value-readable.
        for p in [
            UIA_ProcessIdPropertyId,
            UIA_ControlTypePropertyId,
            UIA_NamePropertyId,
            UIA_AutomationIdPropertyId,
            UIA_HelpTextPropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsEnabledPropertyId,
            UIA_IsOffscreenPropertyId,
            UIA_IsPasswordPropertyId,
            UIA_HasKeyboardFocusPropertyId,
            UIA_NativeWindowHandlePropertyId,
            UIA_IsInvokePatternAvailablePropertyId,
            UIA_IsTogglePatternAvailablePropertyId,
            UIA_IsExpandCollapsePatternAvailablePropertyId,
            UIA_IsSelectionItemPatternAvailablePropertyId,
            UIA_IsScrollItemPatternAvailablePropertyId,
            UIA_IsScrollPatternAvailablePropertyId,
            UIA_SelectionItemIsSelectedPropertyId,
            UIA_ToggleToggleStatePropertyId,
            UIA_ExpandCollapseExpandCollapseStatePropertyId,
        ] {
            api("uia_cache_unavailable", unsafe { cache.AddProperty(p) })?;
        }
        Ok(cache)
    }
    fn with_full_cache(&self) -> Result<Self> {
        Ok(Self {
            automation: self.automation.clone(),
            cache: Self::full_cache_request(&self.automation)?,
            walker: self.walker.clone(),
            _apartment: None,
        })
    }
    fn with_identity_cache(&self) -> Result<Self> {
        let cache = api("uia_cache_unavailable", unsafe {
            self.automation.CreateCacheRequest()
        })?;
        api("uia_cache_unavailable", unsafe {
            cache.SetTreeScope(TreeScope_Element)
        })?;
        Ok(Self {
            automation: self.automation.clone(),
            cache,
            walker: self.walker.clone(),
            _apartment: None,
        })
    }
    fn input() -> Result<Self> {
        let mut client = Self::new()?;
        // Ancestry needs live element identities, not names, rectangles or text
        // for every intermediate parent. Keep Full element mode: final leaf
        // enabled/password properties are still read fresh after ancestry.
        client.cache = api("uia_cache_unavailable", unsafe {
            client.automation.CreateCacheRequest()
        })?;
        api("uia_cache_unavailable", unsafe {
            client.cache.SetTreeScope(TreeScope_Element)
        })?;
        Ok(client)
    }
    fn new() -> Result<Self> {
        let _call = native_call("uia_initialize")?;
        let apartment = Apartment::new()?;
        let automation: IUIAutomation = api("uia_unavailable", unsafe {
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
        })?;
        let v2: IUIAutomation2 = api("uia_timeout_control_unavailable", automation.cast())?;
        api("uia_timeout_control_unavailable", unsafe {
            v2.SetAutoSetFocus(false)
        })?;
        api("uia_timeout_control_unavailable", unsafe {
            v2.SetConnectionTimeout(250)
        })?;
        api("uia_timeout_control_unavailable", unsafe {
            v2.SetTransactionTimeout(250)
        })?;
        let cache = Self::full_cache_request(&automation)?;
        let walker = api("uia_walker_unavailable", unsafe {
            automation.ControlViewWalker()
        })?;
        Ok(Self {
            automation,
            cache,
            walker,
            _apartment: Some(apartment),
        })
    }
    /// Minimum transaction timeout accepted by Windows `IUIAutomation2::SetTransactionTimeout`
    /// (values `< 50` ms fail with `E_INVALIDARG` `0x80070057`).
    pub(super) const MIN_TRANSACTION_TIMEOUT_MS: u32 = 50;

    pub(super) fn transaction_timeout(&self) -> Result<u32> {
        let v2: IUIAutomation2 = api("uia_timeout_control_unavailable", self.automation.cast())?;
        api("uia_timeout_control_unavailable", unsafe {
            v2.TransactionTimeout()
        })
    }

    pub(super) fn set_transaction_timeout(&self, timeout_ms: u32) -> Result<()> {
        let v2: IUIAutomation2 = api("uia_timeout_control_unavailable", self.automation.cast())?;
        api("uia_timeout_control_unavailable", unsafe {
            v2.SetTransactionTimeout(timeout_ms.max(Self::MIN_TRANSACTION_TIMEOUT_MS))
        })
    }
    fn root(&self, w: HWND) -> Result<IUIAutomationElement> {
        let _call = native_call("uia_root")?;
        api("uia_window_unavailable", unsafe {
            self.automation.ElementFromHandleBuildCache(w, &self.cache)
        })
    }
    fn under_root(
        &self,
        root: &IUIAutomationElement,
        element: &IUIAutomationElement,
    ) -> Result<()> {
        self.under_root_until(root, element, Instant::now() + Duration::from_millis(1500))
    }
    fn under_root_until(
        &self,
        root: &IUIAutomationElement,
        element: &IUIAutomationElement,
        deadline: Instant,
    ) -> Result<()> {
        crate::uia_ancestry::walk_under_root_until(
            element.clone(),
            crate::uia_semantics::UIA_TREE_RAW_MAX_DEPTH,
            || Instant::now() >= deadline,
            || checkpoint("uia_root_ancestry"),
            |current| {
                let _call = native_call("uia_root_ancestry_native")?;
                Ok(api("uia_ancestry_compare", unsafe {
                    self.automation.CompareElements(root, current)
                })?
                .as_bool())
            },
            |current| {
                let _call = native_call("uia_root_ancestry_native")?;
                self.related(current, 2)
            },
        )
    }
    // Preserve S_OK + null (end of tree) separately from E_POINTER/provider
    // errors; the ergonomic Windows wrapper maps both to an Error.
    fn related(&self, e: &IUIAutomationElement, kind: u8) -> Result<Option<IUIAutomationElement>> {
        let mut raw = std::ptr::null_mut();
        let v = self.walker.vtable();
        let method = match kind {
            0 => v.GetFirstChildElementBuildCache,
            1 => v.GetNextSiblingElementBuildCache,
            _ => v.GetParentElementBuildCache,
        };
        let hr = unsafe {
            method(
                self.walker.as_raw(),
                e.as_raw(),
                self.cache.as_raw(),
                &mut raw,
            )
        };
        let element = if raw.is_null() {
            None
        } else {
            Some(unsafe { IUIAutomationElement::from_raw(raw) })
        };
        api("uia_walk_failed", hr.ok())?;
        Ok(element)
    }
    fn hit_matches(
        &self,
        window_root: &IUIAutomationElement,
        e: &IUIAutomationElement,
        pid: u32,
        point: [f64; 2],
        start: Instant,
        check_layered_text: bool,
    ) -> Result<crate::uia_semantics::HitMatch> {
        use crate::uia_ancestry::{
            HIT_ANCESTOR_MAX_STEPS, HIT_DESCENDANT_MAX_STEPS, classify_hit_match,
        };
        use crate::uia_semantics::{HitMatch, UIA_TREE_MAX_DURATION_MS};
        let hit_start = Instant::now();
        let call = native_call("uia_element_from_point")?;
        let hit = unsafe {
            self.automation.ElementFromPoint(POINT {
                x: point[0].round() as i32,
                y: point[1].round() as i32,
            })
        };
        drop(call);
        let Ok(hit_root) = hit else {
            return Ok(HitMatch::Unknown);
        };
        let hit_match = classify_hit_match(
            e,
            hit_root.clone(),
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || {
                start.elapsed() > Duration::from_millis(UIA_TREE_MAX_DURATION_MS)
                    || hit_start.elapsed() > Duration::from_millis(400)
            },
            || checkpoint("uia_hit_ancestor"),
            |node| {
                let _call = native_call("uia_hit_runtime_id")?;
                Ok(runtime_id(node).ok())
            },
            |lhs, rhs| {
                let _call = native_call("uia_hit_compare")?;
                Ok(unsafe { self.automation.CompareElements(lhs, rhs) }
                    .ok()
                    .map(|b| b.as_bool()))
            },
            |node| {
                let _call = native_call("uia_hit_parent")?;
                self.related(node, 2)
            },
        )?;
        if crate::uia_layered_text::should_check_layered_text_overlay(hit_match, check_layered_text)
        {
            let deadline = (start + Duration::from_millis(UIA_TREE_MAX_DURATION_MS))
                .min(hit_start + Duration::from_millis(400));
            if layered_text_native::equivalent_layered_text_overlay(
                self,
                window_root,
                e,
                &hit_root,
                pid,
                point,
                deadline,
            )? {
                return Ok(HitMatch::LayeredTextOverlay);
            }
        }
        Ok(hit_match)
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Walk {
    pub root_runtime_id: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_element: Option<String>,
    pub elements: Vec<Element>,
    pub details: Vec<serde_json::Value>,
    pub modal: Option<bool>,
    pub interaction_state: Option<String>,
    pub blocked_by_modal: Option<bool>,
    pub complete: bool,
    pub truncation: Option<String>,
    pub elapsed_ms: f64,
    pub focus_unavailable: Option<String>,
    pub document_state: Option<String>,
    pub document_context_unavailable: Option<String>,
    pub chromium_uia_wake_attempted: bool,
    pub skipped_transparent_wrappers: usize,
    pub offscreen_rows_omitted: usize,
    pub passive_text_nodes_omitted: usize,
}

fn root_window_state(root: &IUIAutomationElement) -> (Option<bool>, Option<String>, Option<bool>) {
    let Ok(window_pattern) =
        (unsafe { root.GetCurrentPatternAs::<IUIAutomationWindowPattern>(UIA_WindowPatternId) })
    else {
        return (None, None, None);
    };
    let modal = unsafe { window_pattern.CurrentIsModal() }
        .ok()
        .map(|b| b.as_bool());
    let interaction_raw = unsafe { window_pattern.CurrentWindowInteractionState() }
        .ok()
        .map(|s| s.0);
    let interaction_state =
        interaction_raw.map(|s| crate::uia_semantics::window_interaction_state_label(s).into());
    let blocked_by_modal =
        interaction_raw.map(|s| s == WindowInteractionState_BlockedByModalWindow.0);
    (modal, interaction_state, blocked_by_modal)
}

fn root_window_context(
    w: HWND,
    blocked_by_modal: Option<bool>,
) -> (Option<rwi_imaging::Rect>, bool) {
    let record = crate::desktop::record(w, 0).ok();
    let window_bounds = record.as_ref().and_then(|r| r.rectangle);
    let window_blocked = blocked_by_modal == Some(true)
        || record.as_ref().is_some_and(|r| {
            !r.enabled
                || crate::desktop::activity::window_hierarchy_facts(w, r)["blocked_by_owned_popup"]
                    == true
        });
    (window_bounds, window_blocked)
}

/// Pixel preflight still attests the native UIA root identity. No descendant
/// enumeration or document values are needed by its full-image hash binding.
/// This is NOT exposed as a full observation or a semantic authority snapshot.
pub(crate) fn root_identity(w: HWND) -> Result<Walk> {
    let start = Instant::now();
    let client = Client::input()?;
    let root = client.root(w)?;
    let _call = native_call("uia_pixel_preflight_root_identity")?;
    let root_runtime_id = runtime_id(&root)?;
    let (modal, interaction_state, blocked_by_modal) = root_window_state(&root);
    checkpoint("uia_pixel_preflight_root_returned")?;
    Ok(Walk {
        root_runtime_id,
        root_element: None,
        elements: vec![],
        details: vec![],
        modal,
        interaction_state,
        blocked_by_modal,
        complete: false,
        truncation: Some("root identity only; descendant tree not requested".into()),
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.,
        focus_unavailable: Some("not read for pixel preflight".into()),
        document_state: None,
        document_context_unavailable: Some(
            "not read for native-policy pixel hash revalidation".into(),
        ),
        chromium_uia_wake_attempted: false,
        skipped_transparent_wrappers: 0,
        offscreen_rows_omitted: 0,
        passive_text_nodes_omitted: 0,
    })
}
pub fn walk(w: HWND, pid: u32, epoch: &str) -> Result<Walk> {
    walk_scoped(w, pid, epoch, None)
}
pub fn walk_scoped(w: HWND, pid: u32, epoch: &str, root_element: Option<&str>) -> Result<Walk> {
    walk_ext::walk_scoped(w, pid, epoch, root_element)
}
pub fn value_matches(w: HWND, pid: u32, epoch: &str, wanted: &str, expected: &str) -> Result<bool> {
    use crate::uia_semantics::{UIA_TREE_MAX_DEPTH, UIA_TREE_MAX_DURATION_MS, UIA_TREE_MAX_NODES};
    let client = Client::new()?;
    let root = client.root(w)?;
    let start = Instant::now();
    let mut stack = vec![(root.clone(), 0usize, true)];
    // Check the authoritative focused element first (matching walk()), so deep
    // focused editors remain verifiable even beyond the bounded walk depth.
    if let Ok(focused) = focus::read(&client, &root) {
        stack.push((focused.element, 0, false));
    }
    let mut count = 0;
    while let Some((e, depth, traverse)) = stack.pop() {
        checkpoint("uia_value_oracle")?;
        count += 1;
        if count > UIA_TREE_MAX_NODES
            || start.elapsed() > Duration::from_millis(UIA_TREE_MAX_DURATION_MS)
        {
            return Err(fault(
                "verification_coverage_incomplete",
                "Exact native element was not reached within the bounded traversal.",
            ));
        }
        let _call = native_call("uia_value_identity")?;
        let rid = runtime_id(&e)?;
        let id = digest(format!("{}:{pid}:{epoch}:{rid:?}", window_id(w)).as_bytes());
        if id == wanted {
            client.under_root(&root, &e)?;
            if api("uia_value_scope", unsafe { e.CurrentProcessId() })? <= 0
                || api("uia_password_classification", unsafe {
                    e.CurrentIsPassword()
                })?
                .as_bool()
                || actions::is_win32_password_edit_hwnd(&client, &e, pid)
            {
                return Err(fault(
                    "sensitive_or_wrong_scope",
                    "No value is read from a password or an unclassified provider.",
                ));
            }
            let actual = if let Some(value) =
                pattern::<IUIAutomationValuePattern>(&e, UIA_ValuePatternId)?
            {
                api("uia_value_read_failed", unsafe { value.CurrentValue() })?
            } else if let Some(text) = pattern::<IUIAutomationTextPattern>(&e, UIA_TextPatternId)? {
                let range = api("uia_text_range_unavailable", unsafe {
                    text.DocumentRange()
                })?;
                api("uia_text_read_failed", unsafe { range.GetText(16385) })?
            } else {
                return Err(fault(
                    "uia_value_pattern_unavailable",
                    "Neither native ValuePattern nor bounded TextPattern is available.",
                ));
            };
            client.under_root(&root, &e)?;
            let actual_str = actual.to_string();
            return Ok(actual.len() <= 16384
                && (actual_str == expected
                    || (!expected.ends_with('\r')
                        && actual_str.strip_suffix('\r') == Some(expected))));
        }
        if !traverse {
            continue;
        }
        if depth != 0
            && let Some(s) = client.related(&e, 1)?
        {
            stack.push((s, depth, true));
        }
        if depth < UIA_TREE_MAX_DEPTH
            && let Some(c) = client.related(&e, 0)?
        {
            stack.push((c, depth + 1, true));
        }
    }
    Err(fault(
        "verification_element_gone",
        "Exact runtime ID no longer exists; do not substitute a same-name control.",
    ))
}

/// S_OK + null means pattern absent, not a provider failure to be silently hidden.
fn pattern<T: Interface>(e: &IUIAutomationElement, id: UIA_PATTERN_ID) -> Result<Option<T>> {
    let mut raw = std::ptr::null_mut();
    let hr = unsafe { (e.vtable().GetCurrentPattern)(e.as_raw(), id, &mut raw) };
    let value = if raw.is_null() {
        None
    } else {
        Some(unsafe { IUnknown::from_raw(raw) })
    };
    api("uia_pattern_read_failed", hr.ok())?;
    value
        .map(|p| api("uia_pattern_type_mismatch", p.cast()))
        .transpose()
}

fn require_writable(e: &IUIAutomationElement) -> Result<()> {
    let kind = api("uia_control_type_unknown", unsafe {
        e.CurrentControlType()
    })?;
    if kind != UIA_EditControlTypeId && kind != UIA_DocumentControlTypeId {
        return Err(fault(
            "text_target_not_editable",
            "Ground text in the exact focused native Edit/Document element, not a container.",
        ));
    }
    let readonly = if let Some(v) = pattern::<IUIAutomationValuePattern>(e, UIA_ValuePatternId)? {
        api("uia_readonly_unknown", unsafe { v.CurrentIsReadOnly() })?.as_bool()
    } else if let Some(t) = pattern::<IUIAutomationTextPattern>(e, UIA_TextPatternId)? {
        let range = api("uia_text_range_unavailable", unsafe { t.DocumentRange() })?;
        let value = api("uia_readonly_unknown", unsafe {
            range.GetAttributeValue(UIA_IsReadOnlyAttributeId)
        })?;
        if unsafe { value.Anonymous.Anonymous.vt } != VT_BOOL {
            return Err(fault(
                "uia_readonly_unknown",
                "TextPattern did not attest IsReadOnly as a boolean.",
            ));
        }
        unsafe { value.Anonymous.Anonymous.Anonymous.boolVal }.as_bool()
    } else {
        return Err(fault(
            "text_target_not_editable",
            "No native writable text pattern; no input.",
        ));
    };
    if readonly {
        return Err(fault(
            "text_target_readonly",
            "Native control is read-only; no input.",
        ));
    }
    Ok(())
}
