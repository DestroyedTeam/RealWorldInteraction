//! Focus-resolution and pre-dispatch error envelope tests for `computer.batch`.
use super::*;
use std::collections::VecDeque;
use std::future::ready;

fn returned_act(op: &str) -> DeviceResult {
    DeviceResult::value(json!({
        "operation_id": op,
        "dispatch": "returned",
        "dispatch_error": null,
        "goal_verified": false
    }))
}

#[tokio::test]
async fn macos_ax_coverage_focused_element_ids_resolves_omitted_element() {
    let mac_observe = json!({
        "frame": "mac-frame-1",
        "scene": {
            "binding": {"scope": {"pid": 77, "window": "cgwindow:99"}},
            "blocked": false,
            "mutation_ready": true
        },
        "adapter_status": {
            "observation_consistency": {
                "ax_coverage_after": {
                    "complete": true,
                    "focused_element_ids": ["mac-focused-text-field"]
                }
            }
        }
    });
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-mac-focus"})),
        DeviceResult::value(mac_observe),
        returned_act("mac-omit-el:s0"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "mac-omit-el".into(),
            view_id: None,
            frame: None,
            actions: vec![BatchAction::TypeText {
                text: "hello-mac".into(),
                frame: None,
                element: None,
            }],
            stop_on_error: true,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
            diff_from: None,
            snapshot_limit: None,
        },
        None,
        |tool, args, cleanup| {
            calls.push((tool, args, cleanup));
            ready(replies.pop_front().expect("planned reply"))
        },
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert!(!res.is_error, "{:?}", res.data);
    let act = calls
        .iter()
        .find(|(t, _, _)| *t == "computer.act_checked")
        .expect("act_checked called");
    assert_eq!(act.1["frame"], "mac-frame-1");
    assert_eq!(act.1["element"], "mac-focused-text-field");
}

#[tokio::test]
async fn flat_dispatch_precheck_error_with_native_dispatch_entered_false_keeps_unmutated_state() {
    // Exact `rwi-agent/src/runtime/dispatch.rs:213` flat pre-dispatch error envelope (no `dispatch` key).
    let flat_precheck_err = DeviceResult {
        is_error: true,
        data: json!({
            "code": "focus_element_changed",
            "message": "Exact enabled/visible/revision facts changed or unknown; no setter.",
            "native_dispatch_entered": false
        }),
        images: vec![],
    };
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-flat-err"})),
        flat_precheck_err,
        returned_act("flat-pre:s1"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "flat-pre".into(),
            view_id: None,
            frame: Some("frame-pre".into()),
            actions: vec![
                BatchAction::TypeText {
                    text: "first".into(),
                    frame: None,
                    element: Some("el-1".into()),
                },
                BatchAction::TypeText {
                    text: "second".into(),
                    frame: None,
                    element: Some("el-2".into()),
                },
            ],
            stop_on_error: false,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
            diff_from: None,
            snapshot_limit: None,
        },
        None,
        |tool, args, cleanup| {
            calls.push((tool, args, cleanup));
            ready(replies.pop_front().expect("planned reply"))
        },
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert_eq!(res.data["completed_steps"], 1);
    assert_eq!(res.data["steps"][0]["code"], "focus_element_changed");
    assert_eq!(res.data["steps"][1]["ok"], true);
    assert_eq!(
        calls
            .iter()
            .filter(|(t, _, _)| *t == "computer.observe")
            .count(),
        0,
        "flat native_dispatch_entered=false error must not falsely invalidate args.frame"
    );
}

