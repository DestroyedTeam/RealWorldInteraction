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
        // Poll 4: clean unblocked -> Matched.
        DeviceResult::value(json!({"frame": "f4", "scene": {"blocked": false}})),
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
    assert_eq!(res.data["polls"], 4);
    assert_eq!(res.data["match"]["frame"], "f4");
    assert_eq!(res.data["match"]["blocked"], false);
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
    assert!(
        validate_wait_for(
            &serde_json::from_value(json!({"condition": {"kind": "unblocked"}})).unwrap()
        )
        .is_err()
    );
}
