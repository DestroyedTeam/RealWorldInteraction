//! Native Windows window resize (`SetWindowPos`) and state transitions
//! (`ShowWindowAsync`) for `RWI-PROP-20261208-003`.
//!
//! Safety invariants:
//! - Requires input-authorized desktop policy or valid non-expired input grant
//!   allowing the exact bound window, plus UIPI compatibility and 0-WeChat guard.
//! - `resize_window` validates PMv2 physical work-area bounds and uses
//!   `SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE` (never steals focus).
//! - `set_window_state` allows explicit `restore` on minimized windows, dispatches
//!   at most one `ShowWindowAsync` call, increments `window_geometry_ops` BEFORE
//!   Win32 dispatch so `Engine` records `dispatched_before_failure` honestly, and
//!   returns bounded read-only post-transition observation (`goal_verified: false`).
use super::*;
use crate::window_geometry_policy::{
    ShowWindowAction, StateDisposition, plan_window_state, select_owning_display,
    state_transition_settled, validate_resize_window_state, validate_resize_within_bounds,
};
use rwi_core::{WindowSize, WindowStateAction, operation::native_call};
use rwi_imaging::Rect;
use std::mem::size_of;
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow},
    UI::WindowsAndMessaging::{
        IsZoomed, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER,
        SetWindowPos, ShowWindowAsync,
    },
};

const WINDOW_STATE_SETTLE_TIMEOUT_MS: u64 = 600;
const WINDOW_STATE_SETTLE_POLL_MS: u64 = 20;

fn wide_device_name(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn monitor_bounds_for_window(target: HWND, window_rect: Rect) -> Result<(Rect, Rect, String)> {
    let hmon = unsafe { MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST) };
    if !hmon.is_invalid() {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo) }.as_bool()
            && let Some(monitor_rect) = desktop::rect(info.monitorInfo.rcMonitor)
        {
            let work_area = desktop::rect(info.monitorInfo.rcWork).unwrap_or(monitor_rect);
            return Ok((work_area, monitor_rect, wide_device_name(&info.szDevice)));
        }
    }
    let displays = desktop::displays()?;
    let rects: Vec<Rect> = displays.iter().map(|d| d.physical_rect).collect();
    let idx = select_owning_display(&rects, window_rect).ok_or_else(|| {
        fault(
            "display_not_found",
            "Pinned window does not intersect an active Windows display; nothing was resized.",
        )
    })?;
    let chosen = &displays[idx];
    Ok((
        chosen.physical_rect,
        chosen.physical_rect,
        chosen.device.clone(),
    ))
}

impl NativeWindows {
    fn authorize_window_geometry(
        &self,
        initial: &WindowRecord,
    ) -> Result<(WindowRecord, desktop::integrity::PinnedProcessHandle)> {
        let desktop_authorized = self.desktop_policy.as_ref().is_some_and(|p| p.input);
        if !desktop_authorized {
            let grant = self.input_grant.as_ref().ok_or_else(|| {
                fault(
                    "input_not_enabled",
                    "Resizing or changing window state requires an input-authorized desktop policy or fresh input grant.",
                )
            })?;
            grant.validate(&self.identity, input::now_ms())?;
            if self.grant_deadline.is_none_or(|d| Instant::now() >= d) {
                return Err(fault(
                    "input_grant_expired",
                    "Allocated monotonic deadline passed; obtain a fresh input grant.",
                ));
            }
            if !grant.allows(initial) {
                return Err(fault(
                    "input_window_not_allocated",
                    "Only the granted root and native-owned dialogs may change window geometry.",
                ));
            }
        }
        if initial
            .owner_name
            .as_deref()
            .is_some_and(crate::uia_semantics::is_excluded_wechat_process)
        {
            return Err(fault(
                "target_excluded",
                "Window belongs to an excluded process; refusing window geometry mutation.",
            ));
        }
        // Pin the kernel process handle BEFORE full epoch re-attestation and UIPI
        // checks so PID reuse cannot occur between inspection and Win32 dispatch.
        let Some((image_path, pinned)) =
            desktop::integrity::pinned_process_image_path_for_pid(initial.pid)
        else {
            return Err(fault(
                "target_identity_unavailable",
                "Could not attest target process image path; refusing window geometry mutation.",
            ));
        };
        if crate::uia_semantics::is_excluded_wechat_process(&image_path) {
            return Err(fault(
                "target_excluded",
                "Window belongs to an excluded process; refusing window geometry mutation.",
            ));
        }
        let attested = self.current()?;
        if attested.pid != initial.pid
            || attested.process_created != initial.process_created
            || attested.native_epoch != initial.native_epoch
            || attested.class != initial.class
        {
            return Err(fault(
                "window_epoch_changed",
                "Target HWND/PID/birth/class epoch changed after process pinning; reobserve.",
            ));
        }
        if !desktop_authorized
            && let Some(grant) = &self.input_grant
            && !grant.allows(&attested)
        {
            return Err(fault(
                "input_window_not_allocated",
                "Pinned window no longer satisfies input grant scope.",
            ));
        }
        desktop::integrity::require_uipi_compatible(attested.pid)?;
        Ok((attested, pinned))
    }