#[tokio::test]
async fn contradictory_returned_dispatch_with_error_still_marks_mutated() {
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-contradict"})),
        DeviceResult {
            is_error: true,
            data: json!({
                "code": "post_check_failed",
                "dispatch": "returned",
                "native_dispatch_entered": false
            }),
            images: vec![],
        },
        DeviceResult::value(json!({
            "frame": "f2",
            "scene": {"binding": {"scope": {"pid": 9, "window": "w1"}}}
        })),
        returned_act("batch-contradict:s1"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "batch-contradict".into(),
            view_id: None,
            frame: Some("f1".into()),
            actions: vec![
                BatchAction::TypeText {
                    text: "a".into(),
                    frame: None,
                    element: Some("e1".into()),
                },
                BatchAction::TypeText {
                    text: "b".into(),
                    frame: None,
                    element: Some("e2".into()),
                },
            ],
            stop_on_error: false,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
            diff_from: None,
            snapshot_limit: None,
        },
        None,
        |t, a, c| {
            calls.push((t, a, c));
            ready(replies.pop_front().expect("planned reply"))
        },
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert_eq!(res.data["completed_steps"], 1);
    assert_eq!(
        calls
            .iter()
            .filter(|(t, _, _)| *t == "computer.observe")
            .count(),
        1,
        "contradictory dispatch=returned must conservatively mark maybe_mutated and refresh frame"
    );
}

