//! Paired cross-window trajectory drag (`computer.drag_between`) via grounded
//! virtual-desktop `SendInput` with endpoint identity, UIPI, hit-test and
//! guaranteed `MOUSEEVENTF_LEFTUP` release cleanup.
use super::*;
use rwi_core::{
    drag_between::{Endpoint, Pair, Surface},
    input_trajectory::TrajectorySink,
    operation::native_call,
};
use std::mem::size_of;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE_NOCOALESCE, SendInput,
};

impl NativeWindows {
    pub(super) fn drag_surface_impl(
        &mut self,
        endpoint: &Endpoint,
        initial: bool,
    ) -> Result<Surface> {
        checkpoint("windows_paired_drag_endpoint")?;
        self.check_identity()?;
        if endpoint.identity != self.identity {
            return Err(fault(
                "drag_domain_mismatch",
                "Paired drag endpoint identity does not match this Windows desktop session.",
            ));
        }
        let _dpi = DpiScope::enter()?;
        let grant = self.input_grant.as_ref().ok_or_else(|| {
            fault(
                "input_not_enabled",
                "Paired drag requires input authorization on both source and destination targets.",
            )
        })?;
        let deadline = self.grant_deadline.ok_or_else(|| {
            fault(
                "input_grant_expired",
                "Monotonic input grant deadline is missing; rebind or reattach target.",
            )
        })?;
        if Instant::now() >= deadline {
            return Err(fault(
                "input_grant_expired",
                "Input grant expired before paired drag completed.",
            ));
        }
        grant.validate(&self.identity, input::now_ms())?;
        let current = self.current()?;
        if !grant.allows(&current) {
            return Err(fault(
                "input_window_not_allocated",
                "Paired drag endpoint is outside its target's allocated window scope.",
            ));
        }
        desktop::integrity::require_uipi_compatible(current.pid)?;
        if endpoint.resolved.scope.window != current.window
            || endpoint.resolved.scope.pid != current.pid
        {
            return Err(fault(
                "input_target_mismatch",
                "Endpoint reference belongs to a different native window.",
            ));
        }
        if !current.visible
            || !current.enabled
            || current.minimized
            || current.cloaked != Some(false)
        {
            return Err(fault(
                "window_not_visible",
                "Paired drag endpoint window must stay visible, enabled, non-minimized and uncloaked.",
            ));
        }
        let native_epoch = current.native_epoch.clone().ok_or_else(|| {
            fault(
                "window_epoch_unknown",
                "Paired drag endpoint native epoch is unavailable.",
            )
        })?;
        let raw_rect = current
            .dwm_visible_frame
            .or(current.rectangle)
            .ok_or_else(|| {
                fault(
                    "drag_bounds_unknown",
                    "Paired drag endpoint requires concrete physical window bounds.",
                )
            })?;
        let displays = desktop::displays()?;
        let target_hwnd = hwnd(&current.window)?;
        let display_rects: Vec<_> = displays.iter().map(|d| d.physical_rect).collect();
        let (_, rect) = crate::capture_policy::resolve_single_monitor_capture_rect(
            raw_rect,
            desktop::is_window_maximized(target_hwnd),
            &display_rects,
        )
        .ok_or_else(|| {
            fault(
                "capture_spanning_or_offscreen_unavailable",
                "Paired drag endpoint must fit one physical monitor.",
            )
        })?;
        let layout = crate::revalidation::layout_fingerprint(&displays, rect, &current)?;
        if layout != endpoint.binding.layout {
            return Err(fault(
                "stale_reference",
                "Paired drag endpoint window moved, resized, or changed DPI since observation.",
            ));
        }
        if initial {
            desktop::activity::ensure_window_responsive_within(
                target_hwnd,
                &current.window,
                Some(deadline),
            )?;
            let scene = self.revalidate(&endpoint.resolved)?;
            if !grounding_matches(&endpoint.binding, &scene, &endpoint.resolved)
                || !scene.mutation_ready
                || scene.blocked != Some(false)
            {
                return Err(fault(
                    "stale_reference",
                    "Fresh paired drag endpoint revalidation failed; no input sent.",
                ));
            }
            if desktop::hit_window(endpoint.resolved.point).as_deref()
                != Some(current.window.as_str())
            {
                return Err(fault(
                    "input_target_occluded",
                    "Paired drag endpoint point is covered by another window on the visible desktop; no input sent.",
                ));
            }
        }
        Ok(Surface {
            identity: self.identity.clone(),
            scope: endpoint.binding.scope.clone(),
            process_start: current.process_created.unwrap_or_default().to_string(),
            native_epoch,
            layout,
            bounds: [
                f64::from(rect.x),
                f64::from(rect.y),
                f64::from(rect.width),
                f64::from(rect.height),
            ],
        })
    }

    pub(super) fn drag_between_impl(
        &mut self,
        pair: &Pair,
        destination: &mut dyn Backend,
    ) -> Result<Option<bool>> {
        let _dpi = DpiScope::enter()?;
        let source_surface = self.drag_surface_impl(&pair.source, true)?;
        let dest_surface = destination.drag_surface(&pair.destination, true)?;
        if source_surface.identity != dest_surface.identity {
            return Err(fault(
                "drag_domain_mismatch",
                "Paired drag source and destination must share the exact Windows desktop identity.",
            ));
        }
        let source_win = self.current()?;
        let fg = desktop::input_foreground(&source_win, self.desktop_policy.is_some())?;
        if fg.anchor.is_none() || fg.anchor != self.foreground_anchor {
            return Err(fault(
                "input_foreground_unproven",
                "Source window must be the verified foreground anchor before starting a paired drag.",
            ));
        }
        input::physical_input_clear(false)?;
        let displays = desktop::displays()?;
        self.input_counters.last_drag = None;

        let mut sink = PairedDragSink {
            source_backend: self,
            dest_backend: destination,
            pair,
            source_surface,
            dest_surface,
            source_win,
            displays,
            clock: Instant::now(),
            current_point: pair.source.resolved.point,
            left_press_dispatched: false,
            feedback: crate::pointer_feedback::Gesture::new(),
        };
        let stats =
            rwi_core::input_trajectory::execute(&pair.path, pair.source.resolved.point, &mut sink)?;
        self.input_counters.last_drag = Some(stats);
        Ok(Some(true))
    }
}

