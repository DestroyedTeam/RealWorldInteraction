//! Shared multi-waypoint drag builder and bounded sequential `computer.batch`.
//! Preserves per-step durable no-replay IDs, strict geometry/identity revalidation,
//! cooperative lease release, and truthful receipts (never a goal proof).
use super::*;
use crate::gateway::presentation::ViewGeometry;
use std::time::Duration;

pub(super) const MAX_BATCH_ACTIONS: usize = 24;
const MAX_BATCH_WAIT_MS: u64 = 2_000;
const MAX_BATCH_TIME_BUDGET_MS: u64 = 25_000;
const BATCH_LEASE_TTL_MS: u64 = 30_000;

fn default_true() -> bool {
    true
}
fn batch_snapshot_edge() -> u32 {
    1280
}
fn batch_single_click() -> u8 {
    1
}
fn batch_drag_duration() -> u64 {
    500
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum BatchAction {
    /// Click or double-click at delivered-view coordinates.
    Click {
        x: f64,
        y: f64,
        #[serde(default = "batch_single_click")]
        click_count: u8,
    },
    /// Drag along 2 points (`from`/`to`) or a 2..=128 point curve (`points`) in delivered-view coordinates.
    Drag {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        points: Option<Vec<[f64; 2]>>,
        #[serde(default = "batch_drag_duration")]
        duration_ms: u64,
    },
    /// Move pointer without button press to delivered-view coordinates.
    Hover { x: f64, y: f64 },
    /// Vertical scroll at delivered-view coordinates (nonzero native units, +/-2000).
    Scroll { x: f64, y: f64, delta_y: i32 },
    /// Bounded cancellation-aware pause between steps (1..=2000 ms).
    Wait { ms: u64 },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct BatchArgs {
    /// Exact bound window target handle.
    pub(super) target: String,
    /// Stable caller request ID (1..=120 safe ASCII chars). Step i uses "{request_id}:s{i}".
    pub(super) request_id: String,
    /// Delivered view_id from computer.snapshot (required whenever any step uses view coordinates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) view_id: Option<String>,
    /// Ordered bounded sequence of 1..=24 actions on this exact window.
    pub(super) actions: Vec<BatchAction>,
    /// Abort remaining steps after the first step failure (default true).
    #[serde(default = "default_true")]
    pub(super) stop_on_error: bool,
    /// Capture one fresh read-only snapshot after releasing the lease (default true).
    #[serde(default = "default_true")]
    pub(super) snapshot_after: bool,
    /// Preview max_edge (64..=2048, default 1280) when snapshot_after=true.
    #[serde(default = "batch_snapshot_edge")]
    pub(super) max_edge: u32,
}

impl BatchAction {
    fn kind_name(&self) -> &'static str {
        match self {
            Self::Click { .. } => "click",
            Self::Drag { .. } => "drag",
            Self::Hover { .. } => "hover",
            Self::Scroll { .. } => "scroll",
            Self::Wait { .. } => "wait",
        }
    }
    fn needs_view(&self) -> bool {
        !matches!(self, Self::Wait { .. })
    }
}

pub(super) fn extract_drag_points(
    from: Option<[f64; 2]>,
    to: Option<[f64; 2]>,
    points: Option<Vec<[f64; 2]>>,
    duration_ms: u64,
) -> Result<Vec<[f64; 2]>, DeviceResult> {
    let pts = match (from, to, points) {
        (Some(start), Some(end), None) => vec![start, end],
        (None, None, Some(pts)) => pts,
        (Some(_), _, Some(_)) | (_, Some(_), Some(_)) => {
            return Err(invalid("Provide either from/to OR points, not both."));
        }
        _ => {
            return Err(invalid(
                "Provide both from and to, or points (2..=128 view coordinates).",
            ));
        }
    };
    if !(2..=rwi_core::trajectory::MAX_WAYPOINTS).contains(&pts.len()) {
        return Err(invalid("Drag requires 2..=128 view coordinate points."));
    }
    if !pts.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
        return Err(invalid("Drag coordinates must be finite view pixels."));
    }
    let min_duration = ((pts.len() - 1) as u64).max(16);
    if !(min_duration..=rwi_core::trajectory::MAX_DURATION_MS).contains(&duration_ms) {
        return Err(invalid(
            "duration_ms must be within 16..=5000 and at least points.len() - 1.",
        ));
    }
    Ok(pts)
}