#[tokio::test]
async fn click_modifiers_triple_click_and_horizontal_scroll_wire_encoding() {
    // 1. Standalone ClickArgs: triple click + modifiers -> Intent::Click with JSON payload,
    //    while AX action + modifiers and experimental delivery + modifiers fail closed.
    let triple_mod: ClickArgs = serde_json::from_value(json!({
        "target": "mac:1",
        "request_id": "click-tm",
        "click_count": 3,
        "modifiers": ["shift", "cmd", "shift"],
        "at": {"kind": "view", "view_id": "v1", "x": 12.0, "y": 24.0}
    }))
    .unwrap();
    let mut click_calls = Vec::new();
    let mut click_replies = VecDeque::from([
        DeviceResult::value(json!({"reference": "ref-1"})),
        DeviceResult::value(json!({"lease": "l-tm"})),
        returned_act("click-tm"),
        DeviceResult::value(json!({"released": true})),
    ]);
    let res = click(triple_mod, None, |t, a, c| {
        click_calls.push((t, a, c));
        ready(click_replies.pop_front().unwrap())
    })
    .await;
    assert!(!res.is_error, "{:?}", res.data);
    let act = click_calls
        .iter()
        .find(|(t, _, _)| *t == "computer.act")
        .unwrap();
    assert_eq!(act.1["intent"], "click");
    assert_eq!(
        act.1["value"],
        r#"{"click_count":3,"modifiers":["command","shift"]}"#
    );

    // AXPress + modifiers must fail before any RPC.
    let ax_mod: ClickArgs = serde_json::from_value(json!({
        "target": "mac:1",
        "request_id": "click-ax-mod",
        "modifiers": ["command"],
        "at": {"kind": "element", "frame": "f1", "element": "e1", "action": "AXPress"}
    }))
    .unwrap();
    assert!(validate_click_delivery(&ax_mod).is_err());

    // Experimental delivery + modifiers must fail before any RPC.
    let exp_mod: ClickArgs = serde_json::from_value(json!({
        "target": "mac:1",
        "request_id": "click-exp-mod",
        "modifiers": ["shift"],
        "delivery": {"delivery": "background_skylight_experimental"},
        "at": {"kind": "view", "view_id": "v1", "x": 12.0, "y": 24.0}
    }))
    .unwrap();
    assert!(validate_click_delivery(&exp_mod).is_err());

    // 2. Standalone ScrollArgs: horizontal-only uses JSON, vertical-only preserves legacy scalar.
    let h_args: ScrollArgs = serde_json::from_value(json!({
        "target": "mac:1",
        "request_id": "scroll-h",
        "delta_x": -180,
        "at": {"kind": "element", "frame": "f1", "element": "e1"}
    }))
    .unwrap();
    let mut h_calls = Vec::new();
    let mut h_replies = VecDeque::from([
        DeviceResult::value(json!({"lease": "l-sh"})),
        returned_act("scroll-h"),
        DeviceResult::value(json!({"released": true})),
    ]);
    let h_res = scroll(h_args, |t, a, c| {
        h_calls.push((t, a, c));
        ready(h_replies.pop_front().unwrap())
    })
    .await;
    assert!(!h_res.is_error, "{:?}", h_res.data);
    let h_act = h_calls
        .iter()
        .find(|(t, _, _)| *t == "computer.act_checked")
        .unwrap();
    assert_eq!(h_act.1["value"], r#"{"delta_x":-180,"delta_y":0}"#);

    // Dual-zero scroll must fail closed before any lease.
    let zero_args: ScrollArgs = serde_json::from_value(json!({
        "target": "mac:1",
        "request_id": "scroll-zero",
        "at": {"kind": "element", "frame": "f1", "element": "e1"}
    }))
    .unwrap();
    let zero_res = scroll(zero_args, |_, _, _| async {
        panic!("dual-zero scroll must not call device")
    })
    .await;
    assert!(zero_res.is_error);

    // 3. BatchAction::Click (triple + modifier) & BatchAction::Scroll (delta_x).
    let geom = ViewGeometry::from_mapping(&json!({
        "view_size": [600, 400],
        "original_size": [1200, 800],
        "view_to_original": [2.0, 0.0, 0.0, 2.0, 0.5, 0.5],
        "original_to_desktop": [0.5, 0.0, 0.0, 0.5, 100.0, 50.0]
    }))
    .unwrap();
    let p0 = geom.desktop_point([10.0, 20.0]).unwrap();
    let mut b_calls = Vec::new();
    let mut b_replies = VecDeque::from([
        DeviceResult::value(json!({"lease": "l-b"})),
        DeviceResult::value(json!({
            "reference": "r-click",
            "point": p0,
            "scope": {"pid": 5, "window": "w1"}
        })),
        returned_act("b-w4:s0"),
        DeviceResult::value(json!({
            "frame": "f-after-click",
            "artifact_id": "art-2",
            "input_domain_fenced": false,
            "scene": {
                "binding": {"scope": {"pid": 5, "window": "w1"}},
                "image_size": [1200, 800],
                "pixel_to_desktop": [0.5, 0.0, 0.0, 0.5, 100.0, 50.0],
                "blocked": false,
                "mutation_ready": true
            },
            "adapter_status": {"observation_consistency": {"window_occluded": false}}
        })),
        DeviceResult::value(json!({
            "reference": "r-scroll",
            "point": p0,
            "scope": {"pid": 5, "window": "w1"}
        })),
        returned_act("b-w4:s1"),
        DeviceResult::value(json!({"released": true})),
    ]);
    let b_res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "b-w4".into(),
            view_id: Some("v1".into()),
            frame: None,
            actions: vec![
                BatchAction::Click {
                    x: 10.0,
                    y: 20.0,
                    click_count: 3,
                    modifiers: vec![rwi_core::KeyModifier::Alt],
                },
                BatchAction::Scroll {
                    x: 10.0,
                    y: 20.0,
                    delta_x: 120,
                    delta_y: -60,
                },
            ],
            stop_on_error: true,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
            diff_from: None,
            snapshot_limit: None,
        },
        Some(geom),
        |t, a, c| {
            b_calls.push((t, a, c));
            ready(b_replies.pop_front().unwrap())
        },
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert!(!b_res.is_error, "{:?}", b_res.data);
    let acts: Vec<_> = b_calls
        .iter()
        .filter(|(t, _, _)| *t == "computer.act")
        .collect();
    assert_eq!(acts.len(), 2);
    assert_eq!(acts[0].1["intent"], "click");
    assert_eq!(
        acts[0].1["value"],
        r#"{"click_count":3,"modifiers":["alt"]}"#
    );
    assert_eq!(acts[1].1["intent"], "scroll");
    assert_eq!(acts[1].1["value"], r#"{"delta_x":120,"delta_y":-60}"#);
}
