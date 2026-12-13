use super::*;

fn valid_foreground() -> rwi_core::ForegroundState {
    rwi_core::ForegroundState {
        pid: 4242,
        window: "cgwindow:777".into(),
        process_start: "4242:1700000000:123456".into(),
        native_epoch: "a".repeat(64),
    }
}

fn targets_with_foreground_click(platform: &str, available: bool) -> DeviceResult {
    DeviceResult::value(json!({
        "devices": [{
            "device_id": "dev-1",
            "is_error": false,
            "state": {
                "platform": platform,
                "executor_features": {
                    "click_delivery_options": {"implemented": true}
                },
                "capabilities": [
                    {"id": "computer.act", "implemented": true, "authorized": true},
                    {"id": "computer.act_checked", "implemented": true, "authorized": true}
                ]
            }
        }],
        "targets": [{
            "target": "dev-1:w1",
            "capabilities": {
                "window_selected": true,
                "pointer_click": {
                    "implemented": true,
                    "foreground_system": {
                        "implemented": true,
                        "available": available
                    }
                }
            }
        }]
    }))
}

#[tokio::test]
async fn foreground_system_click_merges_gestures_uses_click_intent_and_reports_honest_receipt() {
    let calls = RefCell::new(Vec::<(&'static str, Value)>::new());
    let result = click(
        ClickArgs {
            target: "dev-1:w1".into(),
            request_id: "fg-click-1".into(),
            at: ClickTarget::View {
                view_id: "view-1".into(),
                x: 120.0,
                y: 80.0,
                red_marker_cluster: false,
            },
            click_count: 2,
            modifiers: vec![rwi_core::KeyModifier::Command],
            delivery: Some(rwi_core::ClickDeliveryOptions::ForegroundSystem {
                expected_foreground: valid_foreground(),
                click_count: 1,
                modifiers: vec![],
            }),
        },
        Some("dev-1".into()),
        |tool, args, _| {
            calls.borrow_mut().push((tool, args.clone()));
            let reply = match tool {
                "computer.targets" => targets_with_foreground_click("macos", true),
                "computer.resolve_view" => DeviceResult::value(json!({"reference": "ref-1"})),
                "computer.claim" => DeviceResult::value(json!({"lease": "lease-1"})),
                "computer.release" => DeviceResult::value(json!({"ok": true})),
                "computer.act" => DeviceResult::value(json!({
                    "request_id": "fg-click-1",
                    "dispatch": "dispatched",
                    "goal_verified": false,
                    "pointer_dispatch": {
                        "route": "foreground_system",
                        "api": "CGEventPost(HID)",
                        "events": [],
                        "receiver_effect": "unobserved"
                    }
                })),
                other => panic!("unexpected tool {other}"),
            };
            std::future::ready(reply)
        },
    )
    .await;

    assert!(!result.is_error, "{:?}", result.data);
    assert_eq!(
        result.data["requested_delivery"],
        json!("foreground_system")
    );
    assert_eq!(result.data["goal_verified"], json!(false));

    let calls = calls.into_inner();
    let act = calls
        .iter()
        .find(|(name, _)| *name == "computer.act")
        .unwrap();
    assert_eq!(act.1["intent"], json!("click"));
    let encoded: Value = serde_json::from_str(act.1["value"].as_str().unwrap()).unwrap();
    assert_eq!(encoded["delivery"], json!("foreground_system"));
    assert_eq!(encoded["click_count"], json!(2));
    assert_eq!(encoded["modifiers"], json!(["command"]));
    assert_eq!(
        encoded["expected_foreground"]["window"],
        json!("cgwindow:777")
    );
}

#[tokio::test]
async fn foreground_system_click_fails_closed_on_windows_unready_mac_and_bad_foreground_pre_rpc() {
    // Windows peer: capability_unavailable with zero claim/act.
    let win_calls = RefCell::new(Vec::<&'static str>::new());
    let win_res = click(
        ClickArgs {
            target: "dev-1:w1".into(),
            request_id: "fg-win-1".into(),
            at: ClickTarget::Element {
                frame: "f1".into(),
                element: "e1".into(),
                action: None,
            },
            click_count: 1,
            modifiers: vec![],
            delivery: Some(rwi_core::ClickDeliveryOptions::ForegroundSystem {
                expected_foreground: valid_foreground(),
                click_count: 1,
                modifiers: vec![],
            }),
        },
        Some("dev-1".into()),
        |tool, _, _| {
            win_calls.borrow_mut().push(tool);
            std::future::ready(targets_with_foreground_click("windows", true))
        },
    )
    .await;
    assert!(win_res.is_error);
    assert_eq!(win_res.data["code"], json!("capability_unavailable"));
    assert_eq!(win_calls.into_inner(), vec!["computer.targets"]);

    // macOS with available=false: capability_unavailable with zero claim/act.
    let unready_calls = RefCell::new(Vec::<&'static str>::new());
    let unready_res = click(
        ClickArgs {
            target: "dev-1:w1".into(),
            request_id: "fg-unready-1".into(),
            at: ClickTarget::Element {
                frame: "f1".into(),
                element: "e1".into(),
                action: None,
            },
            click_count: 1,
            modifiers: vec![],
            delivery: Some(rwi_core::ClickDeliveryOptions::ForegroundSystem {
                expected_foreground: valid_foreground(),
                click_count: 1,
                modifiers: vec![],
            }),
        },
        Some("dev-1".into()),
        |tool, _, _| {
            unready_calls.borrow_mut().push(tool);
            std::future::ready(targets_with_foreground_click("macos", false))
        },
    )
    .await;
    assert!(unready_res.is_error);
    assert_eq!(unready_res.data["code"], json!("capability_unavailable"));
    assert_eq!(unready_calls.into_inner(), vec!["computer.targets"]);

    // Bad expected_foreground (pid=0): fails BEFORE even calling computer.targets!
    let mut bad_fg = valid_foreground();
    bad_fg.pid = 0;
    let bad_calls = RefCell::new(Vec::<&'static str>::new());
    let bad_res = click(
        ClickArgs {
            target: "dev-1:w1".into(),
            request_id: "fg-bad-1".into(),
            at: ClickTarget::Element {
                frame: "f1".into(),
                element: "e1".into(),
                action: None,
            },
            click_count: 1,
            modifiers: vec![],
            delivery: Some(rwi_core::ClickDeliveryOptions::ForegroundSystem {
                expected_foreground: bad_fg,
                click_count: 1,
                modifiers: vec![],
            }),
        },
        Some("dev-1".into()),
        |tool, _, _| {
            bad_calls.borrow_mut().push(tool);
            std::future::ready(targets_with_foreground_click("macos", true))
        },
    )
    .await;
    assert!(bad_res.is_error);
    assert_eq!(bad_res.data["code"], json!("invalid_foreground_tuple"));
    assert!(bad_calls.into_inner().is_empty());

    // Conflicting click_count between top-level and delivery fails pre-RPC.
    let conflict_calls = RefCell::new(Vec::<&'static str>::new());
    let conflict_res = click(
        ClickArgs {
            target: "dev-1:w1".into(),
            request_id: "fg-conflict-1".into(),
            at: ClickTarget::Element {
                frame: "f1".into(),
                element: "e1".into(),
                action: None,
            },
            click_count: 2,
            modifiers: vec![],
            delivery: Some(rwi_core::ClickDeliveryOptions::ForegroundSystem {
                expected_foreground: valid_foreground(),
                click_count: 3,
                modifiers: vec![],
            }),
        },
        Some("dev-1".into()),
        |tool, _, _| {
            conflict_calls.borrow_mut().push(tool);
            std::future::ready(targets_with_foreground_click("macos", true))
        },
    )
    .await;
    assert!(conflict_res.is_error);
    assert_eq!(conflict_res.data["code"], json!("invalid_arguments"));
    assert!(conflict_calls.into_inner().is_empty());
}
