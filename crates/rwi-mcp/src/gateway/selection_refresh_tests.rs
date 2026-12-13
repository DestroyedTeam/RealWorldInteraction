use super::*;

fn args() -> Value {
    json!({"target":"device:agent:context","selection":{"window":"window:7","pid":77,"native_epoch":"epoch-7","relation":"initial"},"correlation_id":"caller-correlation"})
}
fn facts() -> Value {
    json!({"native_dispatch_entered":false,"input_domain_fenced":false,
        "operation":{"terminal":true,"resources_released":true,"native_call_pending":false,"resource_release_uncertain":false,"cancel_requested":false},
        "operation_ref":{"ref_version":1,"device_id":"device","agent_instance":"agent","context_generation":"context","execution_nonce":"nonce"}})
}
fn expired() -> DeviceResult {
    let mut r = DeviceResult::error("catalog_expired", "Original rejection retained.");
    r.data
        .as_object_mut()
        .unwrap()
        .extend(facts().as_object().unwrap().clone());
    r
}
fn page() -> DeviceResult {
    let mut v = facts();
    v.as_object_mut().unwrap().extend(
        json!({"activated":false,"input_sent":false,
        "enumeration_complete":true,"filter":{"pid":77,"title_contains":null},
        "catalog_id":"catalog","matching_windows":1,"next_cursor":null,
        "windows":[{"window":"window:7","pid":77,"native_epoch":"epoch-7"}]})
        .as_object()
        .unwrap()
        .clone(),
    );
    DeviceResult::value(v)
}
async fn run(
    initial: DeviceResult,
    replies: Vec<DeviceResult>,
) -> (DeviceResult, Option<Value>, Vec<(&'static str, Value)>) {
    run_for("computer.attach_window", args(), initial, replies).await
}
async fn run_for(
    tool: &'static str,
    input: Value,
    initial: DeviceResult,
    replies: Vec<DeviceResult>,
) -> (DeviceResult, Option<Value>, Vec<(&'static str, Value)>) {
    let mut replies = std::collections::VecDeque::from(replies);
    let mut calls = Vec::new();
    let (r, d) = refresh_expired(tool, input, initial, |t, a| {
        calls.push((t, a));
        std::future::ready(replies.pop_front().expect("unexpected extra call"))
    })
    .await;
    (r, d, calls)
}
#[tokio::test]
async fn f77_selection_refresh_normal_success_and_other_errors_unchanged() {
    for initial in [
        DeviceResult::value(json!({"target":"child"})),
        DeviceResult::error("context_unknown", "Refresh explicitly."),
        DeviceResult::error("window_target_capacity", "Do not retry."),
    ] {
        let original = initial.data.clone();
        let flag = initial.is_error;
        let (r, d, c) = run(initial, vec![]).await;
        assert_eq!(r.data, original);
        assert_eq!(r.is_error, flag);
        assert!(d.is_none() && c.is_empty());
    }
}
#[tokio::test]
async fn f77_selection_refresh_requires_every_clean_fact_not_truthiness() {
    for ptr in [
        "/native_dispatch_entered",
        "/input_domain_fenced",
        "/operation/terminal",
        "/operation/resources_released",
        "/operation/native_call_pending",
        "/operation/resource_release_uncertain",
        "/operation/cancel_requested",
    ] {
        for wrong in [Value::Null, json!("false"), json!(1)] {
            let mut e = expired();
            *e.data.pointer_mut(ptr).unwrap() = wrong;
            let (r, d, c) = run(e.clone(), vec![]).await;
            assert_eq!(r.data, e.data);
            assert!(d.is_none() && c.is_empty(), "{ptr}");
        }
    }
    for (ptr, wrong) in [
        ("/native_dispatch_entered", true),
        ("/input_domain_fenced", true),
        ("/operation/terminal", false),
        ("/operation/resources_released", false),
        ("/operation/native_call_pending", true),
        ("/operation/resource_release_uncertain", true),
        ("/operation/cancel_requested", true),
    ] {
        let mut e = expired();
        *e.data.pointer_mut(ptr).unwrap() = json!(wrong);
        let (_, d, c) = run(e, vec![]).await;
        assert!(d.is_none() && c.is_empty());
    }
}
#[tokio::test]
async fn f77_selection_refresh_no_uncertain_receipt_or_existing_target() {
    for field in ["dispatch", "receipt", "target"] {
        let mut e = expired();
        e.data[field] = Value::Null;
        let (_, d, c) = run(e, vec![]).await;
        assert!(d.is_none() && c.is_empty());
    }
    let mut e = expired();
    e.data["operation_ref"] = Value::Null;
    let (_, d, c) = run(e, vec![]).await;
    assert!(d.is_none() && c.is_empty());
}
#[tokio::test]
async fn f77_selection_refresh_exact_selection_args_once_and_retained_original() {
    let old = expired();
    let original = old.data.clone();
    let (r, d, c) = run(
        old,
        vec![page(), DeviceResult::value(json!({"target":"new-child"}))],
    )
    .await;
    assert!(!r.is_error);
    assert_eq!(
        c,
        vec![
            (
                "computer.discover",
                json!({"target":"device:agent:context","pid":77})
            ),
            ("computer.attach_window", args())
        ]
    );
    let d = d.unwrap();
    assert_eq!(d["initial_error"], original);
    assert_eq!(d["summary"]["fresh_attachment_attempted"], true);
    assert_eq!(d["summary"]["requested_input_replayed"], false);
}
#[tokio::test]
async fn f77_selection_refresh_identity_or_context_change_never_substitutes() {
    for (ptr, wrong) in [
        ("/windows/0/native_epoch", json!("new-epoch")),
        ("/windows/0/window", json!("window:8")),
        ("/windows/0/pid", json!(78)),
        ("/operation_ref/device_id", json!("other")),
        ("/operation_ref/agent_instance", json!("other")),
        ("/operation_ref/context_generation", json!("other")),
    ] {
        let mut p = page();
        *p.data.pointer_mut(ptr).unwrap() = wrong;
        let (r, _, c) = run(expired(), vec![p]).await;
        assert!(r.is_error);
        assert_eq!(c.len(), 1, "{ptr}");
    }
}
#[tokio::test]
async fn f77_selection_refresh_partial_or_effectful_catalog_not_eligible() {
    for (ptr, wrong) in [
        ("/enumeration_complete", json!(false)),
        ("/input_sent", json!(true)),
        ("/activated", json!(true)),
        ("/operation/resources_released", json!(false)),
        ("/operation/native_call_pending", json!(true)),
        ("/filter/pid", json!(78)),
        ("/filter/title_contains", json!("title")),
    ] {
        let mut p = page();
        *p.data.pointer_mut(ptr).unwrap() = wrong;
        let (r, _, c) = run(expired(), vec![p]).await;
        assert!(r.is_error);
        assert_eq!(c.len(), 1, "{ptr}");
    }
    let mut p = page();
    p.data["filter"]["owner_contains"] = json!("T3 Code");
    let (r, _, c) = run(expired(), vec![p]).await;
    assert!(r.is_error);
    assert_eq!(c.len(), 1, "unexpected owner_contains filter");
}
#[tokio::test]
async fn f77_selection_refresh_malformed_unknown_and_duplicate_rows_refuse() {
    for case in 0..7 {
        let mut p = page();
        match case {
            0 => p.data["windows"] = Value::Null,
            1 => p.data["windows"][0]["pid"] = json!("77"),
            2 => p.data["windows"][0]["native_epoch"] = json!(""),
            3 => {
                let duplicate = p.data["windows"][0].clone();
                p.data["windows"].as_array_mut().unwrap().push(duplicate);
            }
            4 => p.data["matching_windows"] = json!(2),
            5 => {
                p.data.as_object_mut().unwrap().remove("next_cursor");
            }
            _ => p.data["next_cursor"] = json!(false),
        };
        let (r, _, c) = run(expired(), vec![p]).await;
        assert!(r.is_error);
        assert_eq!(c.len(), 1, "case{case}");
    }
}
#[tokio::test]
async fn f77_selection_refresh_pagination_preserves_catalog_and_cursor_only_query() {
    let mut a = page();
    a.data["matching_windows"] = json!(2);
    a.data["next_cursor"] = json!("opaque/1");
    let mut b = page();
    b.data["matching_windows"] = json!(2);
    b.data["windows"][0]["window"] = json!("window:8");
    let (r, _, c) = run(
        expired(),
        vec![a, b, DeviceResult::value(json!({"target":"child"}))],
    )
    .await;
    assert!(!r.is_error);
    assert_eq!(c.len(), 3);
    assert_eq!(
        c[1],
        (
            "computer.discover",
            json!({"target":"device:agent:context","cursor":"opaque/1"})
        )
    );
    assert_eq!(c[2], ("computer.attach_window", args()));
}
#[tokio::test]
async fn f77_selection_refresh_changed_catalog_and_cursor_loop_stop() {
    for changed_catalog in [false, true] {
        let mut a = page();
        a.data["matching_windows"] = json!(3);
        a.data["next_cursor"] = json!("cursor");
        let mut b = a.clone();
        b.data["windows"][0]["window"] = json!("window:8");
        if changed_catalog {
            b.data["catalog_id"] = json!("other");
        }
        let (r, _, c) = run(expired(), vec![a, b]).await;
        assert!(r.is_error);
        assert_eq!(c.len(), 2);
    }
}
#[tokio::test]
async fn f77_selection_refresh_page_budget_is_bounded_without_absence_claim() {
    let mut pages = Vec::new();
    for i in 0..MAX_PAGES {
        let mut p = page();
        p.data["matching_windows"] = json!(100);
        p.data["windows"][0]["window"] = json!(format!("window:{i}"));
        p.data["next_cursor"] = json!(format!("cursor/{i}"));
        pages.push(p);
    }
    let (r, d, c) = run(expired(), pages).await;
    assert!(r.is_error);
    assert_eq!(c.len(), MAX_PAGES);
    assert_eq!(d.unwrap()["summary"]["reason"], "page_budget_exhausted");
    assert!(r.data.get("absence_proven").is_none());
}
#[tokio::test]
async fn f77_selection_refresh_discovery_failure_returned_with_original_retained() {
    let failed = DeviceResult::error("context_unknown", "No context retarget.");
    let (r, d, c) = run(expired(), vec![failed.clone()]).await;
    assert_eq!(r.data, failed.data);
    assert_eq!(c.len(), 1);
    assert_eq!(d.unwrap()["initial_error"]["code"], "catalog_expired");
}
#[tokio::test]
async fn f77_selection_refresh_final_attach_error_never_retries() {
    let failed = expired();
    let (r, d, c) = run(expired(), vec![page(), failed.clone()]).await;
    assert_eq!(r.data, failed.data);
    assert_eq!(c.len(), 2);
    assert_eq!(d.unwrap()["summary"]["fresh_attachment_attempted"], true);
}
#[tokio::test]
async fn f77_selection_refresh_unstructured_final_reply_is_unknown_not_success() {
    let (r, d, c) = run(expired(), vec![page(), DeviceResult::value(Value::Null)]).await;
    assert!(r.is_error);
    assert_eq!(r.data["code"], "attachment_result_unstructured");
    assert_eq!(r.data["original_attachment_reply"], Value::Null);
    assert_eq!(c.len(), 2);
    assert_eq!(d.unwrap()["summary"]["fresh_attachment_attempted"], true);
}
#[tokio::test]
async fn f77_selection_refresh_non_initial_or_invalid_selection_is_untouched() {
    for (ptr, wrong) in [
        ("/selection/relation", json!("owned_popup")),
        ("/selection/pid", json!(0)),
        ("/selection/native_epoch", json!("")),
    ] {
        let mut a = args();
        *a.pointer_mut(ptr).unwrap() = wrong;
        let (r, d) = refresh_expired("computer.attach_window", a, expired(), |_, _| async {
            panic!("no call")
        })
        .await;
        assert_eq!(r.data["code"], "catalog_expired");
        assert!(d.is_none());
    }
}
#[tokio::test]
async fn bind_window_initial_refreshes_expired_catalog_while_non_initial_stays_untouched() {
    let (r, d, c) = run_for(
        "computer.bind_window",
        args(),
        expired(),
        vec![page(), DeviceResult::value(json!({"bound":true}))],
    )
    .await;
    assert!(!r.is_error);
    assert_eq!(
        c,
        vec![
            (
                "computer.discover",
                json!({"target":"device:agent:context","pid":77})
            ),
            ("computer.bind_window", args())
        ]
    );
    let d = d.unwrap();
    assert_eq!(d["summary"]["tool"], "computer.bind_window");
    assert_eq!(d["summary"]["reason"], "fresh_bind_returned");
    assert_eq!(d["summary"]["fresh_selection_attempted"], true);

    let mut wrong_epoch = page();
    wrong_epoch.data["windows"][0]["native_epoch"] = json!("new-epoch");
    let (r_refused, d_refused, _) =
        run_for("computer.bind_window", args(), expired(), vec![wrong_epoch]).await;
    assert!(r_refused.is_error);
    assert!(
        r_refused.data["message"]
            .as_str()
            .unwrap()
            .starts_with("No fresh bind sent.")
    );
    assert_eq!(
        d_refused.unwrap()["summary"]["fresh_selection_attempted"],
        false
    );

    let (r_unstruct, d_unstruct, _) = run_for(
        "computer.bind_window",
        args(),
        expired(),
        vec![page(), DeviceResult::value(Value::Null)],
    )
    .await;
    assert_eq!(r_unstruct.data["code"], "selection_result_unstructured");
    assert_eq!(r_unstruct.data["original_selection_reply"], Value::Null);
    assert_eq!(
        d_unstruct.unwrap()["summary"]["reason"],
        "bind_reply_unknown"
    );

    let mut popup = args();
    popup["selection"]["relation"] = json!("owned_popup");
    let (r2, d2, c2) = run_for("computer.bind_window", popup, expired(), vec![]).await;
    assert_eq!(r2.data["code"], "catalog_expired");
    assert!(d2.is_none() && c2.is_empty());

    let bad = device::catalog::validate(
        "computer.bind_window",
        &json!({"target":"t","selection":{"window":"w","pid":1,"native_epoch":"e","relation":"initial","owner_name":"Vivaldi"}}),
    )
    .unwrap_err();
    let err = validation_error("computer.bind_window", &bad);
    assert!(
        err.data["message"]
            .as_str()
            .unwrap()
            .contains("omit owner_name/title/bounds")
    );
}
