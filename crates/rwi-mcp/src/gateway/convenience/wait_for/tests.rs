use super::*;
use std::{collections::VecDeque, future::ready};

#[tokio::test]
async fn window_wait_polls_until_present_and_sends_no_input() {
    let mut replies = VecDeque::from(vec![
        DeviceResult::value(
            json!({"catalog_id":"c1","enumeration_complete":true,"matching_windows":0,"windows":[]}),
        ),
        DeviceResult::value(
            json!({"catalog_id":"c2","enumeration_complete":true,"matching_windows":1,"windows":[
                {"window":"cgwindow:99","pid":512,"title":"NemessixPaste","visible":true}
            ]}),
        ),
    ]);
    let mut calls = Vec::new();
    let args = WaitForArgs {
        target: Some("mac:inst:desktop".into()),
        device_id: None,
        condition: WaitCondition::Window {
            pid: Some(512),
            title_contains: Some("nemessix".into()),
            owner_contains: None,
            visible: Some(true),
            present: true,
        },
        timeout_ms: 5000,
        poll_interval_ms: 100,
    };
    let result = wait_for(
        args,
        None,
        |tool, a, cleanup| {
            calls.push((tool, a, cleanup));
            ready(replies.pop_front().unwrap())
        },
        |_| ready(true),
    )
    .await;
    assert!(!result.is_error);
    assert_eq!(result.data["matched"], true);
    assert_eq!(result.data["polls"], 2);
    assert_eq!(result.data["input_sent"], false);
    assert_eq!(result.data["match"]["window"]["window"], "cgwindow:99");
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, "computer.discover");
}

#[tokio::test]
async fn foreground_wait_matches_exact_pid_and_window() {
    let fg1 = json!({"pid":10,"window":"cgwindow:1","process_start":"10:1","native_epoch":"a".repeat(64)});
    let fg2 = json!({"pid":42,"window":"cgwindow:7","process_start":"42:1","native_epoch":"b".repeat(64)});
    let reply = |fg: Value| {
        DeviceResult::value(json!({
            "devices": [{"device_id":"mac","is_error":false,"state":{"context_valid":true,"live_desktop_facts":{"values":{"current_foreground":fg}}}}],
            "targets": []
        }))
    };
    let mut replies = VecDeque::from(vec![reply(fg1), reply(fg2)]);
    let args = WaitForArgs {
        target: None,
        device_id: Some("mac".into()),
        condition: WaitCondition::Foreground {
            pid: Some(42),
            window: Some("cgwindow:7".into()),
        },
        timeout_ms: 5000,
        poll_interval_ms: 100,
    };
    let result = wait_for(
        args,
        None,
        |_, _, _| ready(replies.pop_front().unwrap()),
        |_| ready(true),
    )
    .await;
    assert!(!result.is_error);
    assert_eq!(result.data["polls"], 2);
    assert_eq!(result.data["match"]["foreground"]["pid"], 42);
}

#[tokio::test]
async fn control_wait_supports_disappearance_and_cancellation() {
    let with_btn = DeviceResult::value(json!({
        "frame": "f1",
        "scene": {"elements": [{"id":"e1","name":"Loading","role":"AXStaticText","value":"Wait"}]}
    }));
    let without_btn = DeviceResult::value(json!({
        "frame": "f2",
        "adapter_status": {"observation_consistency": {"ax_coverage_after": {"complete": true}}},
        "scene": {"elements": [{"id":"e2","name":"Ready","role":"AXButton","value":""}]}
    }));
    let mut replies = VecDeque::from(vec![with_btn.clone(), without_btn]);
    let args = WaitForArgs {
        target: Some("mac:inst:win".into()),
        device_id: None,
        condition: WaitCondition::Control {
            query: Some("loading".into()),
            role: None,
            value_contains: None,
            present: false,
        },
        timeout_ms: 5000,
        poll_interval_ms: 100,
    };
    let result = wait_for(
        args,
        None,
        |_, _, _| ready(replies.pop_front().unwrap()),
        |_| ready(true),
    )
    .await;
    assert!(!result.is_error);
    assert_eq!(result.data["polls"], 2);
    assert_eq!(result.data["match"]["present"], false);

    // Cancellation returns wait_cancelled cleanly without extra polls.
    let mut cancel_replies = VecDeque::from(vec![with_btn]);
    let args = WaitForArgs {
        target: Some("mac:inst:win".into()),
        device_id: None,
        condition: WaitCondition::Control {
            query: Some("ready".into()),
            role: None,
            value_contains: None,
            present: true,
        },
        timeout_ms: 5000,
        poll_interval_ms: 100,
    };
    let cancelled = wait_for(
        args,
        None,
        |_, _, _| ready(cancel_replies.pop_front().unwrap()),
        |_| ready(false),
    )
    .await;
    assert!(cancelled.is_error);
    assert_eq!(cancelled.data["code"], "wait_cancelled");
    assert_eq!(cancelled.data["polls"], 1);
}

