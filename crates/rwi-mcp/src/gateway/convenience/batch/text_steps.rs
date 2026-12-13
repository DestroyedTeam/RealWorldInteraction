//! Semantic and keyboard steps for `computer.batch`.
//!
//! These steps share the batch lease but never use the coordinate-action retry
//! path.  Their receipts deliberately contain no caller text or encoded key.
use super::{BatchAction, BatchArgs};
use crate::gateway::DeviceResult;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn pre_dispatch_surface_retryable(result: &DeviceResult, code: &str) -> bool {
    matches!(code, "local_pixel_surface_changed" | "stale_reference")
        && result.data["dispatch"] == "rejected_before_dispatch"
        && result.data["native_dispatch_entered"] == false
}

pub(super) fn hard_abort_code(code: &str) -> bool {
    matches!(
        code,
        "user_active"
            | "drag_interrupted_user_active"
            | "operation_cancelled"
            | "input_domain_fenced"
            | "batch_window_geometry_changed"
            | "lease_expired"
            | "session_mismatch"
            | "session_or_process_changed"
            | "window_epoch_changed"
            | "target_blocked"
            | "desktop_locked"
            | "secure_event_input_active"
    )
}

pub(super) fn error_code(result: &DeviceResult) -> String {
    result.data["code"]
        .as_str()
        .or_else(|| result.data["dispatch_error"]["code"].as_str())
        .or_else(|| result.data["receipt"]["dispatch_error"]["code"].as_str())
        .or_else(|| result.data["receipt"]["code"].as_str())
        .unwrap_or("batch_step_failed")
        .to_owned()
}

pub(super) struct TextStepOutcome {
    pub(super) ok: bool,
    pub(super) code: Option<String>,
    pub(super) status: Option<String>,
    pub(super) maybe_mutated: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record(
    outcome: TextStepOutcome,
    index: usize,
    kind: &str,
    request_id: &str,
    stop_on_error: bool,
    completed_steps: &mut usize,
    failed_step: &mut Option<usize>,
    first_error_code: &mut Option<String>,
    first_error_message: &mut Option<String>,
    steps: &mut Vec<Value>,
) -> bool {
    let TextStepOutcome {
        ok,
        code,
        status,
        maybe_mutated: _,
    } = outcome;
    if ok {
        *completed_steps += 1;
    } else {
        let code = code.unwrap_or_else(|| "batch_step_failed".to_owned());
        failed_step.get_or_insert(index);
        first_error_code.get_or_insert_with(|| code.clone());
        first_error_message
            .get_or_insert_with(|| "Batch semantic step failed; inspect code.".into());
        if stop_on_error || hard_abort_code(&code) {
            steps.push(json!({
                "step": index,
                "kind": kind,
                "request_id": request_id,
                "status": status,
                "ok": false,
                "code": code,
            }));
            return true;
        }
        steps.push(json!({
            "step": index,
            "kind": kind,
            "request_id": request_id,
            "status": status,
            "ok": false,
            "code": code,
        }));
        return false;
    }
    steps.push(json!({
        "step": index,
        "kind": kind,
        "request_id": request_id,
        "status": status,
        "ok": true,
    }));
    false
}

pub(super) fn is_text_step(action: &BatchAction) -> bool {
    matches!(
        action,
        BatchAction::TypeText { .. } | BatchAction::PressKey { .. } | BatchAction::SetText { .. }
    )
}

pub(super) async fn execute<F, Fut>(
    args: &BatchArgs,
    action: &BatchAction,
    step_request_id: &str,
    lease: &str,
    mutated: bool,
    latest_frame: &mut Option<String>,
    mut call: F,
) -> TextStepOutcome
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let (step_frame, step_element, set_text) = match action {
        BatchAction::TypeText { frame, element, .. }
        | BatchAction::PressKey { frame, element, .. } => (frame.as_ref(), element.as_ref(), false),
        BatchAction::SetText { frame, element, .. } => (frame.as_ref(), Some(element), true),
        _ => unreachable!("text step executor received a coordinate action"),
    };
    // Prefer an explicit step frame, then the freshest observed frame in this batch,
    // and only fall back to the pre-batch top-level `args.frame` before any mutation.
    let mut frame = step_frame
        .cloned()
        .or_else(|| latest_frame.clone())
        .or_else(|| (!mutated).then(|| args.frame.clone()).flatten());
    let mut element = step_element.cloned();
    let needs_observe = frame.is_none() || element.is_none();
    if needs_observe {
        let observed = call(
            "computer.observe",
            json!({"target":args.target,"inline_image":false}),
            false,
        )
        .await;
        if observed.is_error {
            return failed(&observed);
        }
        let Some(observed_frame) = observed.data["frame"].as_str().filter(|f| !f.is_empty()) else {
            return failed(&DeviceResult::error(
                "invalid_observation_reply",
                "Fresh observation returned no frame; no input was sent.",
            ));
        };
        *latest_frame = Some(observed_frame.to_owned());
        let needs_focused_element = element.is_none();
        if frame.is_none() || needs_focused_element {
            frame = Some(observed_frame.to_owned());
        }
        if needs_focused_element {
            element = focused_element(&observed.data);
            if element.is_none() {
                return failed(&DeviceResult::error(
                    "focus_target_required",
                    "No unambiguous keyboard-focused element was observed; supply element explicitly.",
                ));
            }
        }
    }
    let (Some(frame), Some(element)) = (frame, element) else {
        return failed(&DeviceResult::error(
            "invalid_observation_reply",
            "An exact semantic frame and element are required; no input was sent.",
        ));
    };
    let payload = match action {
        BatchAction::TypeText { text, .. } => json!({
            "target":args.target,
            "lease":lease,
            "request_id":step_request_id,
            "frame":frame,
            "element":element,
            "intent":"text",
            "value":text,
        }),
        BatchAction::PressKey {
            key, preparation, ..
        } => {
            let value = match rwi_core::KeyChordPayload::encode(key.clone(), *preparation) {
                Ok(value) => value,
                Err(error) => {
                    return failed(&DeviceResult::error(
                        "invalid_arguments",
                        &error.to_string(),
                    ));
                }
            };
            json!({
                "target":args.target,
                "lease":lease,
                "request_id":step_request_id,
                "frame":frame,
                "element":element,
                "intent":"key_chord",
                "value":value,
            })
        }
        BatchAction::SetText { text, .. } => json!({
            "target":args.target,
            "lease":lease,
            "request_id":step_request_id,
            "frame":frame,
            "element":element,
            "text":text,
        }),
        _ => unreachable!(),
    };
    let tool = if set_text {
        "computer.set_text"
    } else {
        "computer.act_checked"
    };
    let result = call(tool, payload, false).await;
    // `computer.set_text` returns a nested `{"receipt": Receipt, ...}` envelope
    // (`rwi-core/src/set_text_route.rs:234`), whereas `computer.act_checked` is flat.
    let receipt = if set_text {
        if result.data["receipt"].is_object() {
            &result.data["receipt"]
        } else {
            &Value::Null
        }
    } else {
        &result.data
    };
    let ok = !result.is_error
        && receipt["dispatch"] == "returned"
        && receipt["dispatch_error"].is_null();
    let code = (!ok).then(|| error_code(&result));
    let rejected_before_dispatch = (receipt["dispatch"] == "rejected_before_dispatch"
        || (result.is_error && result.data["dispatch"] == "rejected_before_dispatch")
        || (result.is_error && result.data["native_dispatch_entered"] == false))
        && receipt["dispatch"] != "returned"
        && receipt.get("native_dispatch_entered") != Some(&json!(true))
        && result.data.get("native_dispatch_entered") != Some(&json!(true));
    TextStepOutcome {
        ok,
        code,
        status: receipt["dispatch"].as_str().map(str::to_owned),
        maybe_mutated: !rejected_before_dispatch,
    }
}

