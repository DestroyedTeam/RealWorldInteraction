use super::*;
use std::future::ready;

#[tokio::test]
async fn unblocked_wait_fails_closed_on_unknown_modal_and_matches_when_cleared() {
    let mut seq = vec![
        // Poll 1: blocked == null (unknown) -> must fail closed (Pending).
        DeviceResult::value(json!({"frame": "f1", "scene": {"blocked": null}})),
        // Poll 2: system modal present even if blocked == false -> Pending.
        DeviceResult::value(json!({
            "frame": "f2",
            "scene": {"blocked": false},
            "adapter_status": {
                "observation_consistency": {
                    "window_occluded": true,
                    "system_modal_present": true,
                    "occluding_windows": [{
                        "owner_name": "CoreServicesUIAgent",
                        "system_modal_likely": true,
                        "interruption_class": "protected_security_modal",
                        "requires_human_action": true
                    }]
                }
            }
        })),
        // Poll 3: ordinary app occlusion (default allow_ordinary_occlusion=false) -> Pending.
        DeviceResult::value(json!({
            "frame": "f3",
            "scene": {"blocked": false},
            "adapter_status": {
                "observation_consistency": {
                    "window_occluded": true,
                    "occluding_windows": [{
                        "owner_name": "Notes",
                        "interruption_class": "ordinary_app_interruption",
                        "requires_human_action": false
                    }]
                }
            }
        })),
        // Poll 4: blocked == false but missing/null window_occluded -> fail closed in strict mode.
        DeviceResult::value(json!({"frame": "f4-missing-occ", "scene": {"blocked": false}})),
        // Poll 5: standalone system_modal_present with window_occluded=false -> must still stay Pending.
        DeviceResult::value(json!({
            "frame": "f5-standalone-modal",
            "scene": {"blocked": false},
            "adapter_status": {
                "observation_consistency": {
                    "window_occluded": false,
                    "system_modal_present": true
                }
            }
        })),
        // Poll 6: standalone interruption.requires_human_action with window_occluded=false -> Pending.
        DeviceResult::value(json!({
            "frame": "f6-standalone-human",
            "scene": {"blocked": false},
            "adapter_status": {
                "window_occluded": false,
                "interruption": {"requires_human_action": true, "primary_class": "protected_security_modal"}
            }
        })),
        // Poll 7: positively unblocked AND positively unoccluded -> Matched.
        DeviceResult::value(json!({
            "frame": "f7",
            "scene": {"blocked": false},
            "adapter_status": {"observation_consistency": {"window_occluded": false}}
        })),
    ]
    .into_iter();
    let args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:window",
        "condition": {"kind": "unblocked"},
        "timeout_ms": 2000,
        "poll_interval_ms": 50
    }))
    .unwrap();
    let res = wait_for(
        args,
        None,
        |tool, payload, writes| {
            assert_eq!(tool, "computer.observe");
            assert_eq!(payload["inline_image"], false);
            assert!(!writes);
            ready(seq.next().unwrap())
        },
        |_| ready(true),
    )
    .await;
    assert!(!res.is_error);
    assert_eq!(res.data["matched"], true);
    assert_eq!(res.data["condition"], "unblocked");
    assert_eq!(res.data["polls"], 7);
    assert_eq!(res.data["match"]["frame"], "f7");
    assert_eq!(res.data["match"]["blocked"], false);
    assert_eq!(res.data["match"]["window_occluded"], false);
    assert_eq!(res.data["input_sent"], false);
}

#[tokio::test]
async fn unblocked_wait_allow_ordinary_occlusion_permits_app_overlap_but_refuses_modal() {
    let ordinary = DeviceResult::value(json!({
        "frame": "f-ord",
        "scene": {"blocked": false},
        "adapter_status": {
            "window_occluded": true,
            "occluding_windows": [{
                "owner_name": "Notes",
                "interruption_class": "ordinary_app_interruption",
                "requires_human_action": false
            }]
        }
    }));
    let allow_args: WaitForArgs = serde_json::from_value(json!({
        "target": "win:inst:window",
        "condition": {"kind": "unblocked", "allow_ordinary_occlusion": true},
        "timeout_ms": 1000,
        "poll_interval_ms": 50
    }))
    .unwrap();
    let ok = wait_for(
        allow_args,
        None,
        |_, _, _| ready(ordinary.clone()),
        |_| ready(false),
    )
    .await;
    assert!(!ok.is_error);
    assert_eq!(ok.data["matched"], true);
    assert_eq!(ok.data["match"]["window_occluded"], true);

    let security_modal = DeviceResult::value(json!({
        "frame": "f-sec",
        "scene": {"blocked": false},
        "adapter_status": {
            "window_occluded": true,
            "occluding_windows": [{
                "owner_name": "consent.exe",
                "interruption_class": "elevated_uipi_modal",
                "requires_human_action": true
            }]
        }
    }));
    let still_blocked: WaitForArgs = serde_json::from_value(json!({
        "target": "win:inst:window",
        "condition": {"kind": "unblocked", "allow_ordinary_occlusion": true},
        "timeout_ms": 1000,
        "poll_interval_ms": 50
    }))
    .unwrap();
    let blocked_res = wait_for(
        still_blocked,
        None,
        |_, _, _| ready(security_modal.clone()),
        |_| ready(false),
    )
    .await;
    assert!(blocked_res.is_error);
    assert_eq!(
        blocked_res.data["last_observed"]["requires_human_action"],
        true
    );
    // Standalone system_modal_present without window_occluded=true must still refuse even with allow_ordinary_occlusion=true.
    let standalone_modal = DeviceResult::value(json!({
        "frame": "f-modal-only",
        "scene": {"blocked": false},
        "adapter_status": {"window_occluded": false, "system_modal_present": true}
    }));
    let modal_args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:window",
        "condition": {"kind": "unblocked", "allow_ordinary_occlusion": true},
        "timeout_ms": 1000,
        "poll_interval_ms": 50
    }))
    .unwrap();
    let modal_res = wait_for(
        modal_args,
        None,
        |_, _, _| ready(standalone_modal.clone()),
        |_| ready(false),
    )
    .await;
    assert!(modal_res.is_error);
    assert_eq!(
        modal_res.data["last_observed"]["system_modal_present"],
        true
    );
    assert!(
        validate_wait_for(
            &serde_json::from_value(json!({"condition": {"kind": "unblocked"}})).unwrap()
        )
        .is_err()
    );
}

