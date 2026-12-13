//! Native Windows window resize (`SetWindowPos` with `SWP_ASYNCWINDOWPOS`) and
//! state transitions (`ShowWindowAsync`) for `RWI-PROP-20261208-003` &
//! `AUDIT-20261208-002` C1.
//!
//! Safety invariants:
//! - Requires input-authorized desktop policy or valid non-expired input grant
//!   allowing the exact bound window, fail-closed UIPI compatibility (rejecting
//!   both proven blocks and unknown probes), and fail-closed 0-WeChat / UWP
//!   `ApplicationFrameHost.exe` CoreWindow attestation.
//! - Pins kernel process handles (`PinnedProcessHandle`) before full epoch
//!   re-attestation and UIPI checks, verifying host birth and hosted UWP
//!   `CoreWindow` `(hwnd, pid, birth, image_path, aumid)` immediately before
//!   Win32 dispatch (including before `already_*` state short-circuits).
//! - `resize_window` re-validates live owning display/work-area bounds right
//!   before dispatch and uses `SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS`
//!   plus bounded read-only geometry settle polling so a hung target GUI thread
//!   can never block `rwi-agent` indefinitely.
//! - `set_window_state` allows explicit `restore` on minimized windows, dispatches
//!   at most one `ShowWindowAsync` call, increments `window_geometry_ops` BEFORE
//!   Win32 dispatch so `Engine` records `dispatched_before_failure` honestly, and
//!   returns bounded read-only post-transition observation (`goal_verified: false`).
use super::*;
use crate::window_geometry_policy::{
    ShowWindowAction, StateDisposition, UwpCoreWindowAttestation, WindowEpochSnapshot,
    is_application_frame_host_path, plan_window_state, resize_transition_settled,
    select_owning_display, state_transition_settled, validate_resize_monitor_freshness,
    validate_resize_window_state, validate_resize_within_bounds, validate_uipi_facts,
    validate_window_process_identity, verify_uwp_core_window_match, verify_window_epoch_match,
};
use rwi_core::{WindowSize, WindowStateAction, operation::native_call};
use rwi_imaging::Rect;
use std::mem::size_of;
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFOEXW, MonitorFromWindow},
    UI::WindowsAndMessaging::{
        IsHungAppWindow, IsZoomed, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_ASYNCWINDOWPOS,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, ShowWindowAsync,
    },
};

pub(super) const WINDOW_GEOMETRY_SETTLE_TIMEOUT_MS: u64 = 600;
pub(super) const WINDOW_GEOMETRY_SETTLE_POLL_MS: u64 = 20;

struct PinnedWindowProcesses {
    _host: desktop::integrity::PinnedProcessHandle,
    host_birth: u64,
    _hosted_uwp: Option<desktop::integrity::PinnedProcessHandle>,
    uwp_attestation: Option<UwpCoreWindowAttestation>,
}

fn window_epoch(record: &WindowRecord) -> WindowEpochSnapshot<'_> {
    WindowEpochSnapshot {
        window: &record.window,
        pid: record.pid,
        process_created: record.process_created,
        native_epoch: record.native_epoch.as_deref(),
        class: &record.class,
    }
}

