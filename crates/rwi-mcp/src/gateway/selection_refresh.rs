//! One bounded, identity-preserving preparation after a clean catalog rejection.
//! Applies ONLY to read-only `computer.attach_window` / `computer.bind_window`
//! (`relation == Initial`); never applies to input, context refresh or uncertain calls.
use super::*;
use std::future::Future;

const MAX_PAGES: usize = 8;
const MAX_ROWS: usize = 2048;

pub(super) fn validation_error(tool: &str, err: &serde_json::Error) -> DeviceResult {
    let raw = err.to_string();
    if matches!(tool, "computer.bind_window" | "computer.attach_window")
        && raw.contains("unknown field")
    {
        return DeviceResult::error(
            "invalid_arguments",
            &format!(
                "{raw}. selection accepts ONLY {{window, pid, native_epoch, relation}} (omit owner_name/title/bounds from discover rows); prefer computer.attach_window for independent windows."
            ),
        );
    }
    DeviceResult::error("invalid_arguments", &raw)
}

impl Gateway {
    pub(super) async fn invoke_or_refresh_selection(
        &self,
        tool: &str,
        args: Value,
        context: Option<RequestContext<RoleServer>>,
    ) -> DeviceResult {
        let tool: &'static str = match tool {
            "computer.attach_window" => "computer.attach_window",
            "computer.bind_window" => "computer.bind_window",
            _ => return self.invoke_device(tool, args, context).await,
        };
        let initial = self
            .invoke_device(tool, args.clone(), context.clone())
            .await;
        let (mut result, details) = refresh_expired(tool, args, initial, |t, a| {
            self.invoke_device(t, a, context.clone())
        })
        .await;
        if let Some(details) = details {
            let mut summary = details["summary"].clone();
            match self.presentation.lock() {
                Ok(mut cache) => {
                    let reference = cache.retain(
                        tool,
                        json!({"result": result.data, "selection_preparation": details}),
                    );
                    summary["details_ref"] = json!(reference);
                }
                Err(_) => summary["details"] = details,
            }
            result.data["selection_preparation"] = summary;
        }
        result
    }
}

fn clean(result: &DeviceResult) -> bool {
    let d = &result.data;
    d["native_dispatch_entered"] == false
        && d["input_domain_fenced"] == false
        && d["operation"]["terminal"] == true
        && d["operation"]["resources_released"] == true
        && d["operation"]["native_call_pending"] == false
        && d["operation"]["resource_release_uncertain"] == false
        && d["operation"]["cancel_requested"] == false
}

fn reference(result: &DeviceResult) -> Option<device::OperationRef> {
    serde_json::from_value::<device::OperationRef>(result.data["operation_ref"].clone())
        .ok()
        .filter(device::OperationRef::valid_shape)
}

fn same_context(a: &device::OperationRef, b: &device::OperationRef) -> bool {
    a.device_id == b.device_id
        && a.agent_instance == b.agent_instance
        && a.context_generation == b.context_generation
}

fn bounded_string(value: &Value, max: usize) -> Option<&str> {
    value.as_str().filter(|s| !s.is_empty() && s.len() <= max)
}

fn finished(
    tool: &'static str,
    result: DeviceResult,
    initial: &DeviceResult,
    pages: Vec<Value>,
    reason: &str,
    attempted: bool,
) -> (DeviceResult, Option<Value>) {
    let summary = json!({
        "tool": tool, "reason": reason, "catalog_pages": pages.len(),
        "fresh_selection_attempted": attempted,
        "fresh_attachment_attempted": attempted,
        "selection_substituted": false, "requested_input_replayed": false
    });
    let details = json!({"summary":summary, "initial_error":initial.data,
        "initial_is_error":initial.is_error, "discovery_pages":pages});
    (result, Some(details))
}

fn refused(
    tool: &'static str,
    initial: &DeviceResult,
    pages: Vec<Value>,
    reason: &str,
) -> (DeviceResult, Option<Value>) {
    let message = if tool == "computer.bind_window" {
        "No fresh bind sent. Inspect selection_preparation and discover explicitly; do not substitute a new window or epoch."
    } else {
        "No fresh attachment sent. Inspect selection_preparation and discover explicitly; do not substitute a new window or epoch."
    };
    finished(
        tool,
        DeviceResult::error("selection_refresh_unverified", message),
        initial,
        pages,
        reason,
        false,
    )
}

