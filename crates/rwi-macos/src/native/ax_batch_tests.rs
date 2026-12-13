use super::*;
use core_foundation::{boolean::CFBoolean, string::CFString};
use core_graphics::geometry::{CGPoint, CGSize};
use std::cell::Cell;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFNull: ffi::Ref;
}

fn cf_str(text: &str) -> Cf {
    let s = CFString::new(text);
    unsafe { Cf::owned(ffi::CFRetain(s.as_CFTypeRef().cast())) }.unwrap()
}

fn cf_bool(value: bool) -> Cf {
    let b = if value {
        CFBoolean::true_value()
    } else {
        CFBoolean::false_value()
    };
    unsafe { Cf::owned(ffi::CFRetain(b.as_CFTypeRef().cast())) }.unwrap()
}

fn cf_point(x: f64, y: f64) -> Cf {
    let pt = CGPoint::new(x, y);
    let raw = unsafe { ffi::AXValueCreate(1, (&pt as *const CGPoint).cast()) };
    unsafe { Cf::owned(raw) }.unwrap()
}

fn cf_size(w: f64, h: f64) -> Cf {
    let sz = CGSize::new(w, h);
    let raw = unsafe { ffi::AXValueCreate(2, (&sz as *const CGSize).cast()) };
    unsafe { Cf::owned(raw) }.unwrap()
}

fn cf_ax_error(code: i32) -> Cf {
    let raw = unsafe { ffi::AXValueCreate(AX_VALUE_TYPE_AX_ERROR, (&code as *const i32).cast()) };
    unsafe { Cf::owned(raw) }.unwrap()
}

#[test]
fn batch_attribute_list_never_includes_ax_value_or_selected_text() {
    assert!(!BATCH_ATTR_NAMES.contains(&"AXValue"));
    assert!(!BATCH_ATTR_NAMES.contains(&"AXSelectedText"));
    assert!(!BATCH_ATTR_NAMES.contains(&"AXSelectedTextRange"));
    assert!(BATCH_ATTR_NAMES.contains(&"AXPlaceholderValue"));
    assert_eq!(BATCH_ATTR_NAMES.len(), 13);
}

#[test]
fn decode_raw_slot_distinguishes_absent_ax_errors_kcfnull_and_real_ipc_failures() {
    // Valid CFString retains independently and decodes cleanly.
    let role = cf_str("AXButton");
    let decoded = unsafe { decode_raw_slot(role.0, "AXRole") }.unwrap();
    assert_eq!(decoded.string().unwrap(), "AXButton");

    // kAXErrorAttributeUnsupported (-25205) and kAXErrorNoValue (-25212) are absent.
    for code in [-25205, -25212] {
        let sentinel = cf_ax_error(code);
        let err = unsafe { decode_raw_slot(sentinel.0, "AXSubrole") }
            .err()
            .expect("expected decode_raw_slot error");
        assert!(ffi::attribute_is_absent(&err, "AXSubrole"));
        let status = objects::identity::ReadStatus::from_read::<String>(&Err(err), "AXSubrole");
        let json = serde_json::to_value(status).unwrap();
        assert_eq!(json["availability"], "absent");
        assert_eq!(json["native_error"], code);
    }

    // kCFNull maps to kAXErrorNoValue (-25212) -> absent.
    let null_err = unsafe { decode_raw_slot(kCFNull, "AXSubrole") }
        .err()
        .expect("expected decode_raw_slot error");
    assert!(ffi::attribute_is_absent(&null_err, "AXSubrole"));
    let null_status =
        objects::identity::ReadStatus::from_read::<String>(&Err(null_err), "AXSubrole");
    let null_json = serde_json::to_value(null_status).unwrap();
    assert_eq!(null_json["availability"], "absent");
    assert_eq!(null_json["native_error"], -25212);

    // Real IPC errors (-25204 timeout, -25202 invalid element, -25200 failure) are NOT absent.
    for code in [-25204, -25202, -25200] {
        let sentinel = cf_ax_error(code);
        let err = unsafe { decode_raw_slot(sentinel.0, "AXIdentifier") }
            .err()
            .expect("expected decode_raw_slot error");
        assert!(!ffi::attribute_is_absent(&err, "AXIdentifier"));
        let status = objects::identity::ReadStatus::from_read::<String>(&Err(err), "AXIdentifier");
        let json = serde_json::to_value(status).unwrap();
        assert_eq!(json["availability"], "failed");
        assert_eq!(json["native_error"], code);
    }

    // Bogus AXError(0) sentinel and raw C NULL fail closed (never absent).
    let zero_sentinel = cf_ax_error(0);
    let zero_err = unsafe { decode_raw_slot(zero_sentinel.0, "AXSubrole") }
        .err()
        .expect("expected decode_raw_slot error");
    assert_eq!(zero_err.code, "native_type_mismatch");
    assert!(!ffi::attribute_is_absent(&zero_err, "AXSubrole"));

    let raw_null_err = unsafe { decode_raw_slot(std::ptr::null(), "AXSubrole") }
        .err()
        .expect("expected decode_raw_slot error");
    assert_eq!(raw_null_err.code, "native_unavailable");
    assert!(!ffi::attribute_is_absent(&raw_null_err, "AXSubrole"));
}

