//! Live session controller (`LiveController`), status reporting, and cached
//! image export (`computer.live_image`).
use super::{
    Controls, HOST_DESCRIPTION, Mode, NATIVE_DESCRIPTION, SOURCE_RECOVERY_ATTEMPTS, State,
    VIEW_LEASE,
};
use rwi_core::{
    LiveAction, LiveController, LiveViewUpdate, Result, fault,
    live_image::{CachedLiveImage, LiveImageQuery, LiveImageReply, MAX_LIVE_IMAGE_AGE_MS},
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn settled(state: &State, action: LiveAction) -> bool {
    match action {
        LiveAction::Pause => !state.image_present,
        LiveAction::Hide => !state.visible && !state.image_present,
        LiveAction::Stop | LiveAction::Complete => {
            state.mode == Mode::Stopped
                && state.worker_done
                && !state.capture_pending
                && !state.native_pending()
                && !state.visible
                && !state.image_present
        }
        LiveAction::Start | LiveAction::Resume => {
            state.mode != Mode::Running
                || !state.presentation_allowed()
                || state.options.host_image_only
                || (state.visible && state.image_present)
        }
        LiveAction::Status => true,
    }
}

fn annotate_stop(action: LiveAction, started: Instant, mut status: Value) -> Value {
    if matches!(action, LiveAction::Stop | LiveAction::Complete) {
        let known = status["status"] == "stopped"
            && [
                "worker_done",
                "capture_pending",
                "native_call_pending",
                "presenter_visible",
                "presenter_image_present",
            ]
            .iter()
            .all(|f| status[*f].is_boolean());
        let drained = known
            && status["worker_done"] == true
            && status["capture_pending"] == false
            && status["native_call_pending"] == false
            && status["presenter_visible"] == false
            && status["presenter_image_present"] == false;
        let budget_ms = if action == LiveAction::Complete {
            rwi_pointer::live_hud::COMPLETION_DURATION_MS + 350
        } else {
            500
        };
        status["stop_completion"] = json!({
            "state": if !known { "unknown" } else if drained { "drained" } else { "pending" },
            "soft_wait_budget_ms": budget_ms,
            "wait_elapsed_ms": started.elapsed().as_millis(),
        });
    }
    status
}

impl Controls {
    pub(crate) fn control_value(&self, action: LiveAction) -> Value {
        let started = Instant::now();
        let budget = Duration::from_millis(match action {
            LiveAction::Stop => 500,
            LiveAction::Complete => rwi_pointer::live_hud::COMPLETION_DURATION_MS + 350,
            _ => 250,
        });
        if let Ok(mut s) = self.shared.state.lock() {
            s.control(action);
            self.shared.wake.notify_all();
            let until = started + budget;
            while !settled(&s, action) && Instant::now() < until {
                let slice = until
                    .saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(10));
                match self.shared.wake.wait_timeout(s, slice) {
                    Ok((st, _)) => s = st,
                    Err(_) => {
                        return json!({"status":"unavailable","last_error":"live_state_poisoned"});
                    }
                }
            }
        }
        annotate_stop(action, started, self.status())
    }

    pub(crate) fn status(&self) -> Value {
        let Ok(mut s) = self.shared.state.lock() else {
            return json!({"status":"unavailable"});
        };
        s.expire();
        let presentation = if s.options.host_image_only {
            HOST_DESCRIPTION
        } else {
            NATIVE_DESCRIPTION
        };
        json!({
            "session_id": format!("live:{}", self.id),
            "status": format!("{:?}", s.mode).to_lowercase(),
            "ownership": "this_MCP_device_context",
            "presentation": presentation,
            "follow": "successful_explicit_bind_window_only; RWI Agent windows excluded",
            "requested_preview_display": s.display,
            "source": s.metadata,
            "frames_captured": s.captured,
            "frames_presented": s.presented,
            "capture_pending": s.capture_pending || s.native_pending(),
            "worker_done": s.worker_done,
            "native_call_pending": s.native_pending(),
            "presenter_visible": s.visible,
            "presenter_image_present": s.image_present,
            "user_hidden": s.mode == Mode::Hidden,
            "presentation_suspended": !s.presentation_allowed(),
            "host_view_binding": s.host_view.as_ref().map(|v| &v.id),
            "host_view_lease_ms": s.host_view.as_ref().map(|_| VIEW_LEASE.as_millis()),
            "presenter_window": s.window_id,
            "last_capture_ms": s.last_capture_ms,
            "last_error": s.last_error,
            "last_error_detail": s.last_error_detail,
            "source_recovery": {
                "pending": s.mode == Mode::Recovering,
                "attempts": s.source_retry_count,
                "max_attempts": SOURCE_RECOVERY_ATTEMPTS,
                "retry_after_ms": s.source_retry_at.map(|at| at.saturating_duration_since(Instant::now()).as_millis()),
                "read_only": true,
                "input_replay": false,
                "source_reselected": false,
                "exhausted": s.mode == Mode::Paused && s.source_retry_count >= SOURCE_RECOVERY_ATTEMPTS,
            },
            "stop_reason": s.stop_reason,
            "presenter_failure": s.presenter_failure,
            "expires_in_ms": s.deadline.saturating_duration_since(Instant::now()).as_millis(),
            "frame_created": false,
            "input_authority": false,
            "input_sent": false,
            "retention": "shared volatile latest PNG cache; optional native displayed image; no disk recording",
            "capture_protection": "WDA_EXCLUDEFROMCAPTURE applied on native panel; pause clears the preview",
        })
    }
}