#[tokio::test]
async fn invalid_wait_args_refuse_before_any_rpc() {
    let mut called = false;
    let args = WaitForArgs {
        target: None,
        device_id: None,
        condition: WaitCondition::Window {
            pid: Some(1),
            title_contains: None,
            owner_contains: None,
            visible: None,
            present: true,
        },
        timeout_ms: 5000,
        poll_interval_ms: 100,
    };
    let result = wait_for(
        args,
        None,
        |_, _, _| {
            called = true;
            ready(DeviceResult::value(json!({})))
        },
        |_| ready(true),
    )
    .await;
    assert!(result.is_error);
    assert_eq!(result.data["code"], "invalid_arguments");
    assert!(!called);
}

#[tokio::test]
async fn multiple_devices_without_device_id_refuses_foreground_wait() {
    let fg = json!({"pid":42,"window":"cgwindow:7","process_start":"42:1","native_epoch":"b".repeat(64)});
    let two_devices = DeviceResult::value(json!({
        "devices": [
            {"device_id":"mac","is_error":false,"state":{"context_valid":true,"live_desktop_facts":{"values":{"current_foreground":fg}}}},
            {"device_id":"win","is_error":false,"state":{"context_valid":true,"live_desktop_facts":{"values":{"current_foreground":fg}}}}
        ],
        "targets": []
    }));
    let args = WaitForArgs {
        target: None,
        device_id: None,
        condition: WaitCondition::Foreground {
            pid: Some(42),
            window: None,
        },
        timeout_ms: 5000,
        poll_interval_ms: 100,
    };
    let result = wait_for(
        args,
        None,
        |_, _, _| ready(two_devices.clone()),
        |_| ready(true),
    )
    .await;
    assert!(result.is_error);
    assert_eq!(result.data["code"], "invalid_arguments");
}

#[tokio::test]
async fn window_wait_matches_owner_contains_and_forwards_filter_to_discover() {
    let mut replies = VecDeque::from(vec![DeviceResult::value(json!({
        "catalog_id": "c1",
        "enumeration_complete": true,
        "matching_windows": 1,
        "windows": [{
            "window": "cgwindow:18119",
            "pid": 50453,
            "title": "Nexus / Resume Update and AI Harness Design",
            "owner_name": "T3 Code (Beta)",
            "bundle_id": "com.t3tools.t3code"
        }]
    }))]);
    let mut calls = Vec::new();
    let args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:desktop",
        "condition": {
            "kind": "window",
            "owner_contains": "T3 Code"
        },
        "timeout_ms": 2000,
        "poll_interval_ms": 100
    }))
    .unwrap();
    let result = wait_for(
        args,
        None,
        |tool, a, cleanup| {
            calls.push((tool, a, cleanup));
            ready(replies.pop_front().unwrap())
        },
        |_| ready(true),
    )
    .await;
    assert!(!result.is_error);
    assert_eq!(result.data["matched"], true);
    assert_eq!(
        result.data["match"]["window"]["owner_name"],
        "T3 Code (Beta)"
    );
    assert_eq!(calls[0].1["owner_contains"], "T3 Code");
}