struct PairedDragSink<'a> {
    source_backend: &'a mut NativeWindows,
    dest_backend: &'a mut dyn Backend,
    pair: &'a Pair,
    source_surface: Surface,
    dest_surface: Surface,
    source_win: WindowRecord,
    displays: Vec<desktop::Display>,
    clock: Instant,
    current_point: [f64; 2],
    left_press_dispatched: bool,
    feedback: crate::pointer_feedback::Gesture,
}

impl PairedDragSink<'_> {
    fn send_events(&mut self, events: &[INPUT], marks_left_press: bool) -> Result<()> {
        checkpoint("before_paired_drag_sendinput")?;
        let call = native_call("sendinput_paired_drag_sample")?;
        self.source_backend.input_counters.sendinput_calls += 1;
        unsafe {
            windows::Win32::Foundation::SetLastError(windows::Win32::Foundation::WIN32_ERROR(0));
        }
        let inserted = unsafe { SendInput(events, size_of::<INPUT>() as i32) };
        let win32_error = if inserted != events.len() as u32 {
            unsafe { windows::Win32::Foundation::GetLastError().0 }
        } else {
            0
        };
        self.source_backend.input_counters.events_inserted += u64::from(inserted);
        if marks_left_press && inserted > 0 {
            self.left_press_dispatched = true;
        }
        drop(call);
        if inserted == events.len() as u32 {
            Ok(())
        } else {
            Err(crate::window_ready_policy::sendinput_partial_fault(
                "Paired drag SendInput",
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

impl TrajectorySink for PairedDragSink<'_> {
    fn sample_interval_ms(&self) -> u64 {
        rwi_core::input_trajectory::NATIVE_SAMPLE_INTERVAL_MS
    }
    fn now_ms(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }
    fn sleep_ms(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn validate_point(&mut self, point: [f64; 2]) -> Result<()> {
        input::move_to(point)?;
        Ok(())
    }
    fn guard_point(&mut self, point: [f64; 2], owned_left: bool) -> Result<()> {
        checkpoint("paired_drag_guard")?;
        self.current_point = point;
        input::physical_input_clear(owned_left)?;
        let cur_displays = desktop::displays()?;
        if serde_json::to_value(&cur_displays).ok() != serde_json::to_value(&self.displays).ok() {
            return Err(fault(
                "display_topology_changed",
                "Display geometry changed during paired drag; releasing button.",
            ));
        }
        let s_now = self
            .source_backend
            .drag_surface_impl(&self.pair.source, false)?;
        if s_now != self.source_surface {
            return Err(fault(
                "drag_endpoint_changed",
                "Source window changed geometry or epoch during paired drag.",
            ));
        }
        let d_now = self
            .dest_backend
            .drag_surface(&self.pair.destination, false)?;
        if d_now != self.dest_surface {
            return Err(fault(
                "drag_endpoint_changed",
                "Destination window changed geometry or epoch during paired drag.",
            ));
        }
        if !owned_left
            && desktop::hit_window(point).as_deref()
                != Some(self.source_surface.scope.window.as_str())
        {
            return Err(fault(
                "input_target_occluded",
                "Source start point became occluded before button press.",
            ));
        }
        Ok(())
    }
    fn press_left(&mut self, point: [f64; 2]) -> Result<()> {
        self.send_events(
            &[
                input::move_to(point)?,
                input::mouse(MOUSEEVENTF_LEFTDOWN, 0, 0, 0),
            ],
            true,
        )?;
        self.feedback.show(&self.source_win, point, true);
        Ok(())
    }
    fn move_held(&mut self, point: [f64; 2]) -> Result<()> {
        let mut ev = input::move_to(point)?;
        unsafe {
            ev.Anonymous.mi.dwFlags |= MOUSEEVENTF_MOVE_NOCOALESCE;
        }
        self.send_events(&[ev], false)?;
        self.feedback.show(&self.source_win, point, true);
        Ok(())
    }
    fn release_left(&mut self) -> Result<()> {
        if !crate::window_ready_policy::should_release_drag_left(self.left_press_dispatched) {
            return Ok(());
        }
        self.left_press_dispatched = false;
        self.source_backend.input_counters.release_cleanup_calls += 1;
        unsafe {
            windows::Win32::Foundation::SetLastError(windows::Win32::Foundation::WIN32_ERROR(0));
        }
        let inserted = unsafe {
            SendInput(
                &[input::mouse(MOUSEEVENTF_LEFTUP, 0, 0, 0)],
                size_of::<INPUT>() as i32,
            )
        };
        let win32_error = if inserted != 1 {
            unsafe { windows::Win32::Foundation::GetLastError().0 }
        } else {
            0
        };
        self.source_backend.input_counters.release_events_inserted += u64::from(inserted);
        if inserted == 1 {
            self.feedback
                .show(&self.source_win, self.current_point, false);
            Ok(())
        } else {
            Err(crate::window_ready_policy::drag_release_fault(win32_error))
        }
    }
}
