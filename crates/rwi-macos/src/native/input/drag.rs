//! One bounded, guarded, device-paced left-button drag.
//! Default delivery is non-stealing background `CGEventPostToPid`; opt-in
//! `DragDeliveryOptions::ForegroundSystem` posts via `CGEventPost(HID)` so
//! WindowServer updates global `+[NSEvent pressedMouseButtons]` for Chromium /
//! Electron web drags (`hush#486`) while enforcing exact foreground + RAII release.
use super::*;
use core_graphics::event::CGEventTapLocation;
use rwi_core::input_trajectory::{self, TrajectorySink};
use rwi_core::trajectory::DragPath;
use std::sync::Arc;
use std::time::Instant;

/// Synchronous AX guards cannot sustain a 16 ms grid in real applications.
/// This is a development cadence, not a frame-rate or latency guarantee.
pub(crate) const NATIVE_SAMPLE_INTERVAL_MS: u64 = 64;

enum DragRoute {
    Background(crate::background::Delivery),
    ForegroundHid {
        expected_foreground: rwi_core::ForegroundState,
        displays: Vec<Display>,
    },
}

struct Sink<'a> {
    native: &'a mut NativeMac,
    frame: Rect,
    route: DragRoute,
    expected: &'a Binding,
    target: &'a Resolved,
    counters: Arc<std::sync::atomic::AtomicU64>,
    started: Instant,
    gesture: MouseGesture,
    primer_posted: bool,
    down_posted: bool,
}

impl Sink<'_> {
    fn deliver(&self, event: &CGEvent, point: [f64; 2]) {
        match &self.route {
            DragRoute::Background(delivery) => {
                crate::background::deliver_pointer(event, delivery, point);
            }
            DragRoute::ForegroundHid { .. } => {
                crate::activity::record_cg_event_post(
                    crate::activity::PostScope::HidAndCombined,
                    event,
                    || event.post(CGEventTapLocation::HID),
                );
            }
        }
    }
}

fn validate_drag_point(
    frame: Rect,
    point: [f64; 2],
    foreground_displays: Option<&[Display]>,
) -> Result<()> {
    if !point.iter().all(|v| v.is_finite()) || !frame.contains(point) {
        return Err(fault(
            "drag_point_outside_window",
            "Every drag sample must stay inside the pinned window frame; no input.",
        ));
    }
    validate_capture_fringe(frame, point, &Intent::Click)?;
    if let Some(displays) = foreground_displays {
        foreground_move::require_display_point(displays, point)?;
    }
    Ok(())
}