impl LiveController for Controls {
    fn latest_image(&self, query: LiveImageQuery) -> Result<LiveImageReply> {
        query.validate()?;
        let mut s = self
            .shared
            .state
            .lock()
            .map_err(|_| fault("live_state_unavailable", "Preview state unavailable."))?;
        s.expire();
        let gate = s.host_view.as_ref().ok_or_else(|| {
            fault(
                "live_image_unbound",
                "Cached images require an existing Host view binding.",
            )
        })?;
        if query.view_id != gate.id {
            return Err(fault(
                "live_view_mismatch",
                "The image request belongs to another Host view.",
            ));
        }
        let readable =
            s.accepts(s.generation) || (s.mode == Mode::Completing && s.presentation_allowed());
        if !readable {
            return Err(fault(
                "live_image_unavailable",
                "Preview is hidden, paused, stopped, expired or awaiting real Host presence.",
            ));
        }
        let cache = s.export_latest.as_ref().ok_or_else(|| {
            fault(
                "live_image_pending",
                "No bounded current PNG is retained; no capture was started.",
            )
        })?;
        if cache.received_at.elapsed() > Duration::from_millis(MAX_LIVE_IMAGE_AGE_MS)
            || cache.cursor.generation != s.generation
            || cache.cursor.sequence != s.captured
        {
            s.export_latest = None;
            return Err(fault(
                "live_image_stale",
                "Cached PNG expired; no capture, retry or old-frame substitute.",
            ));
        }
        if query.after == Some(cache.cursor) {
            return Ok(LiveImageReply::Unchanged(cache.cursor));
        }
        Ok(LiveImageReply::Ready(CachedLiveImage {
            cursor: cache.cursor,
            image: cache.image.clone(),
        }))
    }

    fn control(&self, action: LiveAction) -> Result<Value> {
        Ok(self.control_value(action))
    }

    fn control_companion(&self, action: LiveAction) -> Result<Value> {
        if action == LiveAction::Start {
            return Err(fault(
                "live_start_requires_executor",
                "Preview creation stays on the native work lane.",
            ));
        }
        Ok(self.control_companion_value(action))
    }

    fn view_update(&self, update: LiveViewUpdate) -> Result<Value> {
        let mut s = self
            .shared
            .state
            .lock()
            .map_err(|_| fault("live_state_unavailable", "Preview state unavailable."))?;
        s.expire();
        if s.mode == Mode::Stopped {
            return Ok(json!({"accepted": false, "reason": "preview_stopped"}));
        }
        let before = s.presentation_allowed();
        let gate = s.host_view.as_mut().ok_or_else(|| {
            fault(
                "live_view_unbound",
                "This preview has no Host view binding.",
            )
        })?;
        let accepted = gate.update(&update, Instant::now())?;
        let after = s.presentation_allowed();
        if before != after {
            s.clear();
        }
        self.shared.wake.notify_all();
        Ok(json!({
            "accepted": accepted,
            "presentation_allowed": after,
            "sequence": update.sequence,
        }))
    }
}