async fn refresh_expired<F, Fut>(
    tool: &'static str,
    args: Value,
    initial: DeviceResult,
    mut call: F,
) -> (DeviceResult, Option<Value>)
where
    F: FnMut(&'static str, Value) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    if !matches!(tool, "computer.attach_window" | "computer.bind_window") {
        return (initial, None);
    }
    let parsed = serde_json::from_value::<device::api::BindArgs>(args.clone()).ok();
    let expected = reference(&initial);
    if !initial.is_error
        || initial.data["code"] != "catalog_expired"
        || !clean(&initial)
        || initial.data.get("dispatch").is_some()
        || initial.data.get("receipt").is_some()
        || initial.data.get("target").is_some()
        || !initial.images.is_empty()
        || parsed.is_none()
        || expected.is_none()
    {
        return (initial, None);
    }
    let parsed = parsed.unwrap();
    let selection = &parsed.selection;
    if !matches!(selection.relation, rwi_core::WindowRelation::Initial)
        || selection.pid == 0
        || selection.window.is_empty()
        || selection.native_epoch.is_empty()
    {
        return (initial, None);
    }
    let expected = expected.unwrap();
    let mut query = json!({"target":parsed.target,"pid":selection.pid});
    let mut pages = Vec::new();
    let mut catalog = None;
    let mut total = None;
    let mut cursors = BTreeSet::new();
    let mut windows = BTreeSet::new();
    let mut found = false;
    for _ in 0..MAX_PAGES {
        let page = call("computer.discover", query).await;
        pages.push(page.data.clone());
        if page.is_error {
            return finished(tool, page, &initial, pages, "discovery_error", false);
        }
        if !clean(&page)
            || !page.images.is_empty()
            || page.data["activated"] != false
            || page.data["input_sent"] != false
            || page.data["enumeration_complete"] != true
            || reference(&page).is_none_or(|r| !same_context(&expected, &r))
            || page.data["filter"]["pid"].as_u64() != Some(u64::from(selection.pid))
            || page.data["filter"].get("title_contains") != Some(&Value::Null)
            || !page.data["filter"]
                .get("owner_contains")
                .is_none_or(Value::is_null)
        {
            return refused(
                tool,
                &initial,
                pages,
                "discovery_not_clean_complete_same_context",
            );
        }
        let id = bounded_string(&page.data["catalog_id"], 128).map(str::to_owned);
        let count = page.data["matching_windows"]
            .as_u64()
            .filter(|n| *n <= MAX_ROWS as u64);
        if id.is_none() || count.is_none() {
            return refused(tool, &initial, pages, "catalog_header_invalid");
        }
        if catalog.as_ref().is_some_and(|old| Some(old) != id.as_ref())
            || total.is_some_and(|old| Some(old) != count)
        {
            return refused(tool, &initial, pages, "catalog_changed_between_pages");
        }
        catalog = id;
        total = count;
        let Some(rows) = page.data["windows"].as_array() else {
            return refused(tool, &initial, pages, "rows_invalid");
        };
        for row in rows {
            let Some(window) = bounded_string(&row["window"], 512) else {
                return refused(tool, &initial, pages, "window_identity_invalid");
            };
            let Some(epoch) = bounded_string(&row["native_epoch"], 512) else {
                return refused(tool, &initial, pages, "epoch_invalid");
            };
            if row["pid"].as_u64() != Some(u64::from(selection.pid))
                || !windows.insert(window.to_owned())
                || windows.len() > MAX_ROWS
            {
                return refused(tool, &initial, pages, "foreign_or_duplicate_window");
            }
            if window == selection.window {
                if epoch != selection.native_epoch {
                    return refused(tool, &initial, pages, "selection_epoch_changed");
                }
                found = true;
            }
        }
        match page.data.get("next_cursor") {
            Some(Value::Null) => {
                if total != Some(windows.len() as u64) || !found {
                    return refused(
                        tool,
                        &initial,
                        pages,
                        "selection_not_verified_in_bounded_catalog",
                    );
                }
                // The original args, including relation and correlation, are exact.
                // The native backend still revalidates authority and window identity.
                let selected = call(tool, args).await;
                if !selected.data.is_object() {
                    let (code, field, reason) = if tool == "computer.bind_window" {
                        (
                            "selection_result_unstructured",
                            "original_selection_reply",
                            "bind_reply_unknown",
                        )
                    } else {
                        (
                            "attachment_result_unstructured",
                            "original_attachment_reply",
                            "attachment_reply_unknown",
                        )
                    };
                    let mut invalid = DeviceResult::error(
                        code,
                        "Fresh selection result is unknown. Inspect retained details; do not retry.",
                    );
                    invalid.data[field] = selected.data;
                    return finished(tool, invalid, &initial, pages, reason, true);
                }
                let ok_reason = if tool == "computer.bind_window" {
                    "fresh_bind_returned"
                } else {
                    "fresh_attach_returned"
                };
                return finished(tool, selected, &initial, pages, ok_reason, true);
            }
            Some(cursor) => {
                let Some(cursor) = bounded_string(cursor, 96) else {
                    return refused(tool, &initial, pages, "cursor_invalid");
                };
                if rows.is_empty()
                    || total.is_some_and(|n| windows.len() as u64 >= n)
                    || !cursors.insert(cursor.to_owned())
                {
                    return refused(tool, &initial, pages, "cursor_loop_or_count_mismatch");
                }
                query = json!({"target":parsed.target,"cursor":cursor});
            }
            None => return refused(tool, &initial, pages, "cursor_unknown"),
        }
    }
    refused(tool, &initial, pages, "page_budget_exhausted")
}

#[cfg(test)]
#[path = "selection_refresh_tests.rs"]
mod tests;
