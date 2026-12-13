//! Read-only bounded condition polling inspired by browser wait_for semantics.
//! Never sends input, acquires leases, activates windows, or replays actions.
use super::*;
use std::time::Duration;

mod polls;
mod schema;
mod visual;

#[cfg(test)]
pub(super) use polls::eval_unblocked;
#[cfg(not(test))]
use polls::eval_unblocked;
use polls::{eval_control, eval_foreground, poll_window};
pub(super) use schema::{
    VisualWaitMode, WaitCondition, WaitForArgs, validate_wait_for, wait_for_tool,
};
use visual::{VisualWaitState, eval_visual};

pub(super) enum PollEval {
    Matched(Value),
    Pending(Value),
    Fatal(DeviceResult),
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
        WaitCondition::Visual { .. } => "visual",
        WaitCondition::Unblocked { .. } => "unblocked",
    };
    let mut visual_state = VisualWaitState::default();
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
            WaitCondition::Visual {
                mode,
                min_changed_ratio,
                settle_ms,
                max_edge,
            } => {
                let reply = call(
                    "computer.capture_visual",
                    json!({
                        "target": args.target.as_deref().unwrap_or(""),
                        "max_edge": max_edge,
                        "feedback": "exclude",
                        "format": "png"
                    }),
                    false,
                )
                .await;
                eval_visual(
                    reply,
                    *mode,
                    *min_changed_ratio,
                    *settle_ms,
                    &mut visual_state,
                    Instant::now(),
                )
            }
            WaitCondition::Unblocked {
                allow_ordinary_occlusion,
            } => {
                let reply = call(
                    "computer.observe",
                    json!({"target": args.target.as_deref().unwrap_or(""), "inline_image": false}),
                    false,
                )
                .await;
                eval_unblocked(reply, *allow_ordinary_occlusion)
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
#[cfg(test)]
mod unblocked_tests;