    pub(super) fn resize_window_impl(&mut self, size: WindowSize) -> Result<Value> {
        size.validate()?;
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let initial = self.current()?;
        let (selected, _pinned_process) = self.authorize_window_geometry(&initial)?;
        let target_hwnd = hwnd(&selected.window)?;
        let maximized = unsafe { IsZoomed(target_hwnd) }.as_bool();
        validate_resize_window_state(
            selected.visible,
            selected.cloaked,
            selected.minimized,
            maximized,
        )?;
        let before_rect = selected.rectangle.ok_or_else(|| {
            fault(
                "window_geometry_unavailable",
                "Outer Win32 window bounds are unavailable.",
            )
        })?;
        let (work_area, monitor_rect, display_device) =
            monitor_bounds_for_window(target_hwnd, before_rect)?;
        validate_resize_within_bounds(size, work_area, monitor_rect)?;
        let width = i32::try_from(size.width)
            .map_err(|_| fault("invalid_window_size", "Window width overflowed i32."))?;
        let height = i32::try_from(size.height)
            .map_err(|_| fault("invalid_window_size", "Window height overflowed i32."))?;
        checkpoint("windows_resize_window_dispatch")?;
        let _call = native_call("windows_set_window_pos_resize")?;
        self.input_counters.window_geometry_ops += 1;
        desktop::api("window_resize_failed", unsafe {
            SetWindowPos(
                target_hwnd,
                None,
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        })?;
        let after = desktop::record(target_hwnd, 0).ok();
        let after_rect = after.as_ref().and_then(|r| r.rectangle);
        let after_visible = after.as_ref().and_then(|r| r.dwm_visible_frame);
        let foreground_after = after.as_ref().map(|r| r.foreground);
        Ok(json!({
            "window": selected.window,
            "native_api": "SetWindowPos",
            "route": "win32_SetWindowPos_SWP_NOMOVE_SWP_NOZORDER_SWP_NOACTIVATE",
            "coordinate_space": "device_physical_pixels_pmv2",
            "unit_note": "Windows PMv2 physical pixels matching discover/observe/GetWindowRect (not logical DIPs).",
            "requested": size,
            "before": before_rect,
            "after": after_rect,
            "observed_rectangle": after_rect,
            "observed_visible_frame": after_visible,
            "display_device": display_device,
            "work_area": work_area,
            "input_sent": false,
            "activated": false,
            "foreground_before": selected.foreground,
            "foreground_after": foreground_after,
            "goal_verified": false,
        }))
    }

    pub(super) fn set_window_state_impl(&mut self, state: WindowStateAction) -> Result<Value> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let initial = self.current()?;
        let (selected, _pinned_process) = self.authorize_window_geometry(&initial)?;
        let target_hwnd = hwnd(&selected.window)?;
        let before_foreground = selected.foreground;
        let was_minimized = selected.minimized;
        let was_maximized = unsafe { IsZoomed(target_hwnd) }.as_bool();
        let show_action = match plan_window_state(
            state,
            selected.visible,
            selected.cloaked,
            was_minimized,
            was_maximized,
        )? {
            StateDisposition::AlreadySatisfied(flag) => {
                let mut payload = json!({
                    "window": selected.window,
                    "requested": state.as_str(),
                    "native_api": "ShowWindowAsync",
                    "dispatched": false,
                    "was_minimized": was_minimized,
                    "was_maximized": was_maximized,
                    "minimized_after": was_minimized,
                    "maximized_after": was_maximized,
                    "observed_rectangle": selected.rectangle,
                    "input_sent": false,
                    "activated": false,
                    "foreground_before": before_foreground,
                    "foreground_after": before_foreground,
                    "goal_verified": false,
                });
                payload[flag] = json!(true);
                return Ok(payload);
            }
            StateDisposition::Dispatch(action) => action,
        };
        let (cmd, cmd_name) = match show_action {
            ShowWindowAction::Minimize => (SW_MINIMIZE, "SW_MINIMIZE"),
            ShowWindowAction::Maximize => (SW_MAXIMIZE, "SW_MAXIMIZE"),
            ShowWindowAction::Restore => (SW_RESTORE, "SW_RESTORE"),
        };
        checkpoint("windows_set_window_state_dispatch")?;
        let _call = native_call("ShowWindowAsync_window_state")?;
        self.input_counters.window_geometry_ops += 1;
        let started = unsafe { ShowWindowAsync(target_hwnd, cmd) }.as_bool();
        if !started {
            return Err(fault(
                "window_state_failed",
                "Native ShowWindowAsync returned FALSE; window state transition was not queued.",
            ));
        }
        let settle_start = Instant::now();
        let mut settled = false;
        while settle_start.elapsed() < Duration::from_millis(WINDOW_STATE_SETTLE_TIMEOUT_MS) {
            checkpoint("windows_window_state_settle")?;
            let Ok(live) = self.current() else {
                break;
            };
            let max_now = unsafe { IsZoomed(target_hwnd) }.as_bool();
            if state_transition_settled(
                state,
                live.minimized,
                max_now,
                selected.rectangle,
                live.rectangle,
            ) {
                settled = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(WINDOW_STATE_SETTLE_POLL_MS));
        }
        let after = self.current().ok();
        let after_rect = after.as_ref().and_then(|r| r.rectangle);
        let minimized_after = after.as_ref().map(|r| r.minimized);
        let maximized_after = after
            .as_ref()
            .map(|_| unsafe { IsZoomed(target_hwnd) }.as_bool());
        let foreground_after = after.as_ref().map(|r| r.foreground);
        Ok(json!({
            "window": selected.window,
            "requested": state.as_str(),
            "native_api": "ShowWindowAsync",
            "show_cmd": cmd_name,
            "dispatched": true,
            "settled": settled,
            "was_minimized": was_minimized,
            "was_maximized": was_maximized,
            "minimized_after": minimized_after,
            "maximized_after": maximized_after,
            "before": selected.rectangle,
            "after": after_rect,
            "observed_rectangle": after_rect,
            "input_sent": false,
            "activated": Value::Null,
            "foreground_before": before_foreground,
            "foreground_after": foreground_after,
            "activation_note": "ShowWindowAsync may change OS foreground; foreground_before/foreground_after are sampled observations, not causal activation proof.",
            "goal_verified": false,
        }))
    }
}
