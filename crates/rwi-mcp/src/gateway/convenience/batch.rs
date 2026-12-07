//! Bounded sequential `computer.batch` execution.
//! Preserves per-step durable no-replay IDs, strict geometry/identity revalidation,
//! cooperative lease release, and truthful receipts (never a goal proof).
use super::*;
use crate::gateway::presentation::ViewGeometry;
use std::time::Duration;

mod schema;
mod text_steps;
use schema::validate_batch;
pub(super) use schema::{BatchAction, BatchArgs};
use text_steps::{error_code, hard_abort_code, is_text_step, pre_dispatch_surface_retryable};

const BATCH_LEASE_TTL_MS: u64 = 30_000;
const PRE_DISPATCH_SETTLE_RETRY_MS: u64 = 180;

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
    if let Err(error) = validate_batch(&args) {
        return error;
    }
    let coord_steps = args.actions.iter().filter(|a| a.needs_view()).count();
    if coord_steps > 1 && geometry.is_none() {
        return DeviceResult::error(
            "batch_view_mapping_unavailable",
            "Multi-step view batch requires a cached view_id from computer.snapshot or computer.image in this session; take a fresh computer.snapshot first.",
        );
    }
    let needs_lease = args.actions.iter().any(|action| action.needs_lease());
    let (lease, lease_coordination) = if needs_lease {
        let claim = call(
            "computer.claim",
            json!({"target":args.target,"ttl_ms":BATCH_LEASE_TTL_MS,"wait_ms":8000}),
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
        let coord = if claim.data["contended"] == true {
            Some(json!({
                "contended": true,
                "waited_ms": claim.data["waited_ms"],
                "previous_holder": claim.data["previous_holder"],
            }))
        } else {
            None
        };
        (Some(token), coord)
    } else {
        (None, None)
    };

    let mut steps = Vec::with_capacity(args.actions.len());
    let mut completed_steps = 0usize;
    let mut failed_step: Option<usize> = None;
    let mut first_error_code: Option<String> = None;
    let mut first_error_message: Option<String> = None;
    let mut cancelled = false;
    let mut mutated = false;
    let mut baseline: Option<Baseline> = None;
    let mut latest_frame: Option<String> = None;

    for (index, action) in args.actions.iter().enumerate() {
        let step_request_id = format!("{}:s{index}", args.request_id);
        let kind = action.kind_name();
        if let BatchAction::Wait { ms } = action {
            if !sleep(Duration::from_millis(*ms)).await {
                cancelled = true;
                failed_step = Some(index);
                first_error_code.get_or_insert_with(|| "operation_cancelled".into());
                first_error_message.get_or_insert_with(|| "Batch wait cancelled.".into());
                steps.push(
                    json!({"step":index,"kind":kind,"ok":false,"code":"operation_cancelled"}),
                );
                break;
            }
            completed_steps += 1;
            steps.push(json!({"step":index,"kind":kind,"ms":ms,"ok":true}));
            continue;
        }

        if is_text_step(action) {
            let outcome = text_steps::execute(
                &args,
                action,
                &step_request_id,
                lease.as_deref().expect("validated lease"),
                mutated && latest_frame.is_none(),
                &mut latest_frame,
                &mut call,
            )
            .await;
            mutated = true;
            latest_frame = None;
            if text_steps::record(
                outcome,
                index,
                kind,
                &step_request_id,
                args.stop_on_error,
                &mut completed_steps,
                &mut failed_step,
                &mut first_error_code,
                &mut first_error_message,
                &mut steps,
            ) {
                break;
            }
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
            } => {
                extract_drag_points(*from, *to, points.clone(), *duration_ms).expect("validated")[0]
            }
            BatchAction::TypeText { .. }
            | BatchAction::PressKey { .. }
            | BatchAction::SetText { .. } => unreachable!(),
            BatchAction::Wait { .. } => unreachable!(),
        };

        if mutated
            && args.step_settle_ms > 0
            && !sleep(Duration::from_millis(args.step_settle_ms)).await
        {
            cancelled = true;
            failed_step = Some(index);
            first_error_code.get_or_insert_with(|| "operation_cancelled".into());
            first_error_message.get_or_insert_with(|| "Batch inter-step settle cancelled.".into());
            steps.push(
                json!({"step":index,"kind":kind,"request_id":step_request_id,"ok":false,"code":"operation_cancelled"}),
            );
            break;
        }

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
                    err.data["message"]
                        .as_str()
                        .unwrap_or("Missing baseline.")
                        .into()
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
            BatchAction::TypeText { .. }
            | BatchAction::PressKey { .. }
            | BatchAction::SetText { .. } => unreachable!(),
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
        let mut act = call("computer.act", act_args.clone(), false).await;
        let mut settled_retry = false;
        let initial_code = error_code(&act);
        if mutated
            && (act.is_error || act.data["dispatch"] != "returned")
            && pre_dispatch_surface_retryable(&act, &initial_code)
            && let Some(base) = &baseline
        {
            if !sleep(Duration::from_millis(PRE_DISPATCH_SETTLE_RETRY_MS)).await {
                cancelled = true;
                failed_step = Some(index);
                first_error_code.get_or_insert_with(|| "operation_cancelled".into());
                first_error_message.get_or_insert_with(|| "Batch settle retry cancelled.".into());
                steps.push(json!({"step":index,"kind":kind,"request_id":step_request_id,"ok":false,"code":"operation_cancelled"}));
                break;
            }
            let obs2 = call(
                "computer.observe",
                json!({"target":args.target,"inline_image":false}),
                false,
            )
            .await;
            if !obs2.is_error
                && obs2.data["scene"]["binding"]["scope"]["pid"].as_u64() == Some(base.pid)
                && obs2.data["scene"]["binding"]["scope"]["window"].as_str()
                    == Some(base.window.as_str())
                && base.geometry.matches_scene(&obs2.data["scene"])
                && obs2.data["scene"]["blocked"] == false
                && obs2.data["scene"]["mutation_ready"] == true
                && let Ok([ox, oy]) = base.geometry.original_point(anchor_view)
            {
                let frame2 = obs2.data["frame"].as_str().unwrap_or("");
                let res2 = call(
                    "computer.resolve",
                    json!({"target":args.target,"frame":frame2,"locator":{"kind":"pixel","x":ox,"y":oy}}),
                    false,
                )
                .await;
                if !res2.is_error && !res2.data["reference"].is_null() {
                    act_args["reference"] = res2.data["reference"].clone();
                    act_args["request_id"] = json!(format!("{step_request_id}:r1"));
                    act = call("computer.act", act_args, false).await;
                    settled_retry = true;
                }
            }
        }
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
            if settled_retry {
                row["settled_retry"] = json!(true);
            }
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
    if let Some(coord) = lease_coordination {
        data["lease_coordination"] = coord;
    }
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