impl TrajectorySink for Sink<'_> {
    fn sample_interval_ms(&self) -> u64 {
        NATIVE_SAMPLE_INTERVAL_MS
    }
    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
    fn sleep_ms(&mut self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    fn validate_point(&mut self, point: [f64; 2]) -> Result<()> {
        let fg_displays = match &self.route {
            DragRoute::Background(_) => None,
            DragRoute::ForegroundHid { displays, .. } => Some(displays.as_slice()),
        };
        validate_drag_point(self.frame, point, fg_displays)
    }
    fn guard_point(&mut self, point: [f64; 2], held: bool) -> Result<()> {
        operation::checkpoint(if held {
            "macos_drag_guard_held"
        } else {
            "macos_drag_guard_idle"
        })?;
        if !held {
            if let DragRoute::ForegroundHid { .. } = &self.route
                && !self.primer_posted
            {
                // Debounce HID activity only before the primer move; post-primer
                // pre-down verification stays immediate and strict.
                crate::activity::require_settled(
                    crate::activity::ActivitySource::Hid,
                    "macos_foreground_drag_user_active_debounce",
                    "Foreground HID drag yields to sustained or unknown HID activity.",
                )?;
            }
            // First input of this invocation: run slow AX grounding BEFORE the final
            // foreground/CG z-order guard (`AUDIT-20261214-003` P2-N1, matching foreground_click.rs).
            let facts = self.native.drag_anchor_facts(self.target)?;
            facts.validate(self.expected, self.target, Kind::Drag)?;
            if let DragRoute::ForegroundHid {
                expected_foreground,
                ..
            } = &self.route
            {
                foreground_move::guard(self.native, expected_foreground, point)?;
            }
            return Ok(());
        }
        // Held guards stay cheap and bounded: identity, process, exact window,
        // point containment, and (for foreground HID) exact foreground + display.
        let identity = console_identity()?;
        if identity != self.native.identity
            || process_epoch(self.native.pid)? != self.native.process
        {
            return Err(fault(
                "session_or_process_changed",
                "Native context or process changed mid-drag; stop and release.",
            ));
        }
        let window = windows()?
            .into_iter()
            .find(|w| w.id == self.native.window && w.pid == self.native.pid)
            .ok_or_else(|| {
                fault(
                    "window_binding_changed",
                    "The pinned window disappeared mid-drag; stop and release.",
                )
            })?;
        if !window.rect.same(self.frame) || !self.frame.contains(point) {
            return Err(fault(
                "drag_binding_changed",
                "Window bounds or drag point changed mid-drag; stop and release.",
            ));
        }
        if let DragRoute::ForegroundHid {
            expected_foreground,
            ..
        } = &self.route
        {
            if !unsafe { ffi::CGPreflightPostEventAccess() }
                || !unsafe { ffi::CGPreflightListenEventAccess() }
            {
                return Err(fault(
                    "input_permission_missing",
                    "Foreground drag permissions changed mid-drag; stop and release.",
                ));
            }
            let hid_seconds = crate::activity::seconds_since_hid_input();
            if hid_seconds.is_none_or(|seconds| seconds < 1.2) {
                return Err(mid_drag_user_active_fault(hid_seconds));
            }
            foreground_move::require_display_point(&displays()?, point)?;
            if activation::foreground_state()? != *expected_foreground {
                return Err(fault(
                    "foreground_changed",
                    "Exact foreground receiver changed mid-drag; stop and release.",
                ));
            }
        }
        Ok(())
    }
    fn press_left(&mut self, point: [f64; 2]) -> Result<()> {
        // Background AppKit views can retain stale pointer-tracking state, and
        // foreground HID drags move the cursor to the grounded origin before down.
        // Guard immediately before LeftMouseDown so a failure never posts a
        // spurious LeftMouseUp (down_posted remains false until down is posted).
        let moved = self.gesture.tracking_event()?;
        self.primer_posted = true;
        dispatch::count(&self.counters);
        self.deliver(&moved, point);
        std::thread::sleep(std::time::Duration::from_millis(12));
        self.guard_point(point, false)?;
        let event = self.gesture.down_event()?;
        self.down_posted = true;
        dispatch::count(&self.counters);
        self.deliver(&event, point);
        Ok(())
    }
    fn move_held(&mut self, point: [f64; 2]) -> Result<()> {
        let (event, motion) = self.gesture.motion_event(point)?;
        dispatch::count(&self.counters);
        self.deliver(&event, point);
        self.gesture.commit_motion(motion);
        Ok(())
    }
    fn release_left(&mut self) -> Result<()> {
        if !self.down_posted {
            return Ok(());
        }
        self.down_posted = false;
        let event = self.gesture.release_event()?;
        dispatch::count(&self.counters);
        self.deliver(&event, self.gesture.last_point());
        Ok(())
    }
}

