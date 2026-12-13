//! Internal adapter-only session-companion Live RPC (`computer.companion_live`).
//! Not advertised in the model tool catalog and never creates durable executions.
mod remote;
use super::{dispatch::fault_result, *};
use remote::{RemoteFrameArgs, decode_remote_frame};
use rwi_core::{LiveAction, LiveOptions, LiveViewUpdate};

pub(super) const METHOD: &str = "computer.companion_live";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CompanionArgs {
    action: String,
    owner_target: String,
    #[serde(default)]
    source_target: Option<String>,
    #[serde(default)]
    options: Option<LiveOptions>,
    #[serde(default)]
    view: Option<LiveViewUpdate>,
    #[serde(default)]
    remote: Option<RemoteFrameArgs>,
}

pub(super) fn check_context_open(closed: &AtomicBool) -> rwi_core::Result<()> {
    if closed.load(Ordering::Acquire) {
        return Err(rwi_core::fault(
            "context_closed",
            "No companion Live after context closure.",
        ));
    }
    Ok(())
}

fn parse_control_action(action: &str) -> Option<LiveAction> {
    match action {
        "complete" => Some(LiveAction::Complete),
        "stop" => Some(LiveAction::Stop),
        "hide" => Some(LiveAction::Hide),
        "pause" => Some(LiveAction::Pause),
        "resume" => Some(LiveAction::Resume),
        "status" => Some(LiveAction::Status),
        _ => None,
    }
}

