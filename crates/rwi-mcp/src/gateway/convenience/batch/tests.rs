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

fn scene_matching_geometry(pid: u64, window: &str) -> Value {
    json!({
        "frame": "fresh-frame",
        "artifact_id": "art-2",
        "input_domain_fenced": false,
        "scene": {
            "binding": {
                "scope": {"pid": pid, "window": window},
                "mutation_context": {"window_title": "Krita"}
            },
            "image_size": [1200, 800],
            "pixel_to_desktop": [0.5, 0.0, 0.0, 0.5, 100.0, 50.0],
            "blocked": false,
            "mutation_ready": true
        },
        "adapter_status": {
            "observation_consistency": {
                "window_occluded": false
            }
        }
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

#[test]
fn multi_waypoint_builder_paces_arc_length_with_strictly_increasing_timestamps() {
    let pts = [
        [100.0, 100.0],
        [110.0, 100.0],
        [160.0, 100.0],
        [160.0, 140.0],
    ];
    let waypoints = build_drag_waypoints(&pts, 500);
    assert_eq!(waypoints.len(), 4);
    assert_eq!(waypoints[0], json!({"at_ms": 0, "offset": [0.0, 0.0]}));
    assert_eq!(waypoints[3], json!({"at_ms": 500, "offset": [60.0, 40.0]}));
    let times: Vec<u64> = waypoints
        .iter()
        .map(|w| w["at_ms"].as_u64().unwrap())
        .collect();
    assert!(times.windows(2).all(|w| w[0] < w[1]));
    let path: rwi_core::trajectory::DragPath =
        serde_json::from_value(json!({"waypoints": waypoints})).unwrap();
    assert!(path.validate().is_ok());
}

#[test]
fn drag_argument_validation_rejects_mixed_or_out_of_range_inputs() {
    assert!(extract_drag_points(Some([1., 2.]), Some([3., 4.]), None, 500).is_ok());
    assert!(extract_drag_points(None, None, Some(vec![[1., 2.], [3., 4.], [5., 6.]]), 500).is_ok());
    assert!(
        extract_drag_points(
            Some([1., 2.]),
            Some([3., 4.]),
            Some(vec![[1., 2.], [3., 4.]]),
            500
        )
        .is_err()
    );
    assert!(extract_drag_points(None, None, Some(vec![[1., 2.]]), 500).is_err());
    assert!(extract_drag_points(None, None, Some(vec![[1., 2.]; 129]), 500).is_err());
    assert!(extract_drag_points(None, None, Some(vec![[1., 2.]; 30]), 20).is_err());
}

#[tokio::test]
async fn multi_waypoint_drag_uses_cached_view_geometry_without_extra_resolve_rpcs() {
    let geom = sample_geometry();
    let p0 = geom.desktop_point([10.0, 20.0]).unwrap();
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"reference":"ref-0","point":p0})),
        DeviceResult::value(json!({"lease":"lease-1"})),
        returned_act("drag-curve"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let res = drag(
        DragArgs {
            target: "krita".into(),
            request_id: "drag-curve".into(),
            view_id: "view-1".into(),
            from: None,
            to: None,
            points: Some(vec![[10.0, 20.0], [50.0, 20.0], [90.0, 60.0], [10.0, 20.0]]),
            duration_ms: 400,
        },
        Some(geom),
        |tool, args, cleanup| {
            calls.push((tool, args, cleanup));
            ready(replies.pop_front().expect("planned reply"))
        },
    )
    .await;
    assert!(!res.is_error);
    assert_eq!(
        calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        [
            "computer.resolve_view",
            "computer.claim",
            "computer.act",
            "computer.release"
        ]
    );
    let waypoints = calls[2].1["intent"]["drag"]["waypoints"]
        .as_array()
        .unwrap();
    assert_eq!(waypoints.len(), 4);
    assert_eq!(waypoints[0]["at_ms"], 0);
    assert_eq!(waypoints[3]["at_ms"], 400);
    assert_eq!(waypoints[3]["offset"], json!([0.0, 0.0]));
}

#[tokio::test]
async fn batch_executes_multi_step_sequence_revalidates_geometry_and_takes_one_final_snapshot() {
    let geom = sample_geometry();
    let p0 = geom.desktop_point([10.0, 10.0]).unwrap();
    let p1 = geom.desktop_point([20.0, 30.0]).unwrap();
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-b"})),
        // Step 0 (click): uses initial resolve_view
        DeviceResult::value(
            json!({"reference":"ref-0","point":p0,"scope":{"pid":77,"window":"cgwindow:10"}}),
        ),
        returned_act("batch-1:s0"),
        // Step 2 (drag): re-observes fresh frame, checks unchanged geometry, resolves fresh pixel
        DeviceResult::value(scene_matching_geometry(77, "cgwindow:10")),
        DeviceResult::value(
            json!({"reference":"ref-1","point":p1,"scope":{"pid":77,"window":"cgwindow:10"}}),
        ),
        returned_act("batch-1:s2"),
        // Lease release BEFORE snapshot
        DeviceResult::value(json!({"released":true})),
        // Final snapshot: observe + image
        DeviceResult::value(scene_matching_geometry(77, "cgwindow:10")),
        DeviceResult {
            is_error: false,
            data: json!({
                "view_id": "view-2",
                "mapping": {
                    "view_size": [600, 400],
                    "original_size": [1200, 800],
                    "view_to_original": [2.0, 0.0, 0.0, 2.0, 0.5, 0.5],
                    "original_to_desktop": [0.5, 0.0, 0.0, 0.5, 100.0, 50.0]
                },
                "input_reference_available": true
            }),
            images: vec![rwi_core::device::DeviceImage {
                mime: "image/png".into(),
                base64: "ZmFrZQ==".into(),
            }],
        },
    ]);
    let mut calls = Vec::new();
    let mut remembered = Vec::new();
    let res = execute(
        BatchArgs {
            target: "krita".into(),
            request_id: "batch-1".into(),
            view_id: Some("view-1".into()),
            frame: None,
            actions: vec![
                BatchAction::Click {
                    x: 10.0,
                    y: 10.0,
                    click_count: 1,
                },
                BatchAction::Wait { ms: 25 },
                BatchAction::Drag {
                    from: None,
                    to: None,
                    points: Some(vec![[20.0, 30.0], [80.0, 30.0], [80.0, 90.0]]),
                    duration_ms: 300,
                },
            ],
            stop_on_error: true,
            snapshot_after: true,
            max_edge: 1280,
            step_settle_ms: 0,
        },
        Some(geom),
        |tool, args, cleanup| {
            calls.push((tool, args, cleanup));
            ready(replies.pop_front().expect("planned reply"))
        },
        |_| ready(true),
        |target, view_id, _| remembered.push((target.to_owned(), view_id.to_owned())),
    )
    .await;
    assert!(!res.is_error, "{res:?}");
    assert_eq!(res.data["completed_steps"], 3);
    assert_eq!(res.data["total_steps"], 3);
    assert_eq!(res.data["goal_verified"], false);
    assert_eq!(res.data["replay"], "forbidden");
    assert_eq!(res.data["snapshot"]["view_id"], "view-2");
    assert_eq!(res.images.len(), 1);
    assert_eq!(remembered, vec![("krita".into(), "view-2".into())]);
    assert_eq!(
        calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        [
            "computer.claim",
            "computer.resolve_view",
            "computer.act",
            "computer.observe",
            "computer.resolve",
            "computer.act",
            "computer.release",
            "computer.observe",
            "computer.image",
        ]
    );
    assert_eq!(calls[2].1["request_id"], "batch-1:s0");
    assert_eq!(calls[5].1["request_id"], "batch-1:s2");
    assert!(calls[6].2, "lease release must be cleanup=true");
}