/// Honest post-dispatch fault for mid-drag HID yield (`held == true`):
/// `LeftMouseDown` (and possibly `LeftMouseDragged`) was already posted to HID,
/// so unlike pre-dispatch `activity::user_active_fault` this uses a dedicated
/// post-dispatch code (`drag_interrupted_user_active`) that NEVER triggers
/// `FaultClass::UserActive` retry injection and NEVER claims
/// `native_input_dispatched: false` or "without sending" / blind retry.
fn mid_drag_user_active_fault(hid_seconds_since_input: Option<f64>) -> rwi_core::Fault {
    let mut error = fault(
        "drag_interrupted_user_active",
        "Foreground HID drag stopped and scheduled LeftMouseUp release after recent or unknown HID activity mid-drag. Partial foreground pointer input was ALREADY dispatched; inspect fresh application state via computer.snapshot before deciding any follow-up, and NEVER replay this drag.",
    );
    error.diagnostic = Some(Box::new(serde_json::json!({
        "phase": "mid_drag_held",
        "hid_seconds_since_input": hid_seconds_since_input,
        "human_attested": false,
        "event_source_class": "unknown",
        "native_input_dispatched": true,
        "partial_input_dispatched": true,
        "release_scheduled": true,
        "replay_allowed": false
    })));
    error
}

impl NativeMac {
    pub(super) fn dispatch_drag(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        path: &DragPath,
        options: &rwi_core::DragDeliveryOptions,
    ) -> Result<()> {
        let frame = self.window_frame()?;
        let route = match options {
            rwi_core::DragDeliveryOptions::BackgroundWindow {} => {
                if !crate::background::pointer_delivery_available() {
                    return Err(fault(
                        "background_delivery_unavailable",
                        "Window-local background event addressing is unavailable on this macOS build; no input dispatched.",
                    ));
                }
                DragRoute::Background(crate::background::Delivery {
                    pid: self.pid,
                    window: self.window,
                    frame,
                })
            }
            rwi_core::DragDeliveryOptions::ForegroundSystem {
                expected_foreground,
            } => {
                expected_foreground.validate()?;
                DragRoute::ForegroundHid {
                    expected_foreground: expected_foreground.clone(),
                    displays: displays()?,
                }
            }
        };
        let counters = self.dispatches.clone();
        let mut sink = Sink {
            native: self,
            frame,
            route,
            expected,
            target,
            counters,
            started: Instant::now(),
            gesture: MouseGesture::new(target.point, CGMouseButton::Left)?,
            primer_posted: false,
            down_posted: false,
        };
        let stats = input_trajectory::execute(path, target.point, &mut sink)?;
        let _ = stats;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_drag_point_validation_enforces_frame_and_single_unrotated_display() {
        let frame = Rect {
            x: 100.0,
            y: 100.0,
            w: 400.0,
            h: 300.0,
        };
        let display = Display {
            id: 1,
            uuid: None,
            built_in: true,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 350.0,
                h: 600.0,
            },
            pixels: [350, 600],
            rotation: 0.0,
        };
        // Inside both frame and display -> OK for both routes.
        assert!(validate_drag_point(frame, [200.0, 200.0], None).is_ok());
        assert!(
            validate_drag_point(frame, [200.0, 200.0], Some(std::slice::from_ref(&display)))
                .is_ok()
        );
        // Inside frame (x=420) but outside physical display (max x=350):
        // background allows window-local point, foreground HID fails closed!
        assert!(validate_drag_point(frame, [420.0, 200.0], None).is_ok());
        assert_eq!(
            validate_drag_point(frame, [420.0, 200.0], Some(std::slice::from_ref(&display)))
                .unwrap_err()
                .code,
            "foreground_point_unmapped"
        );
        // Outside window frame fails closed for both routes.
        assert_eq!(
            validate_drag_point(frame, [50.0, 200.0], Some(std::slice::from_ref(&display)))
                .unwrap_err()
                .code,
            "drag_point_outside_window"
        );
        // Rotated display fails closed for foreground HID.
        let mut rotated = display;
        rotated.rotation = 90.0;
        assert_eq!(
            validate_drag_point(frame, [200.0, 200.0], Some(std::slice::from_ref(&rotated)))
                .unwrap_err()
                .code,
            "foreground_point_unmapped"
        );
    }

