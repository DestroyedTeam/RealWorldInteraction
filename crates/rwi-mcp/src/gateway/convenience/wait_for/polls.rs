//! Window, foreground, and AX/UIA control evaluators for `computer.wait_for`.
use super::*;

const MAX_WAIT_DISCOVER_PAGES: usize = 32;

fn contains_ci(haystack: Option<&str>, needle: &str) -> bool {
    haystack.is_some_and(|h| h.to_lowercase().contains(&needle.to_lowercase()))
}

fn visibility_unsupported_error() -> DeviceResult {
    DeviceResult::error(
        "capability_unavailable",
        "Window visibility filtering (`visible`) is not exposed by this endpoint's discovery rows; omit `visible` or inspect platform capabilities.",
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn poll_window<F, Fut>(
    target: &str,
    pid: Option<u32>,
    title_contains: Option<&str>,
    owner_contains: Option<&str>,
    visible: Option<bool>,
    present: bool,
    deadline: Instant,
    call: &mut F,
) -> PollEval
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let mut query = json!({"target": target});
    if let Some(p) = pid {
        query["pid"] = json!(p);
    }
    if let Some(t) = title_contains {
        query["title_contains"] = json!(t);
    }
    if let Some(o) = owner_contains {
        query["owner_contains"] = json!(o);
    }
    let mut cursor: Option<String> = None;
    let mut visited_cursors = std::collections::BTreeSet::new();
    let (mut pages_scanned, mut total_rows_seen, mut all_pages_complete) = (0usize, 0usize, true);

    loop {
        if pages_scanned > 0 && Instant::now() >= deadline {
            return PollEval::Pending(
                json!({"matching_windows": total_rows_seen, "pages_scanned": pages_scanned, "pagination_deadline_reached": true, "enumeration_complete": false}),
            );
        }
        let req = cursor
            .as_deref()
            .map_or_else(|| query.clone(), |c| json!({"target": target, "cursor": c}));
        let reply = call("computer.discover", req, false).await;
        if reply.is_error {
            return PollEval::Fatal(reply);
        }
        let Some(rows) = reply.data["windows"].as_array() else {
            return PollEval::Pending(json!({"matching_windows": total_rows_seen}));
        };
        pages_scanned += 1;
        total_rows_seen = total_rows_seen.saturating_add(rows.len());
        if reply.data["enumeration_complete"].as_bool() != Some(true) {
            all_pages_complete = false;
        }
        if visible.is_some() {
            let missing_vis = rows
                .iter()
                .any(|r| r.get("visible").and_then(Value::as_bool).is_none());
            let macos_empty = rows.is_empty()
                && reply.data["native_api"]
                    .as_str()
                    .is_some_and(|a| a.contains("CGWindowList"));
            if missing_vis || macos_empty {
                return PollEval::Fatal(visibility_unsupported_error());
            }
        }
        let matched = rows.iter().find(|row| {
            pid.is_none_or(|w| row["pid"].as_u64() == Some(u64::from(w)))
                && title_contains.is_none_or(|w| contains_ci(row["title"].as_str(), w))
                && owner_contains.is_none_or(|w| {
                    contains_ci(row["owner_name"].as_str(), w)
                        || contains_ci(row["bundle_id"].as_str(), w)
                })
                && visible.is_none_or(|w| row["visible"].as_bool() == Some(w))
        });
        if let Some(row) = matched {
            return if present {
                PollEval::Matched(
                    json!({"window": row.clone(), "catalog_id": reply.data["catalog_id"], "matching_windows": reply.data["matching_windows"]}),
                )
            } else {
                PollEval::Pending(
                    json!({"matching_windows": total_rows_seen, "enumeration_complete": reply.data["enumeration_complete"]}),
                )
            };
        }
        match reply.data.get("next_cursor") {
            None | Some(Value::Null) => {}
            Some(Value::String(next)) if !next.trim().is_empty() => {
                if !visited_cursors.insert(next.clone()) {
                    return PollEval::Pending(
                        json!({"matching_windows": total_rows_seen, "pages_scanned": pages_scanned, "cursor_cycle_detected": true, "enumeration_complete": false}),
                    );
                }
                if pages_scanned < MAX_WAIT_DISCOVER_PAGES {
                    cursor = Some(next.clone());
                    continue;
                }
                return PollEval::Pending(
                    json!({"matching_windows": total_rows_seen, "pages_scanned": pages_scanned, "pagination_truncated": true, "enumeration_complete": false}),
                );
            }
            Some(_) => {
                return PollEval::Pending(
                    json!({"matching_windows": total_rows_seen, "pages_scanned": pages_scanned, "invalid_cursor": true, "enumeration_complete": false}),
                );
            }
        }
        return match present {
            false if all_pages_complete => PollEval::Matched(
                json!({"present": false, "catalog_id": reply.data["catalog_id"], "matching_windows": 0, "pages_scanned": pages_scanned}),
            ),
            _ => PollEval::Pending(
                json!({"matching_windows": total_rows_seen, "pages_scanned": pages_scanned, "enumeration_complete": all_pages_complete}),
            ),
        };
    }
}

fn current_foreground_from_targets(
    reply: &DeviceResult,
    device_id: Option<&str>,
    target: Option<&str>,
) -> Result<Option<Value>, DeviceResult> {
    if let Some(target_id) = target {
        return Ok(extract_fresh_foreground(reply, device_id, target_id)
            .and_then(|fg| serde_json::to_value(fg).ok()));
    }
    let devices = reply.data["devices"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let selected: Vec<_> = match device_id {
        Some(id) => devices.iter().filter(|d| d["device_id"] == id).collect(),
        None => devices.iter().collect(),
    };
    if selected.len() > 1 && device_id.is_none() {
        return Err(invalid(
            "Multiple devices connected; pass device_id or target for foreground wait.",
        ));
    }
    let Some(device) = selected.first() else {
        return Ok(None);
    };
    if device["is_error"] != false || device["state"]["context_valid"] != true {
        return Ok(None);
    }
    let fg = &device["state"]["live_desktop_facts"]["values"]["current_foreground"];
    if let Ok(parsed) = serde_json::from_value::<rwi_core::ForegroundState>(fg.clone())
        && parsed.validate().is_ok()
    {
        return Ok(Some(fg.clone()));
    }
    Ok(None)
}

pub(super) fn eval_foreground(
    reply: DeviceResult,
    device_id: Option<&str>,
    target: Option<&str>,
    pid: Option<u32>,
    window: Option<&str>,
) -> PollEval {
    if reply.is_error {
        return PollEval::Fatal(reply);
    }
    let fg = match current_foreground_from_targets(&reply, device_id, target) {
        Ok(fg) => fg,
        Err(error) => return PollEval::Fatal(error),
    };
    let Some(fg) = fg else {
        return PollEval::Pending(json!({"current_foreground": null}));
    };
    let pid_ok = pid.is_none_or(|want| fg["pid"].as_u64() == Some(u64::from(want)));
    let window_ok = window.is_none_or(|want| fg["window"].as_str() == Some(want));
    if pid_ok && window_ok {
        PollEval::Matched(json!({"foreground": fg}))
    } else {
        PollEval::Pending(json!({"current_foreground": fg}))
    }
}

pub(super) fn eval_control(
    reply: DeviceResult,
    query: Option<&str>,
    role: Option<&str>,
    value_contains: Option<&str>,
    present: bool,
) -> PollEval {
    if reply.is_error {
        return PollEval::Fatal(reply);
    }
    let rows = reply.data["scene"]["elements"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let matched = rows.iter().find(|el| {
        let query_ok = query.is_none_or(|q| {
            contains_ci(el["name"].as_str(), q)
                || contains_ci(el["description"].as_str(), q)
                || contains_ci(el["role"].as_str(), q)
        });
        let role_ok = role.is_none_or(|r| contains_ci(el["role"].as_str(), r));
        let value_ok = value_contains.is_none_or(|v| contains_ci(el["value"].as_str(), v));
        query_ok && role_ok && value_ok
    });
    match (present, matched) {
        (true, Some(el)) => PollEval::Matched(json!({
            "frame": reply.data["frame"],
            "element": {
                "id": el["id"],
                "name": el["name"],
                "role": el["role"],
                "value": el["value"],
                "enabled": el["enabled"],
                "visible": el["visible"],
                "point": el["point"]
            }
        })),
        (false, None) => {
            let native_complete = super::super::snapshots::snapshot_native_complete(&reply.data);
            if native_complete == json!(true) {
                PollEval::Matched(json!({
                    "present": false,
                    "frame": reply.data["frame"],
                    "observed_controls": rows.len(),
                    "native_complete": true
                }))
            } else {
                PollEval::Pending(json!({
                    "frame": reply.data["frame"],
                    "observed_controls": rows.len(),
                    "native_complete": native_complete
                }))
            }
        }
        _ => PollEval::Pending(json!({
            "frame": reply.data["frame"],
            "observed_controls": rows.len()
        })),
    }
}

/// Monotonic cross-layer aggregation of `window_occluded` (`RWI-TICKET-20261209-005`):
/// any layer reporting `Some(true)` wins over `Some(false)` in another layer so
/// conflicting layers can never mask occlusion as `unblocked`.
fn observed_window_occluded(observed: &Value) -> Option<bool> {
    let mut saw_false = false;
    for layer in [
        &observed["adapter_status"]["observation_consistency"],
        &observed["adapter_status"],
        &observed["adapter_status"]["native_details"],
    ] {
        match layer.get("window_occluded").and_then(Value::as_bool) {
            Some(true) => return Some(true),
            Some(false) => saw_false = true,
            None => {}
        }
    }
    saw_false.then_some(false)
}

pub(in crate::gateway::convenience) fn eval_unblocked(
    reply: DeviceResult,
    allow_ordinary_occlusion: bool,
) -> PollEval {
    if reply.is_error {
        return PollEval::Fatal(reply);
    }
    let blocked = reply.data["scene"]["blocked"].as_bool();
    let window_occluded = observed_window_occluded(&reply.data);
    let mut summary = json!({});
    super::super::snapshots::promote_snapshot_occlusion(&mut summary, &reply.data);
    let system_modal_present = summary["system_modal_present"].as_bool() == Some(true);
    let requires_human_action =
        summary["interruption"]["requires_human_action"].as_bool() == Some(true);
    // Strict default mode fails closed when `window_occluded` is unknown/absent (`None`),
    // e.g. when macOS `analyze_occlusion` returns None or on semantic-only surfaces.
    let occlusion_ok = if allow_ordinary_occlusion {
        true
    } else {
        window_occluded == Some(false)
    };
    let unblocked =
        blocked == Some(false) && !system_modal_present && !requires_human_action && occlusion_ok;
    let mut evidence = json!({
        "frame": reply.data["frame"],
        "blocked": reply.data["scene"]["blocked"],
        "window_occluded": window_occluded,
        "system_modal_present": system_modal_present,
        "requires_human_action": requires_human_action,
        "allow_ordinary_occlusion": allow_ordinary_occlusion
    });
    if let Some(interruption) = summary.get("interruption") {
        evidence["interruption"] = interruption.clone();
    }
    if let Some(occluding) = summary.get("occluding_windows") {
        evidence["occluding_windows"] = occluding.clone();
    }
    if unblocked {
        PollEval::Matched(evidence)
    } else {
        PollEval::Pending(evidence)
    }
}