#[test]
fn decode_batch_slots_preserves_expanded_rubric_v1_10_and_secure_text_zero_value_read() {
    // 1. AXRow with absent AXExpanded (-25205) falls back to AXDisclosing=true.
    let row_slots: [Result<Cf>; 13] = [
        Ok(cf_str("AXRow")),
        Err(ffi::attribute_read_fault("AXSubrole", -25205)),
        Ok(cf_point(10.0, 20.0)),
        Ok(cf_size(200.0, 24.0)),
        Ok(cf_str("row-1")),
        Ok(cf_str("Inbox")),
        Err(ffi::attribute_read_fault("AXDescription", -25212)),
        Ok(cf_bool(true)),
        Err(ffi::attribute_read_fault("AXHelp", -25205)),
        Ok(cf_bool(true)),
        Err(ffi::attribute_read_fault("AXExpanded", -25205)),
        Ok(cf_bool(true)),
        Err(ffi::attribute_read_fault("AXPlaceholderValue", -25205)),
    ];
    let row = decode_batch_slots(row_slots).unwrap();
    assert_eq!(row.role, "AXRow");
    assert_eq!(row.selected, Some(true));
    assert_eq!(row.expanded, Some(true));
    assert_eq!(row.enabled, Some(true));
    assert_eq!(row.rect.w, 200.0);

    // 2. AXRow with real IPC error (-25204) on AXExpanded fails closed to None (ignores AXDisclosing).
    let row_timeout_slots: [Result<Cf>; 13] = [
        Ok(cf_str("AXRow")),
        Err(ffi::attribute_read_fault("AXSubrole", -25212)),
        Ok(cf_point(10.0, 20.0)),
        Ok(cf_size(200.0, 24.0)),
        Err(ffi::attribute_read_fault("AXIdentifier", -25205)),
        Ok(cf_str("Inbox")),
        Err(ffi::attribute_read_fault("AXDescription", -25212)),
        Ok(cf_bool(true)),
        Err(ffi::attribute_read_fault("AXHelp", -25205)),
        Ok(cf_bool(false)),
        Err(ffi::attribute_read_fault("AXExpanded", -25204)),
        Ok(cf_bool(true)),
        Err(ffi::attribute_read_fault("AXPlaceholderValue", -25205)),
    ];
    let row_timeout = decode_batch_slots(row_timeout_slots).unwrap();
    assert_eq!(row_timeout.expanded, None);

    // 3. AXSecureTextField and IPC-failed AXSubrole text fields classify as Secure/Unknown
    //    so read_classified_value never invokes the AXValue reader.
    for (subrole_slot, expected_class) in [
        (Ok(cf_str("AXSecureTextField")), TextClass::Secure),
        (
            Err(ffi::attribute_read_fault("AXSubrole", -25204)),
            TextClass::Unknown,
        ),
        (
            Err(ffi::attribute_read_fault("AXSubrole", -25212)),
            TextClass::Plain,
        ),
    ] {
        let slots: [Result<Cf>; 13] = [
            Ok(cf_str("AXTextField")),
            subrole_slot,
            Ok(cf_point(0.0, 0.0)),
            Ok(cf_size(120.0, 24.0)),
            Err(ffi::attribute_read_fault("AXIdentifier", -25205)),
            Ok(cf_str("Password")),
            Err(ffi::attribute_read_fault("AXDescription", -25212)),
            Ok(cf_bool(true)),
            Err(ffi::attribute_read_fault("AXHelp", -25205)),
            Err(ffi::attribute_read_fault("AXSelected", -25205)),
            Err(ffi::attribute_read_fault("AXExpanded", -25205)),
            Err(ffi::attribute_read_fault("AXDisclosing", -25205)),
            Err(ffi::attribute_read_fault("AXPlaceholderValue", -25205)),
        ];
        let attrs = decode_batch_slots(slots).unwrap();
        let subrole = match attrs.subrole_result {
            Ok(v) => Some(v),
            Err(err) if ffi::attribute_is_absent(&err, "AXSubrole") => Some(String::new()),
            Err(_) => None,
        };
        let class = TextClass::classify(&attrs.role, subrole.as_deref());
        assert_eq!(class, expected_class);
        let value_reads = Cell::new(0usize);
        let observed = read_classified_value(class, || {
            value_reads.set(value_reads.get() + 1);
            Some("plain-text".into())
        });
        if expected_class == TextClass::Plain {
            assert_eq!(value_reads.get(), 1);
            assert_eq!(observed.as_deref(), Some("plain-text"));
        } else {
            assert_eq!(
                value_reads.get(),
                0,
                "AXValue must never be read for {expected_class:?}"
            );
            assert_eq!(observed, None);
        }
    }
}