/// Pace desktop coordinates smoothly by cumulative arc length across `0..=duration_ms`,
/// guaranteeing strictly increasing integer timestamps and exact `[0, 0]` origin.
pub(super) fn build_drag_waypoints(desktop_points: &[[f64; 2]], duration_ms: u64) -> Vec<Value> {
    let n = desktop_points.len();
    debug_assert!(n >= 2 && duration_ms >= (n - 1) as u64);
    let origin = desktop_points[0];
    let mut cum = Vec::with_capacity(n);
    cum.push(0.0_f64);
    for pair in desktop_points.windows(2) {
        let dx = pair[1][0] - pair[0][0];
        let dy = pair[1][1] - pair[0][1];
        cum.push(cum.last().copied().unwrap_or(0.0) + dx.hypot(dy));
    }
    let total = *cum.last().unwrap_or(&0.0);
    let mut times = vec![0_u64; n];
    times[n - 1] = duration_ms;
    for i in 1..(n - 1) {
        let ideal = if total > 1e-6 {
            (cum[i] / total) * duration_ms as f64
        } else {
            (i as f64 / (n - 1) as f64) * duration_ms as f64
        };
        let min_t = times[i - 1] + 1;
        let max_t = duration_ms - (n - 1 - i) as u64;
        times[i] = (ideal.round() as u64).clamp(min_t, max_t);
    }
    desktop_points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let offset = if i == 0 {
                [0.0, 0.0]
            } else {
                [p[0] - origin[0], p[1] - origin[1]]
            };
            json!({"at_ms": times[i], "offset": offset})
        })
        .collect()
}

pub(super) async fn drag<F, Fut>(
    args: DragArgs,
    geometry: Option<ViewGeometry>,
    mut call: F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    if args.target.is_empty() || args.view_id.is_empty() || !device::valid_id(&args.request_id) {
        return invalid("Supply exact target, view_id and stable request_id.");
    }
    let pts = match extract_drag_points(args.from, args.to, args.points, args.duration_ms) {
        Ok(pts) => pts,
        Err(error) => return error,
    };
    let first = call(
        "computer.resolve_view",
        json!({"target":args.target,"view_id":args.view_id,"x":pts[0][0],"y":pts[0][1]}),
        false,
    )
    .await;
    if first.is_error {
        return first;
    }
    let reference = first.data["reference"].clone();
    let Some(p0) = parse_point(&first.data["point"]) else {
        return DeviceResult::error("invalid_mapping_reply", "No input dispatched.");
    };
    let mut desktop_points = Vec::with_capacity(pts.len());
    desktop_points.push(p0);
    let fast_geom = geometry.filter(|geom| {
        pts.len() > 2
            && geom
                .desktop_point(pts[0])
                .is_ok_and(|mapped| (mapped[0] - p0[0]).abs() < 0.05 && (mapped[1] - p0[1]).abs() < 0.05)
    });
    if let Some(geom) = fast_geom {
        for &pt in &pts[1..] {
            match geom.desktop_point(pt) {
                Ok(p) => desktop_points.push(p),
                Err(error) => return error,
            }
        }
    } else {
        for &pt in &pts[1..] {
            let r = call(
                "computer.resolve_view",
                json!({"target":args.target,"view_id":args.view_id,"x":pt[0],"y":pt[1]}),
                false,
            )
            .await;
            if r.is_error {
                return r;
            }
            let Some(p) = parse_point(&r.data["point"]) else {
                return DeviceResult::error("invalid_mapping_reply", "No input dispatched.");
            };
            desktop_points.push(p);
        }
    }
    let waypoints = build_drag_waypoints(&desktop_points, args.duration_ms);
    leased(
        &args.target,
        &args.request_id,
        "computer.act",
        json!({"reference":reference,"intent":{"drag":{"waypoints":waypoints}}}),
        call,
    )
    .await
}

fn parse_point(value: &Value) -> Option<[f64; 2]> {
    serde_json::from_value::<[f64; 2]>(value.clone())
        .ok()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
}

fn hard_abort_code(code: &str) -> bool {
    matches!(
        code,
        "user_active"
            | "operation_cancelled"
            | "input_domain_fenced"
            | "batch_window_geometry_changed"
            | "lease_expired"
            | "session_mismatch"
            | "session_or_process_changed"
            | "target_blocked"
    )
}

