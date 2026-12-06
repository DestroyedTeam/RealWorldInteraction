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
