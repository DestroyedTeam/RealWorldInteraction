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

fn returned_act(req: &str) -> DeviceResult {
    DeviceResult::value(json!({
        "request_id": req,
        "dispatch": "returned",
        "dispatch_error": null,
        "goal_verified": false,
        "replay": "forbidden"
    }))
}

#[tokio::test]
async fn text_first_mixed_batch_initializes_baseline_and_completes_coordinate_step() {
    let geom = sample_geometry();
    let p0 = geom.desktop_point([100.0, 120.0]).unwrap();
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-mixed"})),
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
            "frame-coord",
            Some("el-focus"),
        )),
        DeviceResult::value(json!({"reference":"ref-click","point":p0})),
        returned_act("mixed-1:s1"),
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
    assert!(
        !res.is_error,
        "expected text-first mixed batch to succeed: {:?}",
        res.data
    );
    assert_eq!(res.data["completed_steps"], 2);
    assert_eq!(
        calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        [
            "computer.claim",
            "computer.observe",
            "computer.act_checked",
            "computer.observe",
            "computer.resolve",
            "computer.act",
            "computer.release",
        ]
    );
}

#[tokio::test]
async fn set_text_first_then_click_detects_mid_batch_geometry_change() {
    let geom = sample_geometry();
    let mut moved = scene_matching_geometry(42, "win-1", "frame-moved", Some("el-1"));
    moved["scene"]["image_size"] = json!([900, 600]);
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-geom"})),
        returned_act("mixed-geom:s0"),
        DeviceResult::value(moved),
        DeviceResult::value(json!({"released":true})),
    ]);
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "mixed-geom".into(),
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
async fn top_level_frame_with_omitted_element_pairs_focused_element_with_fresh_observed_frame() {
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-frame"})),
        DeviceResult::value(scene_matching_geometry(
            42,
            "win-1",
            "frame-fresh-f2",
            Some("el-from-f2"),
        )),
        returned_act("pair-frame:s0"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "pair-frame".into(),
            view_id: None,
            frame: Some("stale-top-level-f1".into()),
            actions: vec![BatchAction::TypeText {
                text: "secret".into(),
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
    let act_call = calls
        .iter()
        .find(|(tool, _, _)| *tool == "computer.act_checked")
        .expect("act_checked dispatched");
    assert_eq!(act_call.1["frame"], "frame-fresh-f2");
    assert_eq!(act_call.1["element"], "el-from-f2");
}

#[tokio::test]
async fn window_epoch_changed_hard_aborts_even_when_stop_on_error_is_false() {
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-epoch"})),
        DeviceResult::error("window_epoch_changed", "Target window epoch changed."),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = execute(
        BatchArgs {
            target: "mac:1".into(),
            request_id: "epoch-abort".into(),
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
    assert_eq!(res.data["steps"].as_array().unwrap().len(), 1);
    assert_eq!(
        calls
            .iter()
            .filter(|(t, _, _)| *t == "computer.set_text")
            .count(),
        1
    );
}