#[test]
fn batch_disposition_falls_back_on_unsupported_or_malformed_and_fast_fails_dead_elements() {
    assert_eq!(
        classify_batch_call(0, Some(BATCH_ATTR_NAMES.len())),
        BatchDisposition::Decode
    );
    for bad_len in [None, Some(0), Some(12), Some(14)] {
        assert_eq!(
            classify_batch_call(0, bad_len),
            BatchDisposition::FallbackSingleReads
        );
    }
    for unsupported in [-25208, -25205, -25201, -25200, -25204] {
        assert_eq!(
            classify_batch_call(unsupported, None),
            BatchDisposition::FallbackSingleReads
        );
    }
    for terminal in [AX_ERROR_INVALID_UI_ELEMENT, AX_ERROR_API_DISABLED] {
        assert_eq!(
            classify_batch_call(terminal, None),
            BatchDisposition::FastFail(terminal)
        );
    }

    // Orchestration test: unsupported batch (-25208) invokes fallback_single once.
    let fallback_calls = Cell::new(0usize);
    let attrs = read_element_attrs_with(
        || (-25208, None::<usize>),
        |n| Some(*n),
        |_| panic!("must not decode on -25208"),
        || {
            fallback_calls.set(fallback_calls.get() + 1);
            Ok(ElementAttrs {
                role: "AXButton".into(),
                subrole_result: Err(ffi::attribute_read_fault("AXSubrole", -25205)),
                rect: Rect {
                    x: 1.0,
                    y: 2.0,
                    w: 30.0,
                    h: 20.0,
                },
                identifier_result: Err(ffi::attribute_read_fault("AXIdentifier", -25205)),
                title: Some("OK".into()),
                description: None,
                help: None,
                placeholder: None,
                enabled: Some(true),
                selected: None,
                expanded: None,
            })
        },
    )
    .unwrap();
    assert_eq!(fallback_calls.get(), 1);
    assert_eq!(attrs.role, "AXButton");

    // Orchestration test: dead element (-25202) fast-fails without calling fallback_single.
    let err = read_element_attrs_with(
        || (AX_ERROR_INVALID_UI_ELEMENT, None::<usize>),
        |n| Some(*n),
        |_| panic!("must not decode on -25202"),
        || panic!("must not fallback on invalid element -25202"),
    )
    .err()
    .expect("must fail fast on -25202");
    assert_eq!(err.code, "ax_attribute_unavailable");
    assert_eq!(
        err.diagnostic.as_ref().unwrap()["ax_error"],
        AX_ERROR_INVALID_UI_ELEMENT
    );
}

#[test]
fn placeholder_populates_bounded_description_fallback_without_conflating_value() {
    let long_placeholder =
        "Search messages, people, files, channels, and archived threads in this workspace";
    let slots: [Result<Cf>; 13] = [
        Ok(cf_str("AXTextField")),
        Err(ffi::attribute_read_fault("AXSubrole", -25212)),
        Ok(cf_point(12.0, 24.0)),
        Ok(cf_size(240.0, 28.0)),
        Err(ffi::attribute_read_fault("AXIdentifier", -25205)),
        Ok(cf_str("")),
        Err(ffi::attribute_read_fault("AXDescription", -25212)),
        Ok(cf_bool(true)),
        Err(ffi::attribute_read_fault("AXHelp", -25205)),
        Err(ffi::attribute_read_fault("AXSelected", -25205)),
        Err(ffi::attribute_read_fault("AXExpanded", -25205)),
        Err(ffi::attribute_read_fault("AXDisclosing", -25205)),
        Ok(cf_str(long_placeholder)),
    ];
    let attrs = decode_batch_slots(slots).unwrap();
    assert_eq!(attrs.placeholder.as_deref(), Some(long_placeholder));

    // Unlabeled empty field gets bounded (<= 64 chars) description fallback from placeholder.
    let desc = resolve_description_fallback("", attrs.description, attrs.help, attrs.placeholder);
    assert_eq!(desc.as_deref(), Some(&long_placeholder[..64]));
    assert_eq!(desc.as_ref().unwrap().chars().count(), 64);

    // Non-empty name, AXDescription, or AXHelp takes strict precedence over placeholder.
    assert_eq!(
        resolve_description_fallback("Search", None, None, Some("Placeholder".into())),
        None
    );
    assert_eq!(
        resolve_description_fallback(
            "",
            Some("Explicit desc".into()),
            Some("Help".into()),
            Some("Placeholder".into())
        )
        .as_deref(),
        Some("Explicit desc")
    );
    assert_eq!(
        resolve_description_fallback("", None, Some("Help".into()), Some("Placeholder".into()))
            .as_deref(),
        Some("Help")
    );
    // Element.value path remains driven strictly by read_classified_value (never placeholder).
    let (observed_val, _) = bounded_observed_ax_value(Some(""));
    assert_eq!(observed_val.as_deref(), Some(""));
}