impl Runtime {
    pub(super) async fn companion_live_call(
        &self,
        peer: &PeerPin,
        policy: &Principal,
        token: Option<&str>,
        arguments: serde_json::Value,
    ) -> DeviceResult {
        if !policy.observe {
            return DeviceResult::error("permission_denied", "No observation authorization.");
        }
        let args: CompanionArgs = match serde_json::from_value(arguments) {
            Ok(v) => v,
            Err(_) => {
                return DeviceResult::error(
                    "invalid_arguments",
                    "Use companion_live action, owner_target, and optional source_target/options.",
                );
            }
        };
        let Some(context) = self.context(peer, token) else {
            return DeviceResult::error("context_unknown", "Use the authenticated owning context.");
        };
        if !context.owns_target(&json!(args.owner_target)) {
            return DeviceResult::error(
                "foreign_target",
                "Companion Live owner target must belong to this context.",
            );
        }
        if context.closed.load(Ordering::Acquire) {
            return DeviceResult::error(
                "context_closed",
                "No companion Live after context closure.",
            );
        }

        if args.action == "sync" {
            let Some(source_target) = args.source_target else {
                return DeviceResult::error(
                    "invalid_arguments",
                    "companion_live sync requires source_target.",
                );
            };
            if !context.owns_target(&json!(source_target)) {
                return DeviceResult::error(
                    "foreign_target",
                    "Companion Live source target must belong to this context.",
                );
            }
            let mut options = match args.options {
                Some(opts) => opts,
                None => match serde_json::from_value::<LiveOptions>(json!({"companion": true})) {
                    Ok(opts) => opts,
                    Err(_) => {
                        return DeviceResult::error(
                            "invalid_live_options",
                            "Companion Live defaults unavailable.",
                        );
                    }
                },
            };
            if !options.host_image_only && options.host_view_id.is_some() {
                return DeviceResult::error(
                    "invalid_live_presentation",
                    "Companion Live native mode cannot carry a Host view binding.",
                );
            }
            options.companion = true;
            if let Err(e) = options.validate() {
                return fault_result(e);
            }
            // Non-blocking fast path: renew an already-running same-source companion session
            // on `live_gate` without contending with `context.gate` / `context.executor`.
            let fast_ctrl = context
                .live_controls
                .lock()
                .ok()
                .and_then(|c| c.get(&args.owner_target).cloned());
            if let Some(Ok(ctrl)) = fast_ctrl
                && let Ok(live_permit) = context.live_gate.clone().try_acquire_owned()
            {
                let src = source_target.clone();
                let dur = options.duration_ms;
                let host_pid = options.host_client_pid;
                let ctx_check = context.clone();
                if let Ok(fast_res) = tokio::task::spawn_blocking(move || {
                    let _permit = live_permit;
                    check_context_open(&ctx_check.closed)?;
                    ctrl.refresh_companion_deadline(&src, dur, host_pid)
                })
                .await
                {
                    match fast_res {
                        Ok(Some(v)) => {
                            let mut result = DeviceResult::value(v);
                            result.data["result_kind"] = json!("companion_live");
                            result.data["native_dispatch_entered"] = json!(false);
                            return result;
                        }
                        Err(e) if e.code != "capability_unavailable" => return fault_result(e),
                        Ok(None) | Err(_) => {}
                    }
                }
            }
            let Ok(permit) = context.gate.clone().try_acquire_owned() else {
                return DeviceResult::error(
                    "context_busy",
                    "Context is busy; companion Live sync skipped without blocking.",
                );
            };
            if context.closed.load(Ordering::Acquire) {
                return DeviceResult::error(
                    "context_closed",
                    "No companion Live after context closure.",
                );
            }
            let owner_target = args.owner_target;
            return match tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let Ok(mut executor) = context.executor.lock() else {
                    return DeviceResult::error(
                        "executor_unavailable",
                        "Native context executor unavailable.",
                    );
                };
                match executor.companion_live_sync(&owner_target, &source_target, options) {
                    Ok(mut result) => {
                        result.data["result_kind"] = json!("companion_live");
                        result.data["native_dispatch_entered"] = json!(false);
                        result
                    }
                    Err(e) => fault_result(e),
                }
            })
            .await
            {
                Ok(result) => result,
                Err(_) => DeviceResult::error(
                    "companion_live_worker_failed",
                    "Companion Live sync worker failed.",
                ),
            };
        }

        if args.action == "present_remote" {
            let Some(remote_args) = args.remote else {
                return DeviceResult::error(
                    "invalid_arguments",
                    "companion_live present_remote requires remote frame payload.",
                );
            };
            let frame = match decode_remote_frame(remote_args, args.options) {
                Ok(f) => f,
                Err(e) => return fault_result(e),
            };
            // Non-blocking fast path (`RWI-TICKET-20261213-003`): push remote frames directly
            // into the active presenter via `live_gate` so concurrent tool execution on
            // `context.gate` / `context.executor` never drops or freezes Live frames.
            let fast_ctrl = context
                .live_controls
                .lock()
                .ok()
                .and_then(|c| c.get(&args.owner_target).cloned());
            if let Some(Ok(ctrl)) = fast_ctrl
                && let Ok(live_permit) = context.live_gate.clone().try_acquire_owned()
            {
                let fast_frame = frame.clone();
                let ctx_check = context.clone();
                if let Ok(fast_res) = tokio::task::spawn_blocking(move || {
                    let _permit = live_permit;
                    check_context_open(&ctx_check.closed)?;
                    ctrl.present_remote_companion(&fast_frame)
                })
                .await
                {
                    match fast_res {
                        Ok(Some(v)) => {
                            let mut result = DeviceResult::value(v);
                            result.data["result_kind"] = json!("companion_live");
                            result.data["native_dispatch_entered"] = json!(false);
                            return result;
                        }
                        Err(e) if e.code != "capability_unavailable" => return fault_result(e),
                        Ok(None) | Err(_) => {}
                    }
                }
            }
            let Ok(permit) = context.gate.clone().try_acquire_owned() else {
                return DeviceResult::error(
                    "context_busy",
                    "Context is busy; remote companion frame skipped without blocking.",
                );
            };
            if context.closed.load(Ordering::Acquire) {
                return DeviceResult::error(
                    "context_closed",
                    "No companion Live after context closure.",
                );
            }
            let owner_target = args.owner_target;
            return match tokio::task::spawn_blocking(move || {
                let _permit = permit;
                let Ok(mut executor) = context.executor.lock() else {
                    return DeviceResult::error(
                        "executor_unavailable",
                        "Native context executor unavailable.",
                    );
                };
                match executor.companion_live_present_remote(&owner_target, frame) {
                    Ok(mut result) => {
                        result.data["result_kind"] = json!("companion_live");
                        result.data["native_dispatch_entered"] = json!(false);
                        result
                    }
                    Err(e) => fault_result(e),
                }
            })
            .await
            {
                Ok(result) => result,
                Err(_) => DeviceResult::error(
                    "companion_live_worker_failed",
                    "Companion Live remote presenter worker failed.",
                ),
            };
        }

        if args.action == "view_update" {
            let Some(update) = args.view else {
                return DeviceResult::error(
                    "invalid_arguments",
                    "companion_live view_update requires view payload.",
                );
            };
            if let Err(e) = update.validate() {
                return fault_result(e);
            }
            let Ok(permit) = context.live_gate.clone().try_acquire_owned() else {
                return DeviceResult::error(
                    "live_control_busy",
                    "Live control lane is busy; no input was dispatched.",
                );
            };
            let controller = match context.live_controls.lock() {
                Ok(controls) => controls.get(&args.owner_target).cloned(),
                Err(_) => {
                    return DeviceResult::error(
                        "live_state_unavailable",
                        "Owned preview registry is unavailable.",
                    );
                }
            };
            let controller = match controller {
                Some(Ok(c)) => c,
                Some(Err(e)) => return fault_result(e),
                None => {
                    return DeviceResult::error(
                        "unknown_target",
                        "Companion Live owner target was retired.",
                    );
                }
            };
            return match tokio::task::spawn_blocking(move || {
                let _permit = permit;
                if context.closed.load(Ordering::Acquire) {
                    return DeviceResult::error(
                        "context_closed",
                        "No companion Live after context closure.",
                    );
                }
                let mut result = match controller.view_update(update) {
                    Ok(v) => DeviceResult::value(v),
                    Err(e) => fault_result(e),
                };
                result.data["result_kind"] = json!("companion_live");
                result.data["native_dispatch_entered"] = json!(false);
                result
            })
            .await
            {
                Ok(result) => result,
                Err(_) => DeviceResult::error(
                    "companion_live_worker_failed",
                    "Companion Live view_update worker failed.",
                ),
            };
        }

        let Some(live_action) = parse_control_action(&args.action) else {
            return DeviceResult::error(
                "invalid_arguments",
                "Unknown companion_live action; use sync/present_remote/view_update/complete/stop/hide/pause/resume/status.",
            );
        };
        if args.source_target.is_some()
            || args.options.is_some()
            || args.view.is_some()
            || args.remote.is_some()
        {
            return DeviceResult::error(
                "invalid_arguments",
                "Companion Live control actions take only action and owner_target.",
            );
        }
        let Ok(permit) = context.live_gate.clone().try_acquire_owned() else {
            return DeviceResult::error(
                "live_control_busy",
                "Live control lane is busy; no input was dispatched.",
            );
        };
        if context.closed.load(Ordering::Acquire) {
            return DeviceResult::error(
                "context_closed",
                "No companion Live after context closure.",
            );
        }
        let controller = match context.live_controls.lock() {
            Ok(controls) => controls.get(&args.owner_target).cloned(),
            Err(_) => {
                return DeviceResult::error(
                    "live_state_unavailable",
                    "Owned preview registry is unavailable.",
                );
            }
        };
        let controller = match controller {
            Some(Ok(c)) => c,
            Some(Err(e)) => return fault_result(e),
            None => {
                return DeviceResult::error(
                    "unknown_target",
                    "Companion Live owner target was retired.",
                );
            }
        };
        match tokio::task::spawn_blocking(move || {
            let _permit = permit;
            if context.closed.load(Ordering::Acquire) {
                return DeviceResult::error(
                    "context_closed",
                    "No companion Live after context closure.",
                );
            }
            let mut result = match controller.control_companion(live_action) {
                Ok(v) => DeviceResult::value(v),
                Err(e) => fault_result(e),
            };
            result.data["result_kind"] = json!("companion_live");
            result.data["native_dispatch_entered"] = json!(false);
            result
        })
        .await
        {
            Ok(result) => result,
            Err(_) => DeviceResult::error(
                "companion_live_worker_failed",
                "Companion Live control worker failed.",
            ),
        }
    }
}

#[cfg(all(test, feature = "fixture"))]
#[path = "companion_live_tests.rs"]
mod tests;
