use super::*;
use crate::fault;

#[test]
fn classes_round_trip_and_only_policy_is_non_recoverable() {
    for class in FaultClass::ALL {
        assert_eq!(FaultClass::parse(class.as_str()), Some(class));
        assert_eq!(class.recoverable(), class != FaultClass::PolicyDenied);
        assert_eq!(class.rwi_policy_denial(), class == FaultClass::PolicyDenied);
        assert!(!class.guidance().is_empty());
    }
    assert_eq!(FaultClass::parse("banned"), None);
    assert_eq!(
        FaultClass::TransientInputHeld.default_retry_after_ms(),
        Some(TRANSIENT_INPUT_HELD_RETRY_AFTER_MS)
    );
    assert_eq!(FaultClass::PolicyDenied.default_retry_after_ms(), None);
    assert_eq!(
        FaultClass::UserConsentDialogRequired.default_retry_after_ms(),
        None
    );
}

#[test]
fn code_mapping_separates_transient_modal_and_policy() {
    assert_eq!(
        class_for_code("native_input_resources_held"),
        Some(FaultClass::TransientInputHeld)
    );
    assert_eq!(
        class_for_code("physical_input_active"),
        Some(FaultClass::TransientInputHeld)
    );
    assert_eq!(class_for_code("user_active"), Some(FaultClass::UserActive));
    assert_eq!(
        class_for_code("window_blocked_by_modal"),
        Some(FaultClass::ExternalModalDetected)
    );
    assert_eq!(
        class_for_code("input_permission_missing"),
        Some(FaultClass::UserConsentDialogRequired)
    );
    assert_eq!(
        class_for_code("principal_denied"),
        Some(FaultClass::PolicyDenied)
    );
    assert_eq!(class_for_code("stale_reference"), None);
    assert_eq!(class_for_code("foreground_changed"), None);
}

#[test]
fn macos_top_window_evidence_classifies_system_dialogs() {
    let tcc = json!({"system_modal_present": true, "top_on_screen_windows": [
        {"owner_name":"Finder","system_modal_likely":false,"interruption_class":"ordinary_app_interruption"},
        {"owner_name":"UserNotificationCenter","system_modal_likely":true,
         "interruption_class":"protected_security_modal","requires_human_action":true}
    ]});
    assert_eq!(
        classify("foreground_identity_unavailable", Some(&tcc)),
        Some(FaultClass::UserConsentDialogRequired)
    );
    let save = json!({"top_on_screen_windows": [
        {"owner_name":"CoreServicesUIAgent","system_modal_likely":true,
         "interruption_class":"dismissible_os_dialog","requires_human_action":false}
    ]});
    assert_eq!(
        classify("foreground_changed", Some(&save)),
        Some(FaultClass::ExternalModalDetected)
    );
    // Snapshot-shaped interruption summary and bare system_modal_present.
    let snap = json!({"interruption":{"primary_class":"dismissible_os_dialog",
        "top_interrupter":{"interruption_class":"protected_security_modal"}}});
    assert_eq!(
        class_from_modal_evidence(&snap),
        Some(FaultClass::UserConsentDialogRequired)
    );
    assert_eq!(
        class_from_modal_evidence(&json!({"system_modal_present": true})),
        Some(FaultClass::ExternalModalDetected)
    );
    assert_eq!(
        class_from_modal_evidence(&json!({"system_modal_present": false})),
        None
    );
    // Nested capability diagnostics.
    assert_eq!(
        class_from_modal_evidence(&json!({"foreground_diagnostics": tcc})),
        Some(FaultClass::UserConsentDialogRequired)
    );
}

#[test]
fn windows_popup_policy_classes_map_to_external_modal_families() {
    let uac = json!({"occluding_windows":[{"interruption_class":"elevated_uipi_modal"}]});
    assert_eq!(
        classify("target_blocked", Some(&uac)),
        Some(FaultClass::UserConsentDialogRequired)
    );
    let ordinary = json!({"occluding_windows":[{"interruption_class":"dismissible_os_dialog"}]});
    assert_eq!(
        classify("window_blocked_by_modal", Some(&ordinary)),
        Some(FaultClass::ExternalModalDetected)
    );
}