fn failed(result: &DeviceResult) -> TextStepOutcome {
    TextStepOutcome {
        ok: false,
        code: Some(error_code(result)),
        status: result.data["dispatch"].as_str().map(str::to_owned),
        maybe_mutated: false,
    }
}

fn focused_element(observation: &Value) -> Option<String> {
    let mut ids = BTreeSet::new();
    for value in [
        &observation["adapter_status"]["focused_element_ids"],
        &observation["adapter_status"]["observation_consistency"]["ax_coverage_after"]["focused_element_ids"],
        &observation["adapter_status"]["native_details"]["focused_element_ids"],
        &observation["adapter_status"]["native_details"]["uia"]["focused_element_ids"],
    ] {
        add_string_array(value, &mut ids);
    }
    for value in [
        &observation["adapter_status"]["native_details"]["uia"]["details"],
        &observation["adapter_status"]["native_details"]["uia"]["walk"]["details"],
        &observation["scene"]["elements"],
    ] {
        add_focused_rows(value, &mut ids);
    }
    for value in [
        &observation["adapter_status"]["focused_element"],
        &observation["adapter_status"]["focused_element_id"],
        &observation["adapter_status"]["native_details"]["focused_element"],
        &observation["adapter_status"]["native_details"]["focused_element_id"],
    ] {
        if let Some(id) = value.as_str().filter(|id| !id.is_empty()) {
            ids.insert(id.to_owned());
        }
    }
    (ids.len() == 1).then(|| ids.into_iter().next().unwrap())
}

fn add_string_array(value: &Value, ids: &mut BTreeSet<String>) {
    if let Some(values) = value.as_array() {
        ids.extend(
            values
                .iter()
                .filter_map(Value::as_str)
                .filter(|id| !id.is_empty())
                .map(str::to_owned),
        );
    }
}

fn add_focused_rows(value: &Value, ids: &mut BTreeSet<String>) {
    let Some(rows) = value.as_array() else {
        return;
    };
    for row in rows {
        if row["keyboard_focus"] != true {
            continue;
        }
        if let Some(id) = row["element_id"]
            .as_str()
            .or_else(|| row["id"].as_str())
            .filter(|id| !id.is_empty())
        {
            ids.insert(id.to_owned());
        }
    }
}

#[cfg(test)]
mod hard_abort_tests {
    use super::hard_abort_code;

    #[test]
    fn mid_drag_user_active_hard_aborts_batch() {
        assert!(hard_abort_code("drag_interrupted_user_active"));
        assert!(hard_abort_code("user_active"));
        assert!(!hard_abort_code("stale_reference"));
    }
}