#[tokio::test]
async fn window_wait_handles_unicode_case_pagination_and_fail_closed_absence() {
    // 1. Unicode case-folding aligns with discover (Ä <-> ä).
    let mut unicode_replies = VecDeque::from(vec![DeviceResult::value(json!({
        "catalog_id": "c-uni",
        "enumeration_complete": true,
        "matching_windows": 1,
        "windows": [{"window": "cgwindow:5", "pid": 77, "title": "Äpfel_PoC.txt", "owner_name": "TextEdit"}]
    }))]);
    let unicode_args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:desktop",
        "condition": {"kind": "window", "title_contains": "äpfel"},
        "timeout_ms": 1000,
        "poll_interval_ms": 100
    }))
    .unwrap();
    let unicode_res = wait_for(
        unicode_args,
        None,
        |_, _, _| ready(unicode_replies.pop_front().unwrap()),
        |_| ready(true),
    )
    .await;
    assert!(!unicode_res.is_error);
    assert_eq!(
        unicode_res.data["match"]["window"]["title"],
        "Äpfel_PoC.txt"
    );

    // 2. Multi-page pagination walks next_cursor to find page-2 matches.
    let mut paged_replies = VecDeque::from(vec![
        DeviceResult::value(json!({
            "catalog_id": "c-page",
            "enumeration_complete": true,
            "next_cursor": "c-page/8",
            "matching_windows": 9,
            "windows": [{"window": "cgwindow:1", "pid": 10, "title": "Other", "owner_name": "Chrome"}]
        })),
        DeviceResult::value(json!({
            "catalog_id": "c-page",
            "enumeration_complete": true,
            "next_cursor": null,
            "matching_windows": 9,
            "windows": [{"window": "cgwindow:9", "pid": 10, "title": "Target Tab", "owner_name": "Chrome"}]
        })),
    ]);
    let mut paged_calls = Vec::new();
    let paged_args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:desktop",
        "condition": {"kind": "window", "owner_contains": "Chrome", "title_contains": "Target Tab"},
        "timeout_ms": 1000,
        "poll_interval_ms": 100
    }))
    .unwrap();
    let paged_res = wait_for(
        paged_args,
        None,
        |tool, a, _| {
            paged_calls.push((tool, a));
            ready(paged_replies.pop_front().unwrap())
        },
        |_| ready(true),
    )
    .await;
    assert!(!paged_res.is_error);
    assert_eq!(paged_res.data["match"]["window"]["window"], "cgwindow:9");
    assert_eq!(paged_calls.len(), 2);
    assert_eq!(paged_calls[1].1["cursor"], "c-page/8");

    // 3. Missing enumeration_complete refuses to claim present=false.
    let missing_complete = DeviceResult::value(json!({
        "catalog_id": "c-inc",
        "windows": []
    }));
    let absence_args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:desktop",
        "condition": {"kind": "window", "title_contains": "Ghost", "present": false},
        "timeout_ms": 1000,
        "poll_interval_ms": 100
    }))
    .unwrap();
    let absent_res = wait_for(
        absence_args,
        None,
        |_, _, _| ready(missing_complete.clone()),
        |_| ready(false),
    )
    .await;
    assert!(absent_res.is_error);
    assert_eq!(absent_res.data["code"], "wait_cancelled");

    // 4. macOS rows without boolean `visible` fail closed instead of faking absence.
    let macos_visible_row = DeviceResult::value(json!({
        "catalog_id": "c-mac",
        "enumeration_complete": true,
        "windows": [{"window": "cgwindow:42", "pid": 100, "title": "TextEdit"}]
    }));
    let vis_absence_args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:desktop",
        "condition": {"kind": "window", "title_contains": "TextEdit", "visible": true, "present": false},
        "timeout_ms": 1000,
        "poll_interval_ms": 100
    }))
    .unwrap();
    let vis_res = wait_for(
        vis_absence_args,
        None,
        |_, _, _| ready(macos_visible_row.clone()),
        |_| ready(true),
    )
    .await;
    assert!(vis_res.is_error);
    assert_eq!(vis_res.data["code"], "capability_unavailable");

    // 5. Pure-whitespace owner_contains is rejected before any RPC.
    let ws_args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:desktop",
        "condition": {"kind": "window", "owner_contains": "   "},
        "timeout_ms": 1000,
        "poll_interval_ms": 100
    }))
    .unwrap();
    let ws_res = wait_for(
        ws_args,
        None,
        |_, _, _| ready(DeviceResult::value(json!({}))),
        |_| ready(true),
    )
    .await;
    assert!(ws_res.is_error);
    assert_eq!(ws_res.data["code"], "invalid_arguments");
}

