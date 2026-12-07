//! Read-only bounded condition polling inspired by browser wait_for semantics.
//! Never sends input, acquires leases, activates windows, or replays actions.
use super::*;
use std::time::Duration;

const MIN_TIMEOUT_MS: u64 = 100;
const MAX_TIMEOUT_MS: u64 = 30_000;
const MIN_POLL_MS: u64 = 50;
const MAX_POLL_MS: u64 = 2_000;
const MAX_FILTER_BYTES: usize = 256;

fn default_timeout_ms() -> u64 {
    5_000
}
fn default_poll_interval_ms() -> u64 {
    250
}
fn default_present() -> bool {
    true
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct WaitForArgs {
    /// Target handle required for window (`computer.discover`) and control (`computer.observe`) waits;
    /// optional for foreground waits to scope a specific device target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) target: Option<String>,
    /// Optional device_id for foreground waits (`computer.targets`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) device_id: Option<String>,
    /// Read-only condition to observe until matched or timeout_ms expires.
    pub(super) condition: WaitCondition,
    /// Total wait budget in milliseconds (100..=30000, default 5000).
    #[serde(default = "default_timeout_ms")]
    pub(super) timeout_ms: u64,
    /// Interval between read-only polls in milliseconds (50..=2000, default 250).
    #[serde(default = "default_poll_interval_ms")]
    pub(super) poll_interval_ms: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum WaitCondition {
    /// Poll computer.discover on a desktop target until a matching window appears (or disappears when present=false).
    Window {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title_contains: Option<String>,
        #[serde(
            default,
            alias = "app_contains",
            skip_serializing_if = "Option::is_none"
        )]
        owner_contains: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visible: Option<bool>,
        #[serde(default = "default_present")]
        present: bool,
    },
    /// Poll computer.targets until current_foreground matches pid and/or window id.
    Foreground {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<String>,
    },
    /// Poll computer.observe(inline_image=false) on a selected window target until a control matches (or disappears when present=false).
    Control {
        /// Case-insensitive substring of control name, description, or role.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
        /// Case-insensitive exact or substring match on control role.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
        /// Case-insensitive substring match on control value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value_contains: Option<String>,
        #[serde(default = "default_present")]
        present: bool,
    },
}

pub(super) fn wait_for_tool() -> Tool {
    let schema = input_schema::<WaitForArgs>();
    Tool::new(
        "computer.wait_for",
        "Read-only bounded wait until a native window, foreground identity, or control condition matches (or timeout_ms expires). Polls existing read-only tools (computer.discover, computer.targets, or computer.observe with inline_image=false) without acquiring leases, activating windows, or sending input. Supports timeout_ms 100..30000 (default 5000) and poll_interval_ms 50..2000 (default 250). Returns matched evidence on success or wait_condition_timeout with the last observed state; never grants input authority or replays actions.",
        Arc::new(schema.as_object().unwrap().clone()),
    )
    .with_title("Wait for window, focus, or control")
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn non_empty_bounded(value: Option<&str>) -> bool {
    value.is_some_and(|s| !s.is_empty() && s.len() <= MAX_FILTER_BYTES)
}

pub(super) fn validate_wait_for(args: &WaitForArgs) -> Result<(), DeviceResult> {
    if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&args.timeout_ms)
        || !(MIN_POLL_MS..=MAX_POLL_MS).contains(&args.poll_interval_ms)
    {
        return Err(invalid(
            "Use timeout_ms 100..=30000 and poll_interval_ms 50..=2000.",
        ));
    }
    if args
        .target
        .as_deref()
        .is_some_and(|t| t.is_empty() || t.len() > MAX_FILTER_BYTES)
    {
        return Err(invalid("target must be a non-empty bounded target handle."));
    }
    if args
        .device_id
        .as_deref()
        .is_some_and(|d| !device::valid_id(d))
    {
        return Err(invalid("device_id must be a valid bounded device ID."));
    }
    match &args.condition {
        WaitCondition::Window {
            pid,
            title_contains,
            owner_contains,
            visible,
            ..
        } => {
            if args.target.is_none() || args.device_id.is_some() {
                return Err(invalid(
                    "window wait requires desktop target and does not accept device_id.",
                ));
            }
            if pid.is_none()
                && title_contains.is_none()
                && owner_contains.is_none()
                && visible.is_none()
            {
                return Err(invalid(
                    "window wait requires at least one of pid, title_contains, owner_contains, or visible.",
                ));
            }
            if title_contains
                .as_deref()
                .is_some_and(|s| s.is_empty() || s.len() > MAX_FILTER_BYTES)
            {
                return Err(invalid("title_contains must be 1..=256 bytes."));
            }
            if owner_contains
                .as_deref()
                .is_some_and(|s| s.trim().is_empty() || s.len() > MAX_FILTER_BYTES)
            {
                return Err(invalid(
                    "owner_contains must be non-blank and 1..=256 bytes.",
                ));
            }
        }
        WaitCondition::Foreground { pid, window } => {
            if pid.is_none() && window.is_none() {
                return Err(invalid(
                    "foreground wait requires at least one of pid or window.",
                ));
            }
            if window
                .as_deref()
                .is_some_and(|s| s.is_empty() || s.len() > MAX_FILTER_BYTES)
            {
                return Err(invalid("window must be 1..=256 bytes."));
            }
        }
        WaitCondition::Control {
            query,
            role,
            value_contains,
            ..
        } => {
            if args.target.is_none() || args.device_id.is_some() {
                return Err(invalid(
                    "control wait requires selected window target and does not accept device_id.",
                ));
            }
            let any = [query.as_deref(), role.as_deref(), value_contains.as_deref()]
                .into_iter()
                .any(|filter| filter.is_some());
            if !any {
                return Err(invalid(
                    "control wait requires at least one of query, role, or value_contains.",
                ));
            }
            for filter in [query.as_deref(), role.as_deref(), value_contains.as_deref()]
                .into_iter()
                .flatten()
            {
                if !non_empty_bounded(Some(filter)) {
                    return Err(invalid("control filters must be 1..=256 bytes."));
                }
            }
        }
    }
    Ok(())
}