#[test]
fn policy_and_explicit_source_classification_are_never_overridden() {
    let modal = json!({"system_modal_present": true});
    assert_eq!(
        classify("principal_denied", Some(&modal)),
        Some(FaultClass::PolicyDenied)
    );
    // Regression (T2-P1-001): conflicting diagnostic.classification / retry_after_ms
    // can NEVER downgrade a PolicyDenied code to recoverable.
    for code in [
        "permission_denied",
        "sensitive_target_refused",
        "principal_denied",
        "existing_window_not_authorized",
    ] {
        let conflicting = json!({
            "classification": "user_active",
            "recoverable": true,
            "retry_after_ms": 500,
            "rwi_policy_denial": false,
            "system_modal_present": true
        });
        assert_eq!(
            classify(code, Some(&conflicting)),
            Some(FaultClass::PolicyDenied)
        );

        let mut payload =
            json!({"code": code, "message": "denied", "diagnostic": conflicting.clone()});
        assert_eq!(
            annotate_error_data(&mut payload),
            Some(FaultClass::PolicyDenied)
        );
        assert_eq!(payload["diagnostic"][CLASSIFICATION], "policy_denied");
        assert_eq!(payload["diagnostic"][RECOVERABLE], false);
        assert_eq!(payload["diagnostic"][RWI_POLICY_DENIAL], true);
        assert!(payload["diagnostic"].get(RETRY_AFTER_MS).is_none());

        let mut err = fault(code, "denied");
        err.diagnostic = Some(Box::new(conflicting));
        assert_eq!(annotate_fault(&mut err), Some(FaultClass::PolicyDenied));
        let d = err.diagnostic.as_deref().unwrap();
        assert_eq!(d[CLASSIFICATION], "policy_denied");
        assert_eq!(d[RECOVERABLE], false);
        assert_eq!(d[RWI_POLICY_DENIAL], true);
        assert!(d.get(RETRY_AFTER_MS).is_none());
    }
    let explicit = json!({"classification":"transient_input_held","system_modal_present":true});
    assert_eq!(
        classify("foreground_changed", Some(&explicit)),
        Some(FaultClass::TransientInputHeld)
    );
    // Modal evidence is ignored for unrelated codes.
    assert_eq!(classify("stale_reference", Some(&modal)), None);
}

#[test]
fn annotate_preserves_existing_diagnostic_fields_and_wraps_non_objects() {
    let mut error = fault("user_active", "Yield.");
    error.diagnostic = Some(Box::new(json!({"replay_allowed": false})));
    annotate(&mut error, FaultClass::UserActive, Some(1_750));
    let d = error.diagnostic.as_deref().unwrap();
    assert_eq!(d["replay_allowed"], false);
    assert_eq!(d[CLASSIFICATION], "user_active");
    assert_eq!(d[RECOVERABLE], true);
    assert_eq!(d[RETRY_AFTER_MS], 1_750);
    assert_eq!(d[RWI_POLICY_DENIAL], false);

    let mut wrapped = fault("principal_denied", "No.");
    wrapped.diagnostic = Some(Box::new(json!("raw")));
    annotate(&mut wrapped, FaultClass::PolicyDenied, None);
    let d = wrapped.diagnostic.as_deref().unwrap();
    assert_eq!(d["detail"], "raw");
    assert_eq!(d[RECOVERABLE], false);
    assert!(d.get(RETRY_AFTER_MS).is_none());
    assert_eq!(d[RWI_POLICY_DENIAL], true);
}

#[test]
fn error_payload_annotation_is_additive_and_skips_unknown_codes() {
    let mut data = json!({"code":"native_input_resources_held","message":"m"});
    assert_eq!(
        annotate_error_data(&mut data),
        Some(FaultClass::TransientInputHeld)
    );
    assert_eq!(data["diagnostic"][CLASSIFICATION], "transient_input_held");
    assert_eq!(
        data["diagnostic"][RETRY_AFTER_MS],
        TRANSIENT_INPUT_HELD_RETRY_AFTER_MS
    );
    assert_eq!(data["message"], "m");

    let mut unknown = json!({"code":"stale_reference","message":"m"});
    assert_eq!(annotate_error_data(&mut unknown), None);
    assert!(unknown.get("diagnostic").is_none());

    // A source-provided retry hint survives gateway re-annotation.
    let mut hinted = json!({"code":"user_active","diagnostic":{"retry_after_ms": 900}});
    annotate_error_data(&mut hinted);
    assert_eq!(hinted["diagnostic"][RETRY_AFTER_MS], 900);

    let mut fault_value = fault("secure_event_input_active", "x");
    assert_eq!(
        annotate_fault(&mut fault_value),
        Some(FaultClass::UserConsentDialogRequired)
    );
    assert_eq!(
        summary(FaultClass::ExternalModalDetected, None)[RETRY_AFTER_MS],
        EXTERNAL_MODAL_RETRY_AFTER_MS
    );
}