#[tokio::test]
async fn control_wait_refuses_absence_when_native_coverage_is_incomplete() {
    let incomplete = DeviceResult::value(json!({
        "frame": "f-inc",
        "adapter_status": {"observation_consistency": {"ax_coverage_after": {"complete": false}}},
        "scene": {"elements": [{"id": "e1", "name": "Other", "role": "AXButton", "value": ""}]}
    }));
    let args = WaitForArgs {
        target: Some("mac:inst:win".into()),
        device_id: None,
        condition: WaitCondition::Control {
            query: Some("Loading".into()),
            role: None,
            value_contains: None,
            present: false,
        },
        timeout_ms: 1000,
        poll_interval_ms: 100,
    };
    let result = wait_for(
        args,
        None,
        |_, _, _| ready(incomplete.clone()),
        |_| ready(false),
    )
    .await;
    assert!(result.is_error);
    assert_eq!(result.data["code"], "wait_cancelled");
}

#[tokio::test]
async fn window_wait_stops_immediately_on_repeating_cursor_cycle() {
    let mut calls = 0usize;
    let looping_page = DeviceResult::value(json!({
        "catalog_id": "c-loop",
        "enumeration_complete": true,
        "next_cursor": "c-loop/8",
        "matching_windows": 16,
        "windows": [{"window": "cgwindow:1", "pid": 10, "title": "Other"}]
    }));
    let args: WaitForArgs = serde_json::from_value(json!({
        "target": "mac:inst:desktop",
        "condition": {"kind": "window", "title_contains": "Missing", "present": false},
        "timeout_ms": 1000,
        "poll_interval_ms": 100
    }))
    .unwrap();
    let res = wait_for(
        args,
        None,
        |_, _, _| {
            calls += 1;
            ready(looping_page.clone())
        },
        |_| ready(false),
    )
    .await;
    assert!(res.is_error);
    assert_eq!(res.data["code"], "wait_cancelled");
    assert_eq!(res.data["last_observed"]["cursor_cycle_detected"], true);
    assert_eq!(calls, 2);
}

#[tokio::test]
async fn window_wait_fails_closed_on_empty_or_non_string_next_cursor() {
    for bad_cursor in [json!(""), json!("   "), json!(123), json!({"page": 2})] {
        let bad_page = DeviceResult::value(json!({
            "catalog_id": "c-bad",
            "enumeration_complete": true,
            "next_cursor": bad_cursor,
            "matching_windows": 0,
            "windows": []
        }));
        let args: WaitForArgs = serde_json::from_value(json!({
            "target": "mac:inst:desktop",
            "condition": {"kind": "window", "title_contains": "Missing", "present": false},
            "timeout_ms": 1000,
            "poll_interval_ms": 100
        }))
        .unwrap();
        let res = wait_for(
            args,
            None,
            |_, _, _| ready(bad_page.clone()),
            |_| ready(false),
        )
        .await;
        assert!(
            res.is_error,
            "must never match present=false on malformed next_cursor"
        );
        assert_eq!(res.data["last_observed"]["invalid_cursor"], true);
        assert_eq!(res.data["last_observed"]["enumeration_complete"], false);
    }
}
