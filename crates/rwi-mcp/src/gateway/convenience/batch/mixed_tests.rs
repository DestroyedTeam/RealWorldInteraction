use super::*;
use std::{collections::VecDeque, future::ready};

fn sample_geometry() -> ViewGeometry {
    ViewGeometry::from_mapping(&json!({
        "view_size": [600, 400],
        "original_size": [1200, 800],
        "view_to_original": [2.0, 0.0, 0.0, 2.0, 0.5, 0.5],
        "original_to_desktop": [0.5, 0.0, 0.0, 0.5, 100.0, 50.0]
    }))
    .unwrap()
}

fn scene_matching_geometry(pid: u64, window: &str, frame: &str, focused: Option<&str>) -> Value {
    let mut adapter_status = json!({
        "observation_consistency": {
            "window_occluded": false
        }
    });
    if let Some(el) = focused {
        adapter_status["focused_element_ids"] = json!([el]);
    }
    json!({
        "frame": frame,
        "artifact_id": "art-2",
        "input_domain_fenced": false,
        "scene": {
            "binding": {
                "scope": {"pid": pid, "window": window},
                "mutation_context": {"window_title": "TextEdit"}
            },
            "image_size": [1200, 800],
            "pixel_to_desktop": [0.5, 0.0, 0.0, 0.5, 100.0, 50.0],
            "blocked": false,
            "mutation_ready": true
        },
        "adapter_status": adapter_status
    })
}

fn resolve_view_ok(pid: u64, window: &str, point: [f64; 2]) -> DeviceResult {
    DeviceResult::value(json!({
        "reference": "ref-view",
        "point": point,
        "scope": {"pid": pid, "window": window}
    }))
}

fn returned_act(req: &str) -> DeviceResult {
    DeviceResult::value(json!({
        "request_id": req,
        "dispatch": "returned",
        "dispatch_error": null,
        "goal_verified": false,
        "replay": "forbidden"
    }))
}

fn nested_set_text_returned(req: &str) -> DeviceResult {
    DeviceResult::value(
        json!({"receipt":{"request_id":req,"frame":"frame-0","scope":{"pid":42,"window":"win-1"},"dispatch":"returned","dispatch_error":null,"system_accepted":true,"goal_verified":false,"replay":"forbidden","deduplicated":false},"value_readback":{"setter_status":0,"setter_attempts":1},"grounding_invalidated":{"scope":"same_app_cached_aliases"}}),
    )
}

fn nested_set_text_rejected_before_dispatch(req: &str, code: &str) -> DeviceResult {
    DeviceResult::value(
        json!({"receipt":{"request_id":req,"frame":"frame-0","scope":{"pid":42,"window":"win-1"},"dispatch":"rejected_before_dispatch","dispatch_error":{"code":code,"message":"Policy rejected set_text before native setter."},"system_accepted":null,"goal_verified":false,"replay":"forbidden","deduplicated":false},"value_readback":null,"grounding_invalidated":null}),
    )
}

#[tokio::test]
async fn text_first_mixed_batch_prevalidates_view_id_and_completes_coordinate_steps() {
    let geom = sample_geometry();
    let p0 = geom.desktop_point([100.0, 120.0]).unwrap();
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-mixed"})),
        resolve_view_ok(42, "win-1", p0),
        DeviceResult::value(scene_matching_geometry(
            42,
            "win-1",
            "frame-text",
            Some("el-focus"),
        )),
        returned_act("mixed-1:s0"),
        DeviceResult::value(scene_matching_geometry(
            42,
            "win-1",
            "frame-coord-1",
            Some("el-focus"),
        )),
        DeviceResult::value(json!({"reference":"ref-click-1","point":p0})),
        returned_act("mixed-1:s1"),
        // 3rd step: window identity changes on 2nd click -> must abort!
        DeviceResult::value(scene_matching_geometry(
            42,
            "win-2-switched",
            "frame-coord-2",
            Some("el-focus"),
        )),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "mixed-1".into(),
            view_id: Some("view-1".into()),
            frame: None,
            actions: vec![
                BatchAction::TypeText {
                    text: "hello".into(),
                    frame: None,
                    element: None,
                },
                BatchAction::Click {
                    x: 100.0,
                    y: 120.0,
                    click_count: 1,
                },
                BatchAction::Click {
                    x: 110.0,
                    y: 120.0,
                    click_count: 1,
                },
            ],
            stop_on_error: true,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
        },
        Some(geom),
        |tool, args, cleanup| {
            calls.push((tool, args, cleanup));
            ready(replies.pop_front().expect("planned reply"))
        },
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert!(res.is_error);
    assert_eq!(res.data["completed_steps"], 2);
    assert_eq!(res.data["code"], "batch_window_geometry_changed");
    assert_eq!(
        calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        [
            "computer.claim",
            "computer.resolve_view",
            "computer.observe",
            "computer.act_checked",
            "computer.observe",
            "computer.resolve",
            "computer.act",
            "computer.observe",
            "computer.release",
        ]
    );
}