const MAX_WAIT_DISCOVER_PAGES: usize = 32;

fn contains_ci(haystack: Option<&str>, needle: &str) -> bool {
    haystack.is_some_and(|h| h.to_lowercase().contains(&needle.to_lowercase()))
}

enum PollEval {
    Matched(Value),
    Pending(Value),
    Fatal(DeviceResult),
}

fn visibility_unsupported_error() -> DeviceResult {
    DeviceResult::error(
        "capability_unavailable",
        "Window visibility filtering (`visible`) is not exposed by this endpoint's discovery rows; omit `visible` or inspect platform capabilities.",
    )
}

#[allow(clippy::too_many_arguments)]
async fn poll_window<F, Fut>(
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

fn eval_foreground(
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

fn eval_control(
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
            let native_complete = super::snapshots::snapshot_native_complete(&reply.data);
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

pub(super) async fn wait_for<F, Fut, S, SFut>(
    args: WaitForArgs,
    resolved_device_id: Option<String>,
    mut call: F,
    mut sleep: S,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
    S: FnMut(Duration) -> SFut,
    SFut: Future<Output = bool>,
{
    if let Err(error) = validate_wait_for(&args) {
        return error;
    }
    let started = Instant::now();
    let deadline = started + Duration::from_millis(args.timeout_ms);
    let interval = Duration::from_millis(args.poll_interval_ms);
    let effective_device_id = args.device_id.as_deref().or(resolved_device_id.as_deref());
    let condition_kind = match &args.condition {
        WaitCondition::Window { .. } => "window",
        WaitCondition::Foreground { .. } => "foreground",
        WaitCondition::Control { .. } => "control",
    };
    let mut polls: u64 = 0;
    loop {
        polls = polls.saturating_add(1);
        let eval = match &args.condition {
            WaitCondition::Window {
                pid,
                title_contains,
                owner_contains,
                visible,
                present,
            } => {
                poll_window(
                    args.target.as_deref().unwrap_or(""),
                    *pid,
                    title_contains.as_deref(),
                    owner_contains.as_deref(),
                    *visible,
                    *present,
                    deadline,
                    &mut call,
                )
                .await
            }
            WaitCondition::Foreground { pid, window } => {
                let query = match effective_device_id {
                    Some(id) => json!({"device_id": id}),
                    None => json!({}),
                };
                let reply = call("computer.targets", query, false).await;
                eval_foreground(
                    reply,
                    effective_device_id,
                    args.target.as_deref(),
                    *pid,
                    window.as_deref(),
                )
            }
            WaitCondition::Control {
                query,
                role,
                value_contains,
                present,
            } => {
                let reply = call(
                    "computer.observe",
                    json!({"target": args.target.as_deref().unwrap_or(""), "inline_image": false}),
                    false,
                )
                .await;
                eval_control(
                    reply,
                    query.as_deref(),
                    role.as_deref(),
                    value_contains.as_deref(),
                    *present,
                )
            }
        };
        let last_observed = match eval {
            PollEval::Matched(matched) => {
                return DeviceResult::value(json!({
                    "matched": true,
                    "condition": condition_kind,
                    "polls": polls,
                    "wait_elapsed_ms": started.elapsed().as_millis() as u64,
                    "match": matched,
                    "input_sent": false,
                    "goal_verified": false
                }));
            }
            PollEval::Fatal(error) => return error,
            PollEval::Pending(observed) => observed,
        };
        let now = Instant::now();
        if now >= deadline {
            return DeviceResult {
                is_error: true,
                data: json!({
                    "code": "wait_condition_timeout",
                    "message": "Read-only wait condition did not match within timeout_ms; no input was sent.",
                    "matched": false,
                    "condition": condition_kind,
                    "polls": polls,
                    "wait_elapsed_ms": started.elapsed().as_millis() as u64,
                    "last_observed": last_observed,
                    "input_sent": false
                }),
                images: vec![],
            };
        }
        let step = interval.min(deadline.saturating_duration_since(now));
        if !sleep(step).await {
            return DeviceResult {
                is_error: true,
                data: json!({
                    "code": "wait_cancelled",
                    "message": "Read-only wait cancelled before condition matched; no input was sent.",
                    "matched": false,
                    "condition": condition_kind,
                    "polls": polls,
                    "wait_elapsed_ms": started.elapsed().as_millis() as u64,
                    "last_observed": last_observed,
                    "input_sent": false
                }),
                images: vec![],
            };
        }
    }
}

#[cfg(test)]
mod tests;
