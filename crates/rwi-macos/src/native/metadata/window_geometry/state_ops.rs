//! Native macOS `AXMinimized`/maximize/restore window state transitions and
//! bounded convergence polling (`RWI-PROP-20261208-003`, `AUDIT-20261208-002`).
use super::*;
use std::time::{Duration, Instant};

const WINDOW_STATE_SETTLE_TIMEOUT_MS: u64 = 600;
const WINDOW_STATE_SETTLE_POLL_MS: u64 = 20;

impl NativeMac {
    fn settle_window_state(
        &self,
        window: &Cf,
        plan: StatePlan,
        target_rect: Option<Rect>,
    ) -> Result<(bool, Option<bool>, Option<Rect>)> {
        let deadline = Instant::now() + Duration::from_millis(WINDOW_STATE_SETTLE_TIMEOUT_MS);
        let mut last_min;
        let mut last_rect;
        loop {
            operation::checkpoint("macos_window_state_settle")?;
            last_min = read_ax_minimized(window).ok();
            last_rect = ax_rect(window).ok();
            if state_transition_settled(plan, last_min, last_rect, target_rect) {
                return Ok((true, last_min, last_rect));
            }
            if Instant::now() >= deadline {
                return Ok((false, last_min, last_rect));
            }
            std::thread::sleep(Duration::from_millis(WINDOW_STATE_SETTLE_POLL_MS));
        }
    }

