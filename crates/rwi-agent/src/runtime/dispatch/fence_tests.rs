use super::*;

#[test]
fn preparation_only_uncertainty_requires_complete_native_evidence_and_clean_release() {
    let mut result = DeviceResult::value(json!({
        "dispatch": "uncertain",
        "dispatch_error": {
            "code": "stale_reference",
            "diagnostic": {"dispatch_evidence": {
                "version": 1,
                "kind": "macos_background_preparation_only",
                "api": "CGEventPostToPid",
                "preparation_event": "NSApplicationActivatedEventType",
                "preparation_events": 1,
                "requested_input_events": 0,
                "held_input_resources": false,
                "replay_allowed": false
            }}
        }
    }));
    assert!(!needs_input_fence(true, true, true, &result));
    assert!(needs_input_fence(true, true, false, &result));
    result.data["resource_release_uncertain"] = json!(true);
    assert!(needs_input_fence(true, true, true, &result));
    result.data["resource_release_uncertain"] = json!(false);
    for (field, wrong) in [
        ("version", json!(2)),
        ("kind", json!("unknown")),
        ("api", json!("AXUIElementPerformAction")),
        ("preparation_event", json!("mouseDown")),
        ("preparation_events", json!(0)),
        ("requested_input_events", json!(1)),
        ("requested_input_events", json!("0")),
        ("held_input_resources", json!(true)),
        ("held_input_resources", json!("false")),
        ("replay_allowed", json!(true)),
    ] {
        let mut invalid = result.clone();
        invalid.data["dispatch_error"]["diagnostic"]["dispatch_evidence"][field] = wrong;
        assert!(needs_input_fence(true, true, true, &invalid), "{field}");
    }
    for field in [
        "version",
        "kind",
        "api",
        "preparation_event",
        "preparation_events",
        "requested_input_events",
        "held_input_resources",
        "replay_allowed",
    ] {
        let mut invalid = result.clone();
        invalid.data["dispatch_error"]["diagnostic"]["dispatch_evidence"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            needs_input_fence(true, true, true, &invalid),
            "missing {field}"
        );
    }
}

#[test]
fn balanced_sequence_stop_requires_exact_completed_pair_proof_and_clean_release() {
    let mut result = DeviceResult::value(json!({
        "dispatch": "uncertain",
        "dispatch_error": {
            "code": "input_anchor_changed",
            "diagnostic": {
                "hit_object_changed": true,
                "dispatch_evidence": {
                    "version": 1,
                    "kind": "macos_balanced_sequence_stopped",
                    "api": "CGEventPostToPid",
                    "completed_pairs": 1,
                    "posted_events": 2,
                    "unpaired_downs": 0,
                    "held_input_resources": false,
                    "replay_allowed": false
                }
            }
        }
    }));
    assert!(!needs_input_fence(true, true, true, &result));
    assert!(needs_input_fence(true, true, false, &result));
    result.data["resource_release_uncertain"] = json!(true);
    assert!(needs_input_fence(true, true, true, &result));
    result.data["resource_release_uncertain"] = json!(false);
    for (field, wrong) in [
        ("version", json!(2)),
        ("kind", json!("macos_background_preparation_only")),
        ("api", json!("CGEventPost(HID)")),
        ("completed_pairs", json!(0)),
        ("completed_pairs", json!(2)),
        ("posted_events", json!(1)),
        ("posted_events", json!(3)),
        ("unpaired_downs", json!(1)),
        ("held_input_resources", json!(true)),
        ("replay_allowed", json!(true)),
    ] {
        let mut invalid = result.clone();
        invalid.data["dispatch_error"]["diagnostic"]["dispatch_evidence"][field] = wrong;
        assert!(needs_input_fence(true, true, true, &invalid), "{field}");
    }
    for field in [
        "version",
        "kind",
        "api",
        "completed_pairs",
        "posted_events",
        "unpaired_downs",
        "held_input_resources",
        "replay_allowed",
    ] {
        let mut invalid = result.clone();
        invalid.data["dispatch_error"]["diagnostic"]["dispatch_evidence"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            needs_input_fence(true, true, true, &invalid),
            "missing {field}"
        );
    }
}

#[test]
fn cleanup_uncertainty_is_not_mistaken_for_a_clean_pre_dispatch_rejection() {
    let rejection = DeviceResult::error("foreground_changed", "Reobserve, no dispatch.");
    assert!(!needs_input_fence(true, false, true, &rejection));
    assert!(needs_input_fence(true, false, false, &rejection));
    assert!(needs_input_fence(true, true, true, &rejection));
    assert!(!needs_input_fence(false, false, true, &rejection));
    let mut cleanup = rejection.clone();
    cleanup.data["resource_release_uncertain"] = true.into();
    assert!(needs_input_fence(true, false, true, &cleanup));
}

#[test]
fn ax_effect_uncertainty_does_not_require_unrelated_hardware_to_be_idle() {
    let mut result = DeviceResult::error("native_action_unconfirmed", "Inspect; never replay.");
    result.data["dispatch"] = json!("uncertain");
    result.data["dispatch_error"] = json!({
        "code": "native_action_unconfirmed",
        "diagnostic": {"api":"AXUIElementPerformAction", "held_input_resources":false, "replay_allowed":false}
    });
    assert!(!needs_input_fence(true, true, true, &result));
    assert!(needs_input_fence(true, true, false, &result));
    result.data["resource_release_uncertain"] = json!(true);
    assert!(needs_input_fence(true, true, true, &result));
    result.data["resource_release_uncertain"] = json!(false);
    for evidence in [Value::Null, json!(true), json!("false")] {
        result.data["dispatch_error"]["diagnostic"]["held_input_resources"] = evidence;
        assert!(needs_input_fence(true, true, true, &result));
    }
    result.data["dispatch_error"]["diagnostic"]["held_input_resources"] = json!(false);
    result.data["dispatch_error"]["diagnostic"]["api"] = json!("CGEventPostToPid");
    assert!(needs_input_fence(true, true, true, &result));
}

#[test]
fn panic_fences_the_domain_before_owned_permits_are_dropped() {
    let domain = Arc::new(InputDomain {
        key: "synthetic".into(),
        gate: Arc::new(tokio::sync::Semaphore::new(1)),
        fenced: AtomicBool::new(false),
    });
    let context = Arc::new(tokio::sync::Semaphore::new(1));
    let ownership = WorkerOwnership {
        domain: domain.clone(),
        writes: true,
        _context: context.clone().try_acquire_owned().unwrap(),
        _input: Some(domain.gate.clone().try_acquire_owned().unwrap()),
    };
    assert_eq!(domain.gate.available_permits(), 0);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _owned = ownership;
        panic!("synthetic worker panic");
    }));
    assert!(result.is_err());
    assert!(domain.fenced.load(Ordering::Acquire));
    assert_eq!(domain.gate.available_permits(), 1);
    assert_eq!(context.available_permits(), 1);
}