#[tokio::test]
async fn text_first_mixed_batch_catches_same_size_window_switch_via_view_id_baseline() {
    let geom = sample_geometry();
    let p0 = geom.desktop_point([20.0, 20.0]).unwrap();
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-switch"})),
        resolve_view_ok(42, "win-original", p0),
        nested_set_text_returned("mixed-switch:s0"),
        // Same image_size and pixel_to_desktop, DIFFERENT window id!
        DeviceResult::value(scene_matching_geometry(
            42,
            "win-other-same-size",
            "frame-after",
            Some("el-1"),
        )),
        DeviceResult::value(json!({"released":true})),
    ]);
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "mixed-switch".into(),
            view_id: Some("view-1".into()),
            frame: Some("frame-0".into()),
            actions: vec![
                BatchAction::SetText {
                    text: "alpha".into(),
                    frame: None,
                    element: "el-1".into(),
                },
                BatchAction::Click {
                    x: 20.0,
                    y: 20.0,
                    click_count: 1,
                },
            ],
            stop_on_error: true,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
        },
        Some(geom),
        |_, _, _| ready(replies.pop_front().expect("planned reply")),
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert!(res.is_error);
    assert_eq!(res.data["completed_steps"], 1);
    assert_eq!(res.data["code"], "batch_window_geometry_changed");
}