    pub(crate) fn apply_window_state(&self, state: WindowStateAction) -> Result<Value> {
        self.authorize_geometry_mutation(None)?;
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 1.0);
        }
        let window = self.resolve_exact_ax_window(&application)?;
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(window.0, 1.0);
        }
        let was_minimized = read_ax_minimized(&window)?;
        let all_displays = displays()?;
        let current_rect = if was_minimized {
            ax_rect(&window).ok()
        } else {
            let record = self.window_record()?;
            self.require_process_not_excluded(record.owner_name.as_deref())?;
            if !ax_rect(&window)?.same(record.rect) {
                return Err(fault(
                    "window_binding_ambiguous",
                    "Resolved AX window bounds do not match pinned CGWindowID.",
                ));
            }
            Some(record.rect)
        };
        let display_and_work = current_rect
            .and_then(|r| display_for_window(&all_displays, r))
            .map(|d| Ok::<_, rwi_core::Fault>((d, work_area_for_display(d)?)))
            .transpose()?;
        // Unconditional authorized_display check (`RWI-TICKET-20261208-009`):
        // minimized/offscreen/rotated windows with display==None fail closed when restricted.
        self.check_authorized_display(display_and_work.as_ref().map(|(d, _)| *d))?;
        let was_maximized = !was_minimized
            && current_rect
                .zip(display_and_work.as_ref().map(|(_, w)| *w))
                .is_some_and(|(r, work)| rect_matches_work_area(r, work));
        let saved_bounds = self
            .window_geometry
            .lock()
            .ok()
            .and_then(|s| s.pre_maximize_rect);
        let plan = plan_window_state(state, was_minimized, was_maximized, saved_bounds.is_some())?;

        match plan {
            StatePlan::AlreadySatisfied(flag) => {
                let mut reply = json!({
                    "window": self.window_name(),
                    "pid": self.pid,
                    "requested": state.as_str(),
                    "native_api": "AXMinimized",
                    "coordinate_space": "macos_desktop_points",
                    "dispatched": false,
                    "settled": true,
                    "was_minimized": was_minimized,
                    "was_maximized": was_maximized,
                    "minimized_after": was_minimized,
                    "maximized_after": was_maximized,
                    "observed_rectangle": current_rect.map(rect_json),
                    "input_sent": false,
                    "activated": false,
                    "goal_verified": false
                });
                reply[flag] = json!(true);
                Ok(reply)
            }
            StatePlan::DispatchMinimize => {
                if !window.attribute_settable("AXMinimized")? {
                    return Err(fault(
                        "window_state_unsupported",
                        "Pinned window does not allow native AXMinimized writes.",
                    ));
                }
                self.verify_live_session_and_process()?;
                self.dispatches
                    .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                set_ax_minimized(&window, true)?;
                let (settled, min_after, after) = self.settle_window_state(&window, plan, None)?;
                Ok(json!({
                    "window": self.window_name(),
                    "pid": self.pid,
                    "requested": "minimize",
                    "native_api": "AXMinimized",
                    "coordinate_space": "macos_desktop_points",
                    "dispatched": true,
                    "settled": settled,
                    "was_minimized": false,
                    "was_maximized": was_maximized,
                    "minimized_after": min_after,
                    "maximized_after": false,
                    "before": current_rect.map(rect_json),
                    "after": after.map(rect_json),
                    "observed_rectangle": after.map(rect_json),
                    "input_sent": false,
                    "activated": false,
                    "goal_verified": false
                }))
            }
            StatePlan::DispatchRestoreMinimized => {
                if !window.attribute_settable("AXMinimized")? {
                    return Err(fault(
                        "window_state_unsupported",
                        "Pinned window does not allow clearing AXMinimized.",
                    ));
                }
                self.verify_live_session_and_process()?;
                self.dispatches
                    .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                set_ax_minimized(&window, false)?;
                let (settled, min_after, after) = self.settle_window_state(&window, plan, None)?;
                Ok(json!({
                    "window": self.window_name(),
                    "pid": self.pid,
                    "requested": "restore",
                    "native_api": "AXMinimized",
                    "coordinate_space": "macos_desktop_points",
                    "dispatched": true,
                    "settled": settled,
                    "was_minimized": true,
                    "was_maximized": false,
                    "minimized_after": min_after,
                    "maximized_after": false,
                    "after": after.map(rect_json),
                    "observed_rectangle": after.map(rect_json),
                    "input_sent": false,
                    "activated": false,
                    "goal_verified": false
                }))
            }
            StatePlan::DispatchMaximize => {
                let expected = current_rect.ok_or_else(|| {
                    fault(
                        "window_not_visible",
                        "Target window bounds could not be confirmed before maximize.",
                    )
                })?;
                let (display, work_area) = display_and_work.ok_or_else(|| {
                    fault(
                        "display_not_found",
                        "Pinned window does not intersect an unrotated active display.",
                    )
                })?;
                if !window.attribute_settable("AXPosition")?
                    || !window.attribute_settable("AXSize")?
                {
                    return Err(fault(
                        "window_not_resizable",
                        "Pinned window does not allow native AXPosition/AXSize writes for maximize.",
                    ));
                }
                self.verify_live_session_and_process()?;
                self.dispatches
                    .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                set_ax_point(&window, CGPoint::new(work_area.x, work_area.y))?;
                set_ax_size(&window, CGSize::new(work_area.w, work_area.h))?;
                // Commit pre-maximize bounds ONLY after both AXPosition and AXSize succeed.
                if let Ok(mut guard) = self.window_geometry.lock() {
                    guard.pre_maximize_rect = Some(expected);
                }
                let (settled, min_after, after) =
                    self.settle_window_state(&window, plan, Some(work_area))?;
                let max_after = after.map(|r| rect_matches_work_area(r, work_area));
                Ok(json!({
                    "window": self.window_name(),
                    "pid": self.pid,
                    "requested": "maximize",
                    "native_api": "AXPosition+AXSize",
                    "coordinate_space": "macos_desktop_points",
                    "display_id": display.id,
                    "work_area": rect_json(work_area),
                    "dispatched": true,
                    "settled": settled,
                    "was_minimized": false,
                    "was_maximized": false,
                    "minimized_after": min_after,
                    "maximized_after": max_after,
                    "before": rect_json(expected),
                    "after": after.map(rect_json),
                    "observed_rectangle": after.map(rect_json),
                    "input_sent": false,
                    "activated": false,
                    "goal_verified": false
                }))
            }
            StatePlan::DispatchRestoreMaximized => {
                let prev = saved_bounds.ok_or_else(|| {
                    fault(
                        "restore_bounds_unavailable",
                        "Saved pre-maximize bounds are unavailable.",
                    )
                })?;
                if !window.attribute_settable("AXPosition")?
                    || !window.attribute_settable("AXSize")?
                {
                    return Err(fault(
                        "window_not_resizable",
                        "Pinned window does not allow restoring saved AXPosition/AXSize.",
                    ));
                }
                self.verify_live_session_and_process()?;
                self.dispatches
                    .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                set_ax_point(&window, CGPoint::new(prev.x, prev.y))?;
                set_ax_size(&window, CGSize::new(prev.w, prev.h))?;
                // Clear pre-maximize bounds ONLY after both AXPosition and AXSize succeed.
                if let Ok(mut guard) = self.window_geometry.lock() {
                    guard.pre_maximize_rect = None;
                }
                let (settled, min_after, after) =
                    self.settle_window_state(&window, plan, Some(prev))?;
                let work_area = display_and_work.as_ref().map(|(_, w)| *w);
                let max_after = after
                    .zip(work_area)
                    .map(|(r, w)| rect_matches_work_area(r, w));
                Ok(json!({
                    "window": self.window_name(),
                    "pid": self.pid,
                    "requested": "restore",
                    "native_api": "AXPosition+AXSize",
                    "coordinate_space": "macos_desktop_points",
                    "dispatched": true,
                    "settled": settled,
                    "was_minimized": false,
                    "was_maximized": true,
                    "minimized_after": min_after,
                    "maximized_after": max_after,
                    "restored_from_maximize": settled,
                    "before": current_rect.map(rect_json),
                    "after": after.map(rect_json),
                    "observed_rectangle": after.map(rect_json),
                    "input_sent": false,
                    "activated": false,
                    "goal_verified": false
                }))
            }
        }
    }
}