fn error_code(result: &DeviceResult) -> String {
    result.data["code"]
        .as_str()
        .or_else(|| result.data["dispatch_error"]["code"].as_str())
        .unwrap_or("batch_step_failed")
        .to_owned()
}

pub(super) fn validate_batch(args: &BatchArgs) -> Result<bool, DeviceResult> {
    if args.target.is_empty()
        || !device::valid_id(&args.request_id)
        || args.request_id.len() > 120
    {
        return Err(invalid(
            "Supply exact target and stable request_id (1..=120 safe ASCII characters).",
        ));
    }
    if !(1..=MAX_BATCH_ACTIONS).contains(&args.actions.len()) {
        return Err(invalid("actions must contain 1..=24 steps."));
    }
    if !(64..=2048).contains(&args.max_edge) {
        return Err(invalid("max_edge must be 64..=2048."));
    }
    let mut needs_view = false;
    let mut total_time_ms: u64 = 0;
    for action in &args.actions {
        match action {
            BatchAction::Click { x, y, click_count } => {
                needs_view = true;
                if !x.is_finite() || !y.is_finite() || !matches!(click_count, 1 | 2) {
                    return Err(invalid(
                        "Batch click requires finite view x/y and click_count 1 or 2.",
                    ));
                }
            }
            BatchAction::Drag {
                from,
                to,
                points,
                duration_ms,
            } => {
                needs_view = true;
                extract_drag_points(*from, *to, points.clone(), *duration_ms)?;
                total_time_ms = total_time_ms.saturating_add(*duration_ms);
            }
            BatchAction::Hover { x, y } => {
                needs_view = true;
                if !x.is_finite() || !y.is_finite() {
                    return Err(invalid("Batch hover requires finite view x/y."));
                }
            }
            BatchAction::Scroll { x, y, delta_y } => {
                needs_view = true;
                if !x.is_finite()
                    || !y.is_finite()
                    || *delta_y == 0
                    || delta_y.unsigned_abs() > 2000
                {
                    return Err(invalid(
                        "Batch scroll requires finite view x/y and nonzero delta_y within +/-2000.",
                    ));
                }
            }
            BatchAction::Wait { ms } => {
                if !(1..=MAX_BATCH_WAIT_MS).contains(ms) {
                    return Err(invalid("Batch wait ms must be 1..=2000."));
                }
                total_time_ms = total_time_ms.saturating_add(*ms);
            }
        }
    }
    if total_time_ms > MAX_BATCH_TIME_BUDGET_MS {
        return Err(invalid(
            "Total batch drag + wait duration must not exceed 25000 ms.",
        ));
    }
    if needs_view && args.view_id.as_deref().is_none_or(str::is_empty) {
        return Err(invalid(
            "view_id is required when any batch action uses view coordinates.",
        ));
    }
    Ok(needs_view)
}

struct Baseline {
    pid: u64,
    window: String,
    geometry: ViewGeometry,
}

