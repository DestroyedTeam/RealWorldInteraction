//! Native sink for one bounded left-button trajectory. No shell or UIA mutation.
use super::*;
use rwi_core::input_trajectory::TrajectorySink;

/// Cumulative operation-local timings, including failed guards. No provider data.
#[derive(Default, serde::Serialize)]
pub(crate) struct GuardTiming {
    document: Timing,
    exact_scope: Timing,
    native_state: Timing,
}
#[derive(Default, serde::Serialize)]
struct Timing {
    calls: u64,
    total_us: u64,
    max_us: u64,
}
impl Timing {
    fn record(&mut self, start: Instant) {
        let elapsed = start.elapsed().as_micros().min(u64::MAX as u128) as u64;
        self.calls += 1;
        self.total_us = self.total_us.saturating_add(elapsed);
        self.max_us = self.max_us.max(elapsed);
    }
}
struct TimedGuard<'s, 'a>(&'s mut NativeSink<'a>);
impl GuardPhases for TimedGuard<'_, '_> {
    fn document_precondition(&mut self) -> Result<()> {
        let start = Instant::now();
        let result = self.0.document_precondition();
        self.0.counters.drag_guard_phases.document.record(start);
        result
    }
    fn exact_input_scope(&mut self) -> Result<()> {
        let start = Instant::now();
        let result = self.0.exact_input_scope();
        self.0.counters.drag_guard_phases.exact_scope.record(start);
        result
    }
    fn final_native_state(&mut self) -> Result<()> {
        let start = Instant::now();
        let result = self.0.final_native_state();
        self.0.counters.drag_guard_phases.native_state.record(start);
        result
    }
}

impl TrajectorySink for NativeSink<'_> {
    fn sample_interval_ms(&self) -> u64 {
        rwi_core::input_trajectory::NATIVE_SAMPLE_INTERVAL_MS
    }
    fn now_ms(&self) -> u64 {
        self.trajectory_clock.elapsed().as_millis() as u64
    }
    fn sleep_ms(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn validate_point(&mut self, point: [f64; 2]) -> Result<()> {
        move_to(point)?;
        let r = self
            .window
            .dwm_visible_frame
            .or(self.window.rectangle)
            .ok_or_else(|| {
                fault(
                    "drag_bounds_unknown",
                    "Native fixed-window bounds are required before dragging.",
                )
            })?;
        if point[0] < f64::from(r.x)
            || point[1] < f64::from(r.y)
            || point[0] >= f64::from(r.x) + f64::from(r.width)
            || point[1] >= f64::from(r.y) + f64::from(r.height)
        {
            return Err(fault(
                "drag_outside_window",
                "All samples must stay in the same observed fixed-geometry native window; no input.",
            ));
        }
        Ok(())
    }
    fn guard_point(&mut self, point: [f64; 2], owned_left: bool) -> Result<()> {
        self.current_point = point;
        self.owned_left = owned_left;
        self.scope.set_point(point);
        input_plan::guard_before_batch(&mut TimedGuard(self))
    }
    fn press_left(&mut self, point: [f64; 2]) -> Result<()> {
        self.send_drag_events(
            &[move_to(point)?, mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0)],
            true,
        )?;
        self.feedback.show(self.window, point, true);
        Ok(())
    }
    fn move_held(&mut self, point: [f64; 2]) -> Result<()> {
        let mut event = move_to(point)?;
        unsafe {
            event.Anonymous.mi.dwFlags |= MOUSEEVENTF_MOVE_NOCOALESCE;
        }
        self.send_drag_events(&[event], false)?;
        self.feedback.show(self.window, point, true);
        Ok(())
    }
    fn release_left(&mut self) -> Result<()> {
        // Deliberately no cancellation/focus guard and no down/move retry here.
        // A provider stall before this return still retains the operation fence.
        if !crate::window_ready_policy::should_release_drag_left(self.left_press_dispatched) {
            self.owned_left = false;
            return Ok(());
        }
        self.left_press_dispatched = false;
        self.counters.release_cleanup_calls += 1;
        unsafe { SetLastError(WIN32_ERROR(0)) };
        let inserted = unsafe {
            SendInput(
                &[mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0)],
                size_of::<INPUT>() as i32,
            )
        };
        let win32_error = if inserted != 1 {
            unsafe { GetLastError().0 }
        } else {
            0
        };
        self.counters.release_events_inserted += u64::from(inserted);
        self.owned_left = false;
        if inserted == 1 {
            self.feedback.show(self.window, self.current_point, false);
            Ok(())
        } else {
            Err(crate::window_ready_policy::drag_release_fault(win32_error))
        }
    }
}

impl NativeSink<'_> {
    fn send_drag_events(&mut self, events: &[INPUT], marks_left_press: bool) -> Result<()> {
        checkpoint("before_drag_sendinput")?;
        let call = native_call("sendinput_trajectory_sample")?;
        self.counters.sendinput_calls += 1;
        unsafe { SetLastError(WIN32_ERROR(0)) };
        let inserted = unsafe { SendInput(events, size_of::<INPUT>() as i32) };
        let win32_error = if inserted != events.len() as u32 {
            unsafe { GetLastError().0 }
        } else {
            0
        };
        self.counters.events_inserted += u64::from(inserted);
        if marks_left_press && inserted > 0 {
            self.left_press_dispatched = true;
        }
        drop(call);
        self.first_batch = false;
        if inserted == events.len() as u32 {
            Ok(())
        } else {
            Err(crate::window_ready_policy::sendinput_partial_fault(
                "Trajectory SendInput",
                inserted,
                events.len(),
                0,
                0,
                win32_error,
                None,
            ))
        }
    }
}