fn probe_live_uwp_core_window(
    target_hwnd: HWND,
    host_pid: u32,
) -> Option<(
    UwpCoreWindowAttestation,
    desktop::integrity::PinnedProcessHandle,
)> {
    let (core_hwnd, core_pid) =
        crate::app_icon::resolve_hosted_uwp_core_window_for_hwnd(target_hwnd.0 as isize, host_pid)
            .filter(|&(_, cpid)| cpid != host_pid)?;
    let (image_path, pinned) = desktop::integrity::pinned_process_image_path_for_pid(core_pid)?;
    let core_birth = pinned.process_created()?;
    let aumid = crate::app_icon::process_aumid_for_pid(core_pid);
    Some((
        UwpCoreWindowAttestation {
            core_hwnd,
            core_pid,
            core_birth,
            image_path,
            aumid,
        },
        pinned,
    ))
}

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
        target_hwnd: HWND,
    ) -> Result<(WindowRecord, PinnedWindowProcesses)> {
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
        // Pin host kernel process handle BEFORE full epoch re-attestation and UIPI
        // checks so PID reuse cannot occur between inspection and Win32 dispatch.
        let host = desktop::integrity::pinned_process_image_path_for_pid(initial.pid);
        let Some((host_image_path, host_pinned)) = host else {
            validate_window_process_identity(initial.owner_name.as_deref(), None, None, None)?;
            return Err(fault(
                "target_identity_unavailable",
                "Could not attest target process image path; refusing window geometry mutation.",
            ));
        };
        let Some(host_birth) = host_pinned.process_created() else {
            return Err(fault(
                "target_identity_unavailable",
                "Could not attest target process creation timestamp; refusing window geometry mutation.",
            ));
        };
        let (uwp_attestation, hosted_uwp_pinned) =
            if is_application_frame_host_path(&host_image_path) {
                match probe_live_uwp_core_window(target_hwnd, initial.pid) {
                    Some((att, pinned)) => (Some(att), Some(pinned)),
                    None => (None, None),
                }
            } else {
                (None, None)
            };
        validate_window_process_identity(
            initial.owner_name.as_deref(),
            Some(&host_image_path),
            uwp_attestation.as_ref().map(|u| u.image_path.as_str()),
            uwp_attestation.as_ref().and_then(|u| u.aumid.as_deref()),
        )?;
        let attested = self.current()?;
        verify_window_epoch_match(
            &window_epoch(initial),
            &window_epoch(&attested),
            Some(host_birth),
        )?;
        if let Some(ref expected_uwp) = uwp_attestation {
            let live_uwp =
                probe_live_uwp_core_window(target_hwnd, attested.pid).map(|(att, _)| att);
            verify_uwp_core_window_match(expected_uwp, live_uwp.as_ref())?;
        }
        validate_window_process_identity(
            attested.owner_name.as_deref(),
            Some(&host_image_path),
            uwp_attestation.as_ref().map(|u| u.image_path.as_str()),
            uwp_attestation.as_ref().and_then(|u| u.aumid.as_deref()),
        )?;
        if !desktop_authorized
            && let Some(grant) = &self.input_grant
            && !grant.allows(&attested)
        {
            return Err(fault(
                "input_window_not_allocated",
                "Pinned window no longer satisfies input grant scope.",
            ));
        }
        let host_uipi = desktop::integrity::require_uipi_compatible(attested.pid)?;
        validate_uipi_facts(host_uipi.uipi_blocked, host_uipi.probe_error.as_deref())?;
        if let Some(ref uwp) = uwp_attestation {
            let core_uipi = desktop::integrity::require_uipi_compatible(uwp.core_pid)?;
            validate_uipi_facts(core_uipi.uipi_blocked, core_uipi.probe_error.as_deref())?;
        }
        Ok((
            attested,
            PinnedWindowProcesses {
                _host: host_pinned,
                host_birth,
                _hosted_uwp: hosted_uwp_pinned,
                uwp_attestation,
            },
        ))
    }

    /// Final pre-dispatch HWND/PID/birth/epoch/class + hosted UWP CoreWindow +
    /// hung-window guard called immediately before `SetWindowPos` / `ShowWindowAsync`
    /// (and before `already_*` state short-circuits) to minimize TOCTOU and reject
    /// unresponsive GUI threads up front.
    fn verify_dispatch_epoch(
        &self,
        expected: &WindowRecord,
        pinned: &PinnedWindowProcesses,
        target_hwnd: HWND,
    ) -> Result<WindowRecord> {
        let fresh = self.current()?;
        verify_window_epoch_match(
            &window_epoch(expected),
            &window_epoch(&fresh),
            Some(pinned.host_birth),
        )?;
        if let Some(ref expected_uwp) = pinned.uwp_attestation {
            let live_uwp = probe_live_uwp_core_window(target_hwnd, fresh.pid).map(|(att, _)| att);
            verify_uwp_core_window_match(expected_uwp, live_uwp.as_ref())?;
        }
        if unsafe { IsHungAppWindow(target_hwnd) }.as_bool() {
            return Err(fault(
                "window_unresponsive",
                "Target window is marked hung/unresponsive by Windows; refusing window geometry mutation.",
            ));
        }
        Ok(fresh)
    }

    pub(super) fn resize_window_impl(&mut self, size: WindowSize) -> Result<Value> {
        size.validate()?;
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let initial = self.current()?;
        let target_hwnd = hwnd(&initial.window)?;
        let (selected, pinned_processes) = self.authorize_window_geometry(&initial, target_hwnd)?;
        let fresh = self.verify_dispatch_epoch(&selected, &pinned_processes, target_hwnd)?;
        validate_resize_window_state(
            fresh.visible,
            fresh.cloaked,
            fresh.minimized,
            unsafe { IsZoomed(target_hwnd) }.as_bool(),
        )?;
        let initial_rect = fresh.rectangle.ok_or_else(|| {
            fault(
                "window_geometry_unavailable",
                "Outer Win32 window bounds are unavailable.",
            )
        })?;
        let (work_area, monitor_rect, display_device) =
            monitor_bounds_for_window(target_hwnd, initial_rect)?;
        validate_resize_within_bounds(size, work_area, monitor_rect)?;
        let width = i32::try_from(size.width)
            .map_err(|_| fault("invalid_window_size", "Window width overflowed i32."))?;
        let height = i32::try_from(size.height)
            .map_err(|_| fault("invalid_window_size", "Window height overflowed i32."))?;
        // Final pre-dispatch epoch + state + live monitor/work-area freshness re-attestation.
        let pre_dispatch = self.verify_dispatch_epoch(&selected, &pinned_processes, target_hwnd)?;
        validate_resize_window_state(
            pre_dispatch.visible,
            pre_dispatch.cloaked,
            pre_dispatch.minimized,
            unsafe { IsZoomed(target_hwnd) }.as_bool(),
        )?;
        let before_rect = pre_dispatch.rectangle.ok_or_else(|| {
            fault(
                "window_geometry_unavailable",
                "Outer Win32 window bounds are unavailable.",
            )
        })?;
        let (live_work_area, live_monitor_rect, live_device) =
            monitor_bounds_for_window(target_hwnd, before_rect)?;
        validate_resize_monitor_freshness(
            size,
            work_area,
            monitor_rect,
            &display_device,
            live_work_area,
            live_monitor_rect,
            &live_device,
        )?;
        checkpoint("windows_resize_window_dispatch")?;
        {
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
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                )
            })?;
        }
        let settle_start = Instant::now();
        let mut settled = false;
        while settle_start.elapsed() < Duration::from_millis(WINDOW_GEOMETRY_SETTLE_TIMEOUT_MS) {
            checkpoint("windows_resize_window_settle")?;
            let Ok(live) = self.current() else {
                break;
            };
            if verify_window_epoch_match(
                &window_epoch(&selected),
                &window_epoch(&live),
                Some(pinned_processes.host_birth),
            )
            .is_err()
            {
                break;
            }
            if resize_transition_settled(before_rect, live.rectangle, size) {
                settled = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(WINDOW_GEOMETRY_SETTLE_POLL_MS));
        }
        let after = self.current().ok().filter(|r| {
            verify_window_epoch_match(
                &window_epoch(&selected),
                &window_epoch(r),
                Some(pinned_processes.host_birth),
            )
            .is_ok()
        });
        let after_rect = after.as_ref().and_then(|r| r.rectangle);
        let after_visible = after.as_ref().and_then(|r| r.dwm_visible_frame);
        let foreground_after = after.as_ref().map(|r| r.foreground);
        Ok(json!({
            "window": selected.window,
            "native_api": "SetWindowPos",
            "route": "win32_SetWindowPos_SWP_NOMOVE_SWP_NOZORDER_SWP_NOACTIVATE_SWP_ASYNCWINDOWPOS",
            "coordinate_space": "device_physical_pixels_pmv2",
            "unit_note": "Windows PMv2 physical pixels matching discover/observe/GetWindowRect (not logical DIPs).",
            "requested": size,
            "settled": settled,
            "before": before_rect,
            "after": after_rect,
            "observed_rectangle": after_rect,
            "observed_visible_frame": after_visible,
            "display_device": live_device,
            "work_area": live_work_area,
            "input_sent": false,
            "activated": false,
            "foreground_before": pre_dispatch.foreground,
            "foreground_after": foreground_after,
            "goal_verified": false,
        }))
    }

    pub(super) fn set_window_state_impl(&mut self, state: WindowStateAction) -> Result<Value> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let initial = self.current()?;
        let target_hwnd = hwnd(&initial.window)?;
        let (selected, pinned_processes) = self.authorize_window_geometry(&initial, target_hwnd)?;
        // Always attest fresh epoch/UWP/hung state before both already_* short-circuits
        // and ShowWindowAsync dispatch so early returns can never report stale state.
        let fresh = self.verify_dispatch_epoch(&selected, &pinned_processes, target_hwnd)?;
        let fresh_maximized = unsafe { IsZoomed(target_hwnd) }.as_bool();
        let show_action = match plan_window_state(
            state,
            fresh.visible,
            fresh.cloaked,
            fresh.minimized,
            fresh_maximized,
        )? {
            StateDisposition::AlreadySatisfied(flag) => {
                let mut payload = json!({
                    "window": selected.window,
                    "requested": state.as_str(),
                    "native_api": "ShowWindowAsync",
                    "dispatched": false,
                    "was_minimized": fresh.minimized,
                    "was_maximized": fresh_maximized,
                    "minimized_after": fresh.minimized,
                    "maximized_after": fresh_maximized,
                    "observed_rectangle": fresh.rectangle,
                    "input_sent": false,
                    "activated": false,
                    "foreground_before": fresh.foreground,
                    "foreground_after": fresh.foreground,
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
        {
            let _call = native_call("ShowWindowAsync_window_state")?;
            self.input_counters.window_geometry_ops += 1;
            let started = unsafe { ShowWindowAsync(target_hwnd, cmd) }.as_bool();
            if !started {
                return Err(fault(
                    "window_state_failed",
                    "Native ShowWindowAsync returned FALSE; window state transition was not queued.",
                ));
            }
        }
        let settle_start = Instant::now();
        let mut settled = false;
        while settle_start.elapsed() < Duration::from_millis(WINDOW_GEOMETRY_SETTLE_TIMEOUT_MS) {
            checkpoint("windows_window_state_settle")?;
            let Ok(live) = self.current() else {
                break;
            };
            if verify_window_epoch_match(
                &window_epoch(&selected),
                &window_epoch(&live),
                Some(pinned_processes.host_birth),
            )
            .is_err()
            {
                break;
            }
            let max_now = unsafe { IsZoomed(target_hwnd) }.as_bool();
            if state_transition_settled(
                state,
                live.minimized,
                max_now,
                fresh.rectangle,
                live.rectangle,
            ) {
                settled = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(WINDOW_GEOMETRY_SETTLE_POLL_MS));
        }
        let after = self.current().ok().filter(|r| {
            verify_window_epoch_match(
                &window_epoch(&selected),
                &window_epoch(r),
                Some(pinned_processes.host_birth),
            )
            .is_ok()
        });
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
            "was_minimized": fresh.minimized,
            "was_maximized": fresh_maximized,
            "minimized_after": minimized_after,
            "maximized_after": maximized_after,
            "before": fresh.rectangle,
            "after": after_rect,
            "observed_rectangle": after_rect,
            "input_sent": false,
            "activated": Value::Null,
            "foreground_before": fresh.foreground,
            "foreground_after": foreground_after,
            "activation_note": "ShowWindowAsync may change OS foreground; foreground_before/foreground_after are sampled observations, not causal activation proof.",
            "goal_verified": false,
        }))
    }
}