    #[test]
    fn foreground_drag_route_is_opt_in_and_preserves_default_background_delivery() {
        let input_src = include_str!("../input.rs");
        assert!(input_src.contains("DragDeliveryOptions::parse(value)"));
        assert!(input_src.contains("self.dispatch_drag(expected, target, path, &drag_options)"));
        let drag_src = include_str!("drag.rs");
        assert!(drag_src.contains("CGEventTapLocation::HID"));
        assert!(drag_src.contains("PostScope::HidAndCombined"));
        assert!(drag_src.contains("if !self.down_posted"));
    }

    #[test]
    fn mid_drag_user_active_fault_reports_partial_dispatch_truthfully_and_forbids_replay() {
        let mut err = mid_drag_user_active_fault(Some(0.3));
        assert_eq!(err.code, "drag_interrupted_user_active");
        assert!(!err.next_step.contains("without sending"));
        assert!(!err.next_step.contains("retry with a fresh request_id"));
        assert!(err.next_step.contains("ALREADY dispatched"));
        assert!(err.next_step.contains("NEVER replay"));

        // Must NOT be reclassified as pre-dispatch FaultClass::UserActive by server/gateway
        // fault_class annotation hooks (annotate_fault + annotate_error_data).
        assert_eq!(rwi_core::fault_class::annotate_fault(&mut err), None);
        let diag = err
            .diagnostic
            .as_ref()
            .expect("mid-drag diagnostic required");
        assert_eq!(diag["phase"], "mid_drag_held");
        assert_eq!(diag["native_input_dispatched"], true);
        assert_eq!(diag["partial_input_dispatched"], true);
        assert_eq!(diag["release_scheduled"], true);
        assert_eq!(diag["replay_allowed"], false);
        assert_eq!(diag["hid_seconds_since_input"], 0.3);
        assert!(diag.get("retry_after_ms").is_none());
        assert!(diag.get("classification").is_none());

        // Also simulate real input_trajectory wire-wrapped receipt passing through annotate_error_data.
        let mut wire = serde_json::json!({
            "code": err.code,
            "message": err.next_step,
            "diagnostic": {
                "trajectory": {
                    "interpolation_interval_ms": 64,
                    "samples_planned": 4,
                    "moves_inserted": 1,
                    "elapsed_ms": 80,
                    "release_inserted": true
                },
                "release_error": null,
                "original_diagnostic": diag
            }
        });
        assert_eq!(rwi_core::fault_class::annotate_error_data(&mut wire), None);
        let serialized = wire.to_string();
        assert!(!serialized.contains("retry_after_ms"));
        assert!(!serialized.contains("retry with a fresh request_id"));
        assert!(wire.get("classification").is_none());
        assert!(wire["diagnostic"].get("classification").is_none());
        assert_eq!(
            wire["diagnostic"]["original_diagnostic"]["native_input_dispatched"],
            true
        );
        assert_eq!(
            wire["diagnostic"]["original_diagnostic"]["replay_allowed"],
            false
        );
    }

    #[test]
    fn unheld_foreground_drag_runs_slow_anchor_grounding_before_final_foreground_guard() {
        let src = include_str!("drag.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap();
        let guard_point = prod
            .split("fn guard_point(")
            .nth(1)
            .unwrap()
            .split("return Ok(());")
            .next()
            .unwrap();
        let anchor_pos = guard_point
            .find("self.native.drag_anchor_facts(self.target)?")
            .expect("drag_anchor_facts missing");
        let validate_pos = guard_point
            .find("facts.validate(self.expected, self.target, Kind::Drag)?")
            .expect("facts.validate missing");
        let fg_guard_pos = guard_point
            .find("foreground_move::guard(self.native, expected_foreground, point)?")
            .expect("foreground_move::guard missing");
        assert!(
            anchor_pos < validate_pos && validate_pos < fg_guard_pos,
            "unheld drag guard_point must execute drag_anchor_facts + facts.validate BEFORE foreground_move::guard"
        );
    }
}