#[tokio::test]
async fn batch_aborts_immediately_if_window_moves_or_resizes_mid_batch() {
    let geom = sample_geometry();
    let p0 = geom.desktop_point([10.0, 10.0]).unwrap();
    let mut shifted = scene_matching_geometry(77, "cgwindow:10");
    shifted["scene"]["pixel_to_desktop"] = json!([0.5, 0.0, 0.0, 0.5, 250.0, 50.0]);
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-b"})),
        DeviceResult::value(
            json!({"reference":"ref-0","point":p0,"scope":{"pid":77,"window":"cgwindow:10"}}),
        ),
        returned_act("shift-1:s0"),
        DeviceResult::value(shifted),
        DeviceResult::value(json!({"released":true})),
    ]);
    let res = execute(
        BatchArgs {
            target: "krita".into(),
            request_id: "shift-1".into(),
            view_id: Some("view-1".into()),
            frame: None,
            actions: vec![
                BatchAction::Click {
                    x: 10.0,
                    y: 10.0,
                    click_count: 1,
                },
                BatchAction::Click {
                    x: 30.0,
                    y: 30.0,
                    click_count: 1,
                },
                BatchAction::Click {
                    x: 40.0,
                    y: 40.0,
                    click_count: 1,
                },
            ],
            stop_on_error: false, // Hard-abort MUST ignore stop_on_error=false!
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
    assert_eq!(res.data["code"], "batch_window_geometry_changed");
    assert_eq!(res.data["completed_steps"], 1);
    assert_eq!(res.data["failed_step"], 1);
    assert_eq!(res.data["stopped_early"], true);
    assert_eq!(res.data["steps"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn batch_settles_and_refreshes_once_on_pre_dispatch_surface_change_never_after_dispatch() {
    let geom = sample_geometry();
    let p0 = geom.desktop_point([10.0, 10.0]).unwrap();
    let p1 = geom.desktop_point([30.0, 30.0]).unwrap();
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-s"})),
        DeviceResult::value(
            json!({"reference":"ref-0","point":p0,"scope":{"pid":77,"window":"cgwindow:10"}}),
        ),
        returned_act("settle-1:s0"),
        DeviceResult::value(scene_matching_geometry(77, "cgwindow:10")),
        DeviceResult::value(json!({"reference":"ref-1","point":p1})),
        // Pre-dispatch rejection on step 1: zero input sent -> 1 bounded settle refresh allowed.
        DeviceResult {
            is_error: true,
            data: json!({
                "code": "local_pixel_surface_changed",
                "dispatch": "rejected_before_dispatch",
                "native_dispatch_entered": false,
                "message": "Canvas flushed after prior stroke."
            }),
            images: vec![],
        },
        DeviceResult::value(scene_matching_geometry(77, "cgwindow:10")),
        DeviceResult::value(json!({"reference":"ref-1-fresh","point":p1})),
        returned_act("settle-1:s1:r1"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut sleeps = Vec::new();
    let mut act_ids = Vec::new();
    let res = execute(
        BatchArgs {
            target: "krita".into(),
            request_id: "settle-1".into(),
            view_id: Some("view-1".into()),
            frame: None,
            actions: vec![
                BatchAction::Click {
                    x: 10.0,
                    y: 10.0,
                    click_count: 1,
                },
                BatchAction::Click {
                    x: 30.0,
                    y: 30.0,
                    click_count: 1,
                },
            ],
            stop_on_error: true,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 50,
        },
        Some(geom),
        |tool, args, _| {
            if tool == "computer.act" {
                act_ids.push(args["request_id"].as_str().unwrap().to_owned());
            }
            ready(replies.pop_front().expect("planned reply"))
        },
        |d| {
            sleeps.push(d.as_millis() as u64);
            ready(true)
        },
        |_, _, _| {},
    )
    .await;
    assert!(!res.is_error, "{res:?}");
    assert_eq!(res.data["completed_steps"], 2);
    assert_eq!(res.data["steps"][1]["settled_retry"], json!(true));
    assert_eq!(sleeps, vec![50, PRE_DISPATCH_SETTLE_RETRY_MS]);
    assert_eq!(
        act_ids,
        vec!["settle-1:s0", "settle-1:s1", "settle-1:s1:r1"]
    );
    // Never retry once native_dispatch_entered is true!
    let post_dispatch = DeviceResult {
        is_error: true,
        data: json!({
            "code": "local_pixel_surface_changed",
            "dispatch": "uncertain",
            "native_dispatch_entered": true
        }),
        images: vec![],
    };
    assert!(!pre_dispatch_surface_retryable(
        &post_dispatch,
        "local_pixel_surface_changed"
    ));
}

fn semantic_args(actions: Vec<BatchAction>) -> BatchArgs {
    BatchArgs {
        target: "editor".into(),
        request_id: "semantic-batch".into(),
        view_id: None,
        frame: None,
        actions,
        stop_on_error: true,
        snapshot_after: false,
        max_edge: 1280,
        step_settle_ms: 0,
    }
}

#[tokio::test]
async fn mixed_click_type_and_key_steps_share_one_lease_and_redact_text() {
    let geom = sample_geometry();
    let point = geom.desktop_point([10.0, 10.0]).unwrap();
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-one"})),
        DeviceResult::value(json!({
            "reference":"ref-click",
            "point":point,
            "scope":{"pid":7,"window":"editor-window"}
        })),
        returned_act("semantic-batch:s0"),
        DeviceResult::value(json!({
            "frame":"focused-frame",
            "adapter_status":{"focused_element_ids":["input"]}
        })),
        returned_act("semantic-batch:s1"),
        returned_act("semantic-batch:s2"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let result = execute(
        BatchArgs {
            target: "editor".into(),
            request_id: "semantic-batch".into(),
            view_id: Some("view-1".into()),
            frame: None,
            actions: vec![
                BatchAction::Click {
                    x: 10.0,
                    y: 10.0,
                    click_count: 1,
                },
                BatchAction::TypeText {
                    text: "SECRET-DO-NOT-RETURN".into(),
                    element: None,
                    frame: None,
                },
                BatchAction::PressKey {
                    key: "enter".into(),
                    element: Some("input".into()),
                    frame: Some("focused-frame".into()),
                    preparation: None,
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
    assert!(!result.is_error, "{result:?}");
    assert_eq!(result.data["completed_steps"], 3);
    assert_eq!(
        calls.iter().map(|call| call.0).collect::<Vec<_>>(),
        [
            "computer.claim",
            "computer.resolve_view",
            "computer.act",
            "computer.observe",
            "computer.act_checked",
            "computer.act_checked",
            "computer.release",
        ]
    );
    let mutation_calls: Vec<_> = calls
        .iter()
        .filter(|call| matches!(call.0, "computer.act" | "computer.act_checked"))
        .collect();
    assert_eq!(
        mutation_calls
            .iter()
            .map(|call| call.1["request_id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "semantic-batch:s0",
            "semantic-batch:s1",
            "semantic-batch:s2"
        ]
    );
    assert!(calls.iter().all(|call| call.1["lease"] != "lease-two"));
    let serialized = serde_json::to_string(&result.data).unwrap();
    assert!(!serialized.contains("SECRET-DO-NOT-RETURN"));
    assert!(
        result.data["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|step| step.get("text").is_none() && step.get("value").is_none())
    );
}

#[tokio::test]
async fn pure_set_text_and_press_key_need_no_view_id() {
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-semantic"})),
        DeviceResult::value(json!({"frame":"set-frame"})),
        returned_act("semantic-batch:s0"),
        returned_act("semantic-batch:s1"),
        DeviceResult::value(json!({"released":true})),
    ]);
    let result = execute(
        semantic_args(vec![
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
        ]),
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
async fn stop_on_error_aborts_keyboard_steps_without_replay() {
    let mut replies = VecDeque::from([
        DeviceResult::value(json!({"lease":"lease-fail"})),
        DeviceResult::error("native_rejected", "Do not replay this request."),
        DeviceResult::value(json!({"released":true})),
    ]);
    let mut calls = Vec::new();
    let result = execute(
        semantic_args(vec![
            BatchAction::TypeText {
                text: "one-shot".into(),
                element: Some("input".into()),
                frame: Some("frame".into()),
            },
            BatchAction::PressKey {
                key: "enter".into(),
                element: Some("input".into()),
                frame: Some("frame".into()),
                preparation: None,
            },
        ]),
        None,
        |tool, args, cleanup| {
            calls.push((tool, args, cleanup));
            ready(replies.pop_front().expect("planned reply"))
        },
        |_| ready(true),
        |_, _, _| {},
    )
    .await;
    assert!(result.is_error);
    assert_eq!(result.data["failed_step"], 0);
    assert_eq!(result.data["completed_steps"], 0);
    assert_eq!(
        calls.iter().map(|call| call.0).collect::<Vec<_>>(),
        ["computer.claim", "computer.act_checked", "computer.release"]
    );
    assert_eq!(calls[1].1["request_id"], "semantic-batch:s0");
    assert_eq!(result.data["steps"].as_array().unwrap().len(), 1);
    assert!(result.data["steps"][0].get("text").is_none());
}

#[test]
fn semantic_batch_validation_rejects_empty_type_nul_set_text_and_invalid_key() {
    let cases = [
        BatchAction::TypeText {
            text: String::new(),
            element: None,
            frame: None,
        },
        BatchAction::SetText {
            element: "input".into(),
            text: "bad\0text".into(),
            frame: Some("frame".into()),
        },
        BatchAction::PressKey {
            key: String::new(),
            element: Some("input".into()),
            frame: Some("frame".into()),
            preparation: None,
        },
    ];
    for action in cases {
        assert!(validate_batch(&semantic_args(vec![action])).is_err());
    }
}
