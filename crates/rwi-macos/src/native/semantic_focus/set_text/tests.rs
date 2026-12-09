use super::*;
#[test]
fn explicit_set_text_native_plain_roles_reject_secure_unknown_specialized_before_value() {
    for role in ["AXTextField", "AXTextArea"] {
        assert!(ordinary_role(role, Some("")));
    }
    for role in [
        "AXComboBox",
        "AXDateField",
        "AXTimeField",
        "AXSlider",
        "AXStaticText",
        "AXCheckBox",
    ] {
        assert!(!ordinary_role(role, Some("")));
    }
    for subrole in [
        None,
        Some("AXUnknown"),
        Some("AXSecureTextField"),
        Some("AXSearchField"),
        Some("AXNumericTextField"),
    ] {
        assert!(!ordinary_role("AXTextField", subrole));
    }
}
#[test]
fn explicit_set_text_native_bad_class_never_reads_or_writes_value() {
    for (role, subrole) in [
        ("AXTextField", Some("AXSecureTextField")),
        ("AXTextField", None),
        ("AXComboBox", Some("")),
        ("AXDateField", Some("")),
    ] {
        assert!(
            checked_plain_value::<String>(role, subrole, || panic!(
                "no secure/unknown AXValue access"
            ))
            .is_err()
        );
    }
}
#[test]
fn explicit_set_text_native_cfstring_roundtrip_is_exact_not_scalar_keyboard() {
    for text in ["", " 中文\t🙂\n𝄞 e\u{301} 👩\u{200d}💻 "] {
        let value = CFString::new(text);
        assert_eq!(
            unsafe { ffi::string(value.as_concrete_TypeRef().cast()) }.unwrap(),
            text
        );
    }
}
fn settlement_initial(first: bool, second: bool) -> SetTextReadback {
    let read = |matches| TextValueRead {
        native_status: 0,
        cf_string: Some(true),
        matches_requested: Some(matches),
        utf8_bytes: Some(if matches { 33 } else { 0 }),
        sha256: Some(if matches { "requested" } else { "empty" }.into()),
    };
    SetTextReadback {
        setter_attempts: 1,
        setter_status: 0,
        first: read(first),
        second: read(second),
        context_verified: true,
        focus_readback: None,
        settlement: None,
    }
}
#[test]
fn bounded_set_text_settlement_fast_path_and_guarded_progression() {
    let good = settlement_initial(true, true);
    assert!(
        collect_settlement(
            &good,
            || panic!("no extra timer"),
            |_| panic!("no extra wait"),
            |_| panic!("no extra read")
        )
        .unwrap()
        .is_none()
    );
    for second in [false, true] {
        let initial = settlement_initial(false, second);
        let clock = std::cell::Cell::new(Duration::ZERO);
        let count = std::cell::Cell::new(0);
        let result = collect_settlement(
            &initial,
            || clock.get(),
            |delay| {
                clock.set(clock.get() + delay);
                Ok(())
            },
            |remaining| {
                assert!(remaining <= Duration::from_millis(SET_TEXT_SETTLEMENT_BUDGET_MS));
                clock.set(clock.get() + Duration::from_millis(1));
                count.set(count.get() + 1);
                Ok(TextSettlementRead {
                    value: settlement_initial(true, true).second,
                    offset_since_setter_return_ms: 220.0 + count.get() as f64,
                    read_elapsed_ms: 1.0,
                })
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(count.get(), if second { 1 } else { 2 });
        assert_eq!(result.stop_reason, "matched_pair");
        assert_eq!(initial.first.matches_requested, Some(false));
        assert_eq!(initial.setter_attempts, 1);
    }
}
#[test]
fn bounded_set_text_settlement_errors_and_fake_deadline_stop_without_replay() {
    let initial = settlement_initial(false, false);
    for code in [
        "cancelled",
        "lease_expired_during_dispatch",
        "native_context_changed",
        "plain_string_value_required",
    ] {
        let count = std::cell::Cell::new(0);
        let error = collect_settlement(
            &initial,
            || Duration::ZERO,
            |_| Ok(()),
            |_| {
                count.set(count.get() + 1);
                Err(fault(code, "read refused"))
            },
        )
        .unwrap_err();
        assert_eq!(error.code, code);
        assert_eq!(count.get(), 1);
        let detail = error.diagnostic.unwrap();
        assert_eq!(detail["setter_attempts"], 1);
        assert_eq!(
            detail["initial_readback"]["first"]["matches_requested"],
            false
        );
        assert_eq!(detail["replay_allowed"], false);
    }
    let count = std::cell::Cell::new(0);
    let error = collect_settlement(
        &initial,
        || Duration::from_millis(SET_TEXT_SETTLEMENT_BUDGET_MS),
        |_| panic!("expired budget must not wait"),
        |_| {
            count.set(count.get() + 1);
            panic!("expired budget must not read")
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "set_text_settlement_budget_expired");
    assert_eq!(count.get(), 0);
    let count = std::cell::Cell::new(0);
    let error = collect_settlement(
        &initial,
        || Duration::ZERO,
        |_| Ok(()),
        |_| {
            count.set(count.get() + 1);
            let mut value = settlement_initial(true, true).second;
            value.cf_string = None;
            Ok(TextSettlementRead {
                value,
                offset_since_setter_return_ms: 221.0,
                read_elapsed_ms: 1.0,
            })
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "set_text_settlement_read_unknown");
    assert_eq!(count.get(), 1);
    let clock = std::cell::Cell::new(Duration::ZERO);
    let error = collect_settlement(
        &initial,
        || clock.get(),
        |delay| {
            clock.set(clock.get() + delay);
            Ok(())
        },
        |_| {
            clock.set(Duration::from_millis(SET_TEXT_SETTLEMENT_BUDGET_MS + 1));
            Ok(TextSettlementRead {
                value: settlement_initial(true, true).second,
                offset_since_setter_return_ms: 321.0,
                read_elapsed_ms: (SET_TEXT_SETTLEMENT_BUDGET_MS + 1) as f64,
            })
        },
    )
    .unwrap_err();
    assert_eq!(error.code, "set_text_settlement_budget_expired");
    assert_eq!(
        error.diagnostic.unwrap()["settlement"]["reads"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn f106_readonly_value_pacing_late_value_needs_three_reads_and_a_matching_pair() {
    let initial = settlement_initial(false, false);
    let clock = std::cell::Cell::new(Duration::ZERO);
    let count = std::cell::Cell::new(0);
    let result = collect_settlement(
        &initial,
        || clock.get(),
        |delay| {
            clock.set(clock.get() + delay);
            Ok(())
        },
        |_| {
            count.set(count.get() + 1);
            clock.set(clock.get() + Duration::from_millis(10));
            Ok(TextSettlementRead {
                value: settlement_initial(false, clock.get() >= Duration::from_millis(50)).second,
                offset_since_setter_return_ms: clock.get().as_secs_f64() * 1000.0,
                read_elapsed_ms: 10.0,
            })
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(count.get(), 3);
    assert_eq!(clock.get(), Duration::from_millis(90));
    assert_eq!(result.stop_reason, "matched_pair");
    assert_eq!(initial.setter_attempts, 1);
    assert_eq!(initial.second.matches_requested, Some(false));
}
#[test]
fn f106_readonly_value_pacing_cancelled_wait_never_enters_reader() {
    let error = collect_settlement(
        &settlement_initial(false, false),
        || Duration::ZERO,
        |_| Err(fault("operation_cancelled", "literal cancelled pause")),
        |_| panic!("cancelled read"),
    )
    .unwrap_err();
    assert_eq!(error.code, "operation_cancelled");
    assert_eq!(error.diagnostic.unwrap()["setter_attempts"], 1);
}
#[test]
fn f106_readonly_value_pacing_overslept_budget_never_enters_reader() {
    let clock = std::cell::Cell::new(Duration::ZERO);
    let error = collect_settlement(
        &settlement_initial(false, false),
        || clock.get(),
        |_| {
            clock.set(Duration::from_millis(SET_TEXT_SETTLEMENT_BUDGET_MS));
            Ok(())
        },
        |_| panic!("expired read"),
    )
    .unwrap_err();
    assert_eq!(error.code, "set_text_settlement_budget_expired");
}
#[test]
fn f106_readonly_value_pacing_mismatch_is_bounded_not_success_or_replay() {
    let clock = std::cell::Cell::new(Duration::ZERO);
    let count = std::cell::Cell::new(0);
    let result = collect_settlement(
        &settlement_initial(false, false),
        || clock.get(),
        |delay| {
            clock.set(clock.get() + delay);
            Ok(())
        },
        |_| {
            count.set(count.get() + 1);
            Ok(TextSettlementRead {
                value: settlement_initial(false, false).second,
                offset_since_setter_return_ms: clock.get().as_secs_f64() * 1000.0,
                read_elapsed_ms: 0.0,
            })
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(count.get(), SET_TEXT_SETTLEMENT_MAX_READS);
    assert_eq!(result.stop_reason, "read_limit");
    assert!(
        result
            .reads
            .iter()
            .all(|r| r.value.matches_requested == Some(false))
    );
}

#[test]
fn webkit_unfocused_set_text_fails_closed_without_setter_while_focused_and_non_webkit_pass() {
    use super::webkit_guard::{
        WebAreaEngine, check_unfocused_webkit_policy, classify_incomplete_parent_walk,
        classify_web_area_engine,
    };

    // 1. Confirmed focused WebKit target passes immediately without walking AXParent.
    let focused_yes = FocusBooleanRead {
        native_status: 0,
        value: Some(true),
    };
    check_unfocused_webkit_policy(focused_yes, || {
        panic!("focused fast path must not invoke parent walk")
    })
    .unwrap();

    // 2. Unfocused or unknown-focus WebKit target refuses fail-closed before any setter.
    for read in [
        FocusBooleanRead {
            native_status: 0,
            value: Some(false),
        },
        FocusBooleanRead {
            native_status: 0,
            value: None,
        },
        FocusBooleanRead {
            native_status: -25204,
            value: None,
        },
    ] {
        let err = check_unfocused_webkit_policy(read, || {
            WebAreaEngine::WebKit("webkit_web_area_attributes")
        })
        .unwrap_err();
        assert_eq!(err.code, "webkit_set_text_requires_focus");
        assert!(err.next_step.contains("computer.focus_element"));
        let diag = err.diagnostic.expect("structured diagnostic required");
        assert_eq!(diag["native_setter_attempted"], false);
        assert_eq!(diag["native_setter_attempts"], 0);
        assert_eq!(diag["replay_allowed"], false);
        assert_eq!(diag["webkit_evidence"], "webkit_web_area_attributes");
    }

    // 3. Unfocused AppKit, Chromium Blink, and Firefox targets remain allowed (zero regression).
    let focused_no = FocusBooleanRead {
        native_status: 0,
        value: Some(false),
    };
    for engine in [
        WebAreaEngine::NotWebArea,
        WebAreaEngine::ChromiumBlink,
        WebAreaEngine::NonWebKitWebArea,
    ] {
        check_unfocused_webkit_policy(focused_no, || engine).unwrap();
    }

    // 4. Engine classification from verified live macOS 27.3 AXWebArea attribute inventories.
    let webkit_attrs: Vec<String> = [
        "AXLoaded",
        "AXURL",
        "AXPreventKeyboardDOMEventDispatch",
        "AXCaretBrowsingEnabled",
        "AXLayoutCount",
        "AXPerformsOwnTextStitching",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let chromium_attrs: Vec<String> = ["AXLoaded", "AXURL", "ChromeAXNodeId", "AXDOMIdentifier"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        classify_web_area_engine(
            Some(&webkit_attrs),
            None,
            Some("/tmp/opencode/venv/bin/python")
        ),
        WebAreaEngine::WebKit("webkit_web_area_attributes")
    );
    assert_eq!(
        classify_web_area_engine(Some(&chromium_attrs), None, None),
        WebAreaEngine::ChromiumBlink
    );
    assert_eq!(
        classify_web_area_engine(
            Some(&[]),
            None,
            Some("/Applications/Safari.app/Contents/MacOS/Safari")
        ),
        WebAreaEngine::WebKit("safari_or_webkit_executable")
    );
    assert_eq!(
        classify_web_area_engine(
            Some(&[]),
            None,
            Some("/Applications/Firefox.app/Contents/MacOS/firefox")
        ),
        WebAreaEngine::NonWebKitWebArea
    );
    assert_eq!(
        classify_web_area_engine(
            None,
            None,
            Some("/Applications/CustomHost.app/Contents/MacOS/CustomHost")
        ),
        WebAreaEngine::WebKit("unclassified_ax_web_area_fail_closed")
    );

    // 5. Incomplete parent walk (e.g. >64-level deep DOM): fail closed for WebKit/DOM, allow native/Chromium.
    let webkit_el_attrs: Vec<String> = ["AXValue", "AXPerformsOwnTextStitching", "AXDOMIdentifier"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let generic_dom_attrs: Vec<String> = ["AXValue", "AXDOMIdentifier"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let appkit_attrs: Vec<String> = ["AXRole", "AXValue", "AXFocused"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        classify_incomplete_parent_walk(Some(&chromium_attrs), None),
        WebAreaEngine::ChromiumBlink
    );
    assert_eq!(
        classify_incomplete_parent_walk(Some(&webkit_el_attrs), Some("/usr/bin/custom-app")),
        WebAreaEngine::WebKit("incomplete_walk_webkit_element_attributes")
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            None,
            Some(
                "/Applications/Safari Technology Preview.app/Contents/MacOS/Safari Technology Preview"
            )
        ),
        WebAreaEngine::WebKit("incomplete_walk_safari_executable")
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            Some(&generic_dom_attrs),
            Some("/Applications/Mail.app/Contents/MacOS/Mail")
        ),
        WebAreaEngine::WebKit("incomplete_walk_web_dom_fail_closed")
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            Some(&generic_dom_attrs),
            Some("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
        ),
        WebAreaEngine::NotWebArea
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            Some(&appkit_attrs),
            Some("/System/Applications/TextEdit.app/Contents/MacOS/TextEdit")
        ),
        WebAreaEngine::NotWebArea
    );
}