#[tokio::test]
async fn nested_set_text_policy_rejection_extracts_code_hard_aborts_and_preserves_unmutated_state()
{
    // 1. Nested `window_epoch_changed` inside `receipt.dispatch_error` MUST hard-abort even when `stop_on_error=false`.
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-epoch"})),
        nested_set_text_rejected_before_dispatch("epoch-nested:s0", "window_epoch_changed"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "epoch-nested".into(),
            view_id: None,
            frame: Some("frame-0".into()),
            actions: vec![
                BatchAction::SetText {
                    text: "first".into(),
                    frame: None,
                    element: "el-1".into(),
                },
                BatchAction::SetText {
                    text: "second-must-not-run".into(),
                    frame: None,
                    element: "el-1".into(),
                },
            ],
            stop_on_error: false,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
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
    assert!(res.is_error);
    assert_eq!(res.data["code"], "window_epoch_changed");
    assert_eq!(res.data["stopped_early"], true);
    assert_eq!(
        calls
            .iter()
            .filter(|(t, _, _)| *t == "computer.set_text")
            .count(),
        1
    );

    // 2. Non-fatal nested `rejected_before_dispatch` (`focus_element_changed`) with `stop_on_error=false`
    // MUST NOT mark `mutated=true`, so step 1 reuses `args.frame` without redundant observe and succeeds!
    let mut replies2 = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-nofault"})),
        nested_set_text_rejected_before_dispatch("pre-reject:s0", "focus_element_changed"),
        nested_set_text_returned("pre-reject:s1"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls2 = Vec::new();
    let res2 = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "pre-reject".into(),
            view_id: None,
            frame: Some("frame-0".into()),
            actions: vec![
                BatchAction::SetText {
                    text: "first".into(),
                    frame: None,
                    element: "el-1".into(),
                },
                BatchAction::SetText {
                    text: "second".into(),
                    frame: None,
                    element: "el-2".into(),
                },
            ],
            stop_on_error: false,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
        },
        None,
        |tool, args, cleanup| {
            calls2.push((tool, args, cleanup));
            ready(replies2.pop_front().expect("planned reply"))
        },
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert!(res2.is_error);
    assert_eq!(res2.data["completed_steps"], 1);
    assert_eq!(res2.data["steps"][0]["code"], "focus_element_changed");
    assert_eq!(res2.data["steps"][1]["ok"], true);
    assert_eq!(
        calls2
            .iter()
            .filter(|(t, _, _)| *t == "computer.observe")
            .count(),
        0,
        "rejected_before_dispatch must not invalidate pre-batch frame"
    );
}

#[tokio::test]
async fn latest_frame_beats_stale_args_frame_and_coordinate_step_clears_latest_frame() {
    let geom = sample_geometry();
    let p0 = geom.desktop_point([10.0, 10.0]).unwrap();
    // Sequence (`stop_on_error=false`, `args.frame=Some("stale-args-f0")`):
    // s0: type_text (element=None) -> observes "f1-observed", then rejected_before_dispatch (mutated stays false, latest_frame="f1-observed")
    // s1: set_text (element=Some) -> MUST use "f1-observed" (NOT stale "stale-args-f0"), rejected_before_dispatch
    // s2: click -> mutates! MUST clear `latest_frame = None`!
    // s3: set_text (element=Some) -> MUST observe fresh "f2-post-click" (NOT "f1-observed" or "stale-args-f0")!
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-frames"})),
        resolve_view_ok(42, "win-1", p0),
        DeviceResult::value(scene_matching_geometry(
            42,
            "win-1",
            "f1-observed",
            Some("el-focus"),
        )),
        DeviceResult::value(json!({
            "dispatch": "rejected_before_dispatch",
            "native_dispatch_entered": false,
            "dispatch_error": {"code": "focus_element_changed"}
        })),
        nested_set_text_rejected_before_dispatch("frames:s1", "focus_element_changed"),
        resolve_view_ok(42, "win-1", p0),
        returned_act("frames:s2"),
        DeviceResult::value(scene_matching_geometry(
            42,
            "win-1",
            "f2-post-click",
            Some("el-focus"),
        )),
        nested_set_text_returned("frames:s3"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "frames".into(),
            view_id: Some("view-1".into()),
            frame: Some("stale-args-f0".into()),
            actions: vec![
                BatchAction::TypeText {
                    text: "a".into(),
                    frame: None,
                    element: None,
                },
                BatchAction::SetText {
                    text: "b".into(),
                    frame: None,
                    element: "el-1".into(),
                },
                BatchAction::Click {
                    x: 10.0,
                    y: 10.0,
                    click_count: 1,
                },
                BatchAction::SetText {
                    text: "c".into(),
                    frame: None,
                    element: "el-1".into(),
                },
            ],
            stop_on_error: false,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
        },
        Some(geom),
        |tool, args, cleanup| {
            calls.push((tool, args, cleanup));
            ready(replies.pop_front().expect("planned reply"))
        },
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert_eq!(res.data["completed_steps"], 2);
    let set_text_frames: Vec<&str> = calls
        .iter()
        .filter(|(t, _, _)| *t == "computer.set_text")
        .map(|(_, a, _)| a["frame"].as_str().unwrap())
        .collect();
    assert_eq!(
        set_text_frames,
        vec!["f1-observed", "f2-post-click"],
        "s1 must prefer latest_frame over stale args.frame, and s3 must re-observe after coordinate click"
    );
}

#[tokio::test]
async fn pure_set_text_and_press_key_need_no_view_id_with_nested_receipt() {
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-semantic"})),
        DeviceResult::value(json!({"frame":"set-frame"})),
        nested_set_text_returned("semantic-batch:s0"),
        returned_act("semantic-batch:s1"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let result = execute(
        BatchArgs {
            target: "target".into(),
            request_id: "semantic-batch".into(),
            view_id: None,
            frame: None,
            actions: vec![
                BatchAction::SetText {
                    element: "input".into(),
                    text: "hello".into(),
                    frame: None,
                },
                BatchAction::PressKey {
                    key: "enter".into(),
                    element: Some("input".into()),
                    frame: Some("set-frame".into()),
                    preparation: None,
                },
            ],
            stop_on_error: true,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
        },
        None,
        |_, _, _| ready(replies.pop_front().expect("planned reply")),
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert!(!result.is_error, "{result:?}");
    assert_eq!(result.data["completed_steps"], 2);
    assert!(result.data.get("view_id").is_none());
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