#[tokio::test]
async fn unblocked_wait_monotonically_escalates_conflicting_layers_and_occluding_human_rows() {
    // 1. Conflicting window_occluded: observation_consistency=false, adapter_status=true -> Pending.
    let conflicting_occluded = DeviceResult::value(json!({
        "frame": "f-conflict-occ",
        "scene": {"blocked": false},
        "adapter_status": {
            "window_occluded": true,
            "observation_consistency": {"window_occluded": false}
        }
    }));
    // 2. Conflicting interruption: observation_consistency has benign requires_human_action=false,
    //    native_details has requires_human_action=true -> must escalate to Pending even with allow_ordinary_occlusion=true.
    let conflicting_interruption = DeviceResult::value(json!({
        "frame": "f-conflict-int",
        "scene": {"blocked": false},
        "adapter_status": {
            "window_occluded": false,
            "observation_consistency": {
                "window_occluded": false,
                "interruption": {
                    "primary_class": "ordinary_app_interruption",
                    "requires_human_action": false
                }
            },
            "native_details": {
                "interruption": {
                    "primary_class": "protected_security_modal",
                    "requires_human_action": true
                }
            }
        }
    }));
    // 3. window_occluded=false everywhere, but occluding_windows[*] contains a requires_human_action=true row -> Pending.
    let unoccluded_human_row = DeviceResult::value(json!({
        "frame": "f-human-row",
        "scene": {"blocked": false},
        "adapter_status": {
            "window_occluded": false,
            "observation_consistency": {"window_occluded": false},
            "native_details": {
                "occluding_windows": [{
                    "owner_name": "CoreServicesUIAgent",
                    "interruption_class": "protected_security_modal",
                    "requires_human_action": true
                }]
            }
        }
    }));

    // 4. Combined escalation (`P3-006`): layer 0 carries an ordinary interruption
    //    (requires_human_action=false) while layer 1's occluding_windows[*] carries an
    //    elevated human-action modal -> synthesized interruption must override layer 0.
    let ordinary_int_vs_human_row = DeviceResult::value(json!({
        "frame": "f-int-vs-human-row",
        "scene": {"blocked": false},
        "adapter_status": {
            "window_occluded": false,
            "observation_consistency": {
                "window_occluded": false,
                "interruption": {
                    "primary_class": "app_popup_overlay",
                    "requires_human_action": false
                }
            },
            "occluding_windows": [{
                "owner_name": "consent.exe",
                "interruption_class": "elevated_uipi_modal",
                "requires_human_action": true
            }]
        }
    }));

    // Strict mode rejects conflicting window_occluded=false vs true.
    let strict_args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:window",
        "condition": {"kind": "unblocked"},
        "timeout_ms": 1000,
        "poll_interval_ms": 50
    }))
    .unwrap();
    let r1 = wait_for(
        strict_args,
        None,
        |_, _, _| ready(conflicting_occluded.clone()),
        |_| ready(false),
    )
    .await;
    assert!(r1.is_error);
    assert_eq!(r1.data["last_observed"]["window_occluded"], true);

    // Even with allow_ordinary_occlusion=true, higher-severity interruption and occluding_windows human rows stay blocked.
    for case in [
        conflicting_interruption,
        unoccluded_human_row,
        ordinary_int_vs_human_row,
    ] {
        let args: WaitForArgs = serde_json::from_value(json!({
            "target": "mac:inst:window",
            "condition": {"kind": "unblocked", "allow_ordinary_occlusion": true},
            "timeout_ms": 1000,
            "poll_interval_ms": 50
        }))
        .unwrap();
        let res = wait_for(args, None, |_, _, _| ready(case.clone()), |_| ready(false)).await;
        assert!(
            res.is_error,
            "expected timeout/pending for {:?}",
            case.data["frame"]
        );
        assert_eq!(
            res.data["last_observed"]["requires_human_action"], true,
            "expected requires_human_action=true for {:?}",
            case.data["frame"]
        );
        if case.data["frame"] == "f-int-vs-human-row" {
            assert_eq!(
                res.data["last_observed"]["interruption"]["primary_class"],
                "elevated_uipi_modal"
            );
        }
    }
}