pub(super) async fn execute<F, Fut, S, SFut, R>(
    args: BatchArgs,
    geometry: Option<ViewGeometry>,
    mut call: F,
    mut sleep: S,
    mut on_snapshot_view: R,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
    S: FnMut(Duration) -> SFut,
    SFut: Future<Output = bool>,
    R: FnMut(&str, &str, &Value),
{
    let needs_view = match validate_batch(&args) {
        Ok(v) => v,
        Err(error) => return error,
    };
    let coord_steps = args.actions.iter().filter(|a| a.needs_view()).count();
    if coord_steps > 1 && geometry.is_none() {
        return DeviceResult::error(
            "batch_view_mapping_unavailable",
            "Multi-step view batch requires a cached view_id from computer.snapshot or computer.image in this session; take a fresh computer.snapshot first.",
        );
    }
    let lease = if needs_view {
        let claim = call(
            "computer.claim",
            json!({"target":args.target,"ttl_ms":BATCH_LEASE_TTL_MS}),
            false,
        )
        .await;
        if claim.is_error {
            return claim;
        }
        let Some(token) = claim.data["lease"].as_str().map(str::to_owned) else {
            return DeviceResult::error(
                "invalid_lease_reply",
                "Claim returned no lease; no input was sent.",
            );
        };
        Some(token)
    } else {
        None
    };

    let mut steps = Vec::with_capacity(args.actions.len());
    let mut completed_steps = 0usize;
    let mut failed_step: Option<usize> = None;
    let mut first_error_code: Option<String> = None;
    let mut first_error_message: Option<String> = None;
    let mut cancelled = false;
    let mut mutated = false;
    let mut baseline: Option<Baseline> = None;

    for (index, action) in args.actions.iter().enumerate() {
        let step_request_id = format!("{}:s{index}", args.request_id);
        let kind = action.kind_name();
        if let BatchAction::Wait { ms } = action {
            if !sleep(Duration::from_millis(*ms)).await {
                cancelled = true;
                failed_step = Some(index);
                first_error_code.get_or_insert_with(|| "operation_cancelled".into());
                first_error_message.get_or_insert_with(|| "Batch wait cancelled.".into());
                steps.push(json!({"step":index,"kind":kind,"ok":false,"code":"operation_cancelled"}));
                break;
            }
            completed_steps += 1;
            steps.push(json!({"step":index,"kind":kind,"ms":ms,"ok":true}));
            continue;
        }

        let view_id = args.view_id.as_deref().expect("validated view_id");
        let anchor_view = match action {
            BatchAction::Click { x, y, .. }
            | BatchAction::Hover { x, y }
            | BatchAction::Scroll { x, y, .. } => [*x, *y],
            BatchAction::Drag {
                from,
                to,
                points,
                duration_ms,
            } => extract_drag_points(*from, *to, points.clone(), *duration_ms).expect("validated")[0],
            BatchAction::Wait { .. } => unreachable!(),
        };

        let resolved_anchor = if !mutated {
            let r = call(
                "computer.resolve_view",
                json!({"target":args.target,"view_id":view_id,"x":anchor_view[0],"y":anchor_view[1]}),
                false,
            )
            .await;
            if !r.is_error
                && baseline.is_none()
                && let Some(geom) = geometry.clone()
                && let (Some(pid), Some(window)) = (
                    r.data["scope"]["pid"].as_u64(),
                    r.data["scope"]["window"].as_str(),
                )
            {
                baseline = Some(Baseline {
                    pid,
                    window: window.to_owned(),
                    geometry: geom,
                });
            }
            r
        } else {
            let Some(base) = &baseline else {
                let err = DeviceResult::error(
                    "batch_view_mapping_unavailable",
                    "Missing baseline window identity for subsequent batch step.",
                );
                failed_step = Some(index);
                first_error_code.get_or_insert_with(|| error_code(&err));
                first_error_message.get_or_insert_with(|| {
                    err.data["message"].as_str().unwrap_or("Missing baseline.").into()
                });
                steps.push(json!({"step":index,"kind":kind,"request_id":step_request_id,"ok":false,"code":error_code(&err)}));
                break;
            };
            let observed = call(
                "computer.observe",
                json!({"target":args.target,"inline_image":false}),
                false,
            )
            .await;
            if observed.is_error {
                observed
            } else {
                let scene = &observed.data["scene"];
                let same_scope = scene["binding"]["scope"]["pid"].as_u64() == Some(base.pid)
                    && scene["binding"]["scope"]["window"].as_str() == Some(base.window.as_str());
                let same_geom = base.geometry.matches_scene(scene);
                if !same_scope || !same_geom {
                    DeviceResult::error(
                        "batch_window_geometry_changed",
                        "Window identity, size, or position changed mid-batch; aborted before dispatching further input.",
                    )
                } else if scene["blocked"] != false {
                    DeviceResult::error(
                        "target_blocked",
                        "Target became blocked or modal mid-batch; aborted before dispatching further input.",
                    )
                } else if scene["mutation_ready"] != true {
                    DeviceResult::error(
                        "capability_unavailable",
                        "Target is no longer mutation_ready mid-batch; aborted.",
                    )
                } else {
                    match base.geometry.original_point(anchor_view) {
                        Ok([ox, oy]) => {
                            let frame = observed.data["frame"].as_str().unwrap_or("");
                            call(
                                "computer.resolve",
                                json!({"target":args.target,"frame":frame,"locator":{"kind":"pixel","x":ox,"y":oy}}),
                                false,
                            )
                            .await
                        }
                        Err(error) => error,
                    }
                }
            }
        };

        if resolved_anchor.is_error {
            let code = error_code(&resolved_anchor);
            let msg = resolved_anchor.data["message"]
                .as_str()
                .unwrap_or("Step grounding failed.")
                .to_owned();
            failed_step.get_or_insert(index);
            first_error_code.get_or_insert_with(|| code.clone());
            first_error_message.get_or_insert_with(|| msg.clone());
            steps.push(json!({"step":index,"kind":kind,"request_id":step_request_id,"ok":false,"code":code,"message":msg}));
            if args.stop_on_error || hard_abort_code(&code) {
                break;
            }
            continue;
        }

        let reference = resolved_anchor.data["reference"].clone();
        let Some(p0) = parse_point(&resolved_anchor.data["point"]) else {
            let code = "invalid_mapping_reply".to_owned();
            failed_step.get_or_insert(index);
            first_error_code.get_or_insert_with(|| code.clone());
            first_error_message.get_or_insert_with(|| "No input dispatched.".into());
            steps.push(json!({"step":index,"kind":kind,"request_id":step_request_id,"ok":false,"code":code}));
            break;
        };

        let mut extra_waypoints: Option<usize> = None;
        let act_payload = match action {
            BatchAction::Click { click_count, .. } => {
                let intent = if *click_count == 2 {
                    "double_click"
                } else {
                    "click"
                };
                Ok(json!({"reference":reference,"intent":intent}))
            }
            BatchAction::Hover { .. } => Ok(json!({"reference":reference,"intent":"move_pointer"})),
            BatchAction::Scroll { delta_y, .. } => {
                Ok(json!({"reference":reference,"intent":"scroll","value":delta_y.to_string()}))
            }
            BatchAction::Drag {
                from,
                to,
                points,
                duration_ms,
            } => {
                let pts = extract_drag_points(*from, *to, points.clone(), *duration_ms)
                    .expect("validated");
                let mut desktop_points = Vec::with_capacity(pts.len());
                desktop_points.push(p0);
                let geom_opt = baseline
                    .as_ref()
                    .map(|b| &b.geometry)
                    .or(geometry.as_ref())
                    .filter(|g| {
                        g.desktop_point(pts[0]).is_ok_and(|mapped| {
                            (mapped[0] - p0[0]).abs() < 0.05 && (mapped[1] - p0[1]).abs() < 0.05
                        })
                    });
                let mut map_err = None;
                if let Some(geom) = geom_opt {
                    for &pt in &pts[1..] {
                        match geom.desktop_point(pt) {
                            Ok(p) => desktop_points.push(p),
                            Err(e) => {
                                map_err = Some(e);
                                break;
                            }
                        }
                    }
                } else {
                    for &pt in &pts[1..] {
                        let r = call(
                            "computer.resolve_view",
                            json!({"target":args.target,"view_id":view_id,"x":pt[0],"y":pt[1]}),
                            false,
                        )
                        .await;
                        if r.is_error {
                            map_err = Some(r);
                            break;
                        }
                        match parse_point(&r.data["point"]) {
                            Some(p) => desktop_points.push(p),
                            None => {
                                map_err = Some(DeviceResult::error(
                                    "invalid_mapping_reply",
                                    "No input dispatched.",
                                ));
                                break;
                            }
                        }
                    }
                }
                match map_err {
                    Some(err) => Err(err),
                    None => {
                        extra_waypoints = Some(desktop_points.len());
                        let waypoints = build_drag_waypoints(&desktop_points, *duration_ms);
                        Ok(json!({"reference":reference,"intent":{"drag":{"waypoints":waypoints}}}))
                    }
                }
            }
            BatchAction::Wait { .. } => unreachable!(),
        };

        let mut act_args = match act_payload {
            Ok(v) => v,
            Err(err) => {
                let code = error_code(&err);
                let msg = err.data["message"]
                    .as_str()
                    .unwrap_or("Failed to prepare action.")
                    .to_owned();
                failed_step.get_or_insert(index);
                first_error_code.get_or_insert_with(|| code.clone());
                first_error_message.get_or_insert_with(|| msg.clone());
                steps.push(json!({"step":index,"kind":kind,"request_id":step_request_id,"ok":false,"code":code,"message":msg}));
                if args.stop_on_error || hard_abort_code(&code) {
                    break;
                }
                continue;
            }
        };

        act_args["target"] = json!(args.target);
        act_args["request_id"] = json!(step_request_id);
        act_args["lease"] = json!(lease.as_deref().expect("validated lease"));
        let act = call("computer.act", act_args, false).await;
        mutated = true;

        let step_ok = !act.is_error
            && act.data["dispatch"] == "returned"
            && act.data["dispatch_error"].is_null();
        if step_ok {
            completed_steps += 1;
            let mut row = json!({
                "step": index,
                "kind": kind,
                "request_id": step_request_id,
                "dispatch": act.data["dispatch"],
                "ok": true,
            });
            if let Some(count) = extra_waypoints {
                row["waypoints"] = json!(count);
            }
            steps.push(row);
        } else {
            let code = error_code(&act);
            let msg = act.data["message"]
                .as_str()
                .or_else(|| act.data["dispatch_error"]["next_step"].as_str())
                .unwrap_or("Native action failed.")
                .to_owned();
            failed_step.get_or_insert(index);
            first_error_code.get_or_insert_with(|| code.clone());
            first_error_message.get_or_insert_with(|| msg.clone());
            steps.push(json!({
                "step": index,
                "kind": kind,
                "request_id": step_request_id,
                "dispatch": act.data["dispatch"],
                "ok": false,
                "code": code,
                "message": msg,
            }));
            if args.stop_on_error || hard_abort_code(&code) {
                break;
            }
        }
    }

    if let Some(token) = lease {
        let release = call("computer.release", json!({"lease": token}), true).await;
        if release.is_error {
            return DeviceResult {
                is_error: true,
                data: json!({
                    "code": "input_cleanup_unconfirmed",
                    "target": args.target,
                    "request_id": args.request_id,
                    "completed_steps": completed_steps,
                    "total_steps": args.actions.len(),
                    "failed_step": failed_step,
                    "steps": steps,
                    "cleanup": release.data,
                    "goal_verified": false,
                    "replay": "forbidden",
                    "replay_allowed": false,
                }),
                images: vec![],
            };
        }
    }

    let mut final_images = Vec::new();
    let mut snapshot_value = Value::Null;
    if args.snapshot_after && !cancelled {
        let obs = call(
            "computer.observe",
            json!({"target":args.target,"inline_image":false}),
            false,
        )
        .await;
        if !obs.is_error {
            let d = &obs.data;
            let img = if d["artifact_id"].is_null() && d["scene"]["image_size"] == json!([0, 0]) {
                DeviceResult::value(
                    json!({"view_id":null,"mapping":null,"input_reference_available":false}),
                )
            } else {
                call(
                    "computer.image",
                    json!({"target":args.target,"frame":d["frame"],"artifact_id":d["artifact_id"],"max_edge":args.max_edge}),
                    false,
                )
                .await
            };
            if !img.is_error {
                let (view_id, input_ref) = snapshot_input_view(&d["scene"], &img.data);
                if let Some(vid) = view_id.as_str() {
                    on_snapshot_view(&args.target, vid, &img.data["mapping"]);
                }
                let mut snap = json!({
                    "frame": d["frame"],
                    "view_id": view_id,
                    "window": snapshot_window(d),
                    "mapping": img.data["mapping"],
                    "input_reference_available": input_ref,
                    "blocked": d["scene"]["blocked"],
                    "mutation_ready": snapshot_mutation_ready(d),
                });
                promote_snapshot_occlusion(&mut snap, d);
                snapshot_value = snap;
                final_images = img.images;
            } else {
                snapshot_value = json!({"error": img.data});
            }
        } else {
            snapshot_value = json!({"error": obs.data});
        }
    }

    let is_error = failed_step.is_some();
    let mut data = json!({
        "target": args.target,
        "request_id": args.request_id,
        "completed_steps": completed_steps,
        "total_steps": args.actions.len(),
        "stopped_early": steps.len() < args.actions.len(),
        "failed_step": failed_step,
        "steps": steps,
        "goal_verified": false,
        "replay": "forbidden",
    });
    if !snapshot_value.is_null() {
        data["snapshot"] = snapshot_value;
    }
    if let Some(code) = first_error_code {
        data["code"] = json!(code);
    }
    if let Some(msg) = first_error_message {
        data["message"] = json!(msg);
    }
    DeviceResult {
        is_error,
        data,
        images: final_images,
    }
}

#[cfg(test)]
mod tests;
