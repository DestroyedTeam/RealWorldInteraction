//! Explicit foreground escalation (`focus_window`), desktop hotkeys, and
//! non-activating display placement (`move_window`).
//!
//! Background UIA observation, capture, and semantic actions never invoke this
//! module implicitly. Foreground transitions require explicit caller intent,
//! fresh exact foreground identity, UIPI compatibility, and clear physical input.
use super::*;
use rwi_core::{DisplayTarget, ForegroundState, operation::native_call};
use windows::Win32::{
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::WindowsAndMessaging::{
        BringWindowToTop, GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetLastActivePopup,
        GetWindowThreadProcessId, IsWindowVisible, MSG, PM_NOREMOVE, PeekMessageW,
        SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
        SetWindowPos,
    },
};

struct ThreadInputAttach {
    from_tid: u32,
    to_tid: u32,
    attached: bool,
}

impl ThreadInputAttach {
    fn acquire_pair(from_tid: u32, to_tid: u32) -> Self {
        let mut msg = MSG::default();
        let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
        let attached = from_tid != 0
            && to_tid != 0
            && from_tid != to_tid
            && unsafe { AttachThreadInput(from_tid, to_tid, true) }.as_bool();
        Self {
            from_tid,
            to_tid,
            attached,
        }
    }

    fn acquire(other_tid: u32) -> Self {
        let my_tid = unsafe { GetCurrentThreadId() };
        Self::acquire_pair(my_tid, other_tid)
    }
}

impl Drop for ThreadInputAttach {
    fn drop(&mut self) {
        if self.attached
            && !unsafe { AttachThreadInput(self.from_tid, self.to_tid, false) }.as_bool()
        {
            rwi_core::operation::resource_release_uncertain();
        }
    }
}

impl NativeWindows {
    pub(super) fn focus_window_impl(
        &mut self,
        reference: &Resolved,
        expected: &ForegroundState,
    ) -> Result<Value> {
        expected.validate()?;
        let authorized =
            self.desktop_policy.as_ref().is_some_and(|p| p.input) || self.input_grant.is_some();
        if !authorized || !reference.placement_only || reference.scope.element.is_some() {
            return Err(fault(
                "foreground_scope_unavailable",
                "Explicit foreground requires an input-authorized exact window-level reference.",
            ));
        }
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let selected = self.current()?;
        if reference.scope.pid != selected.pid || reference.scope.window != selected.window {
            return Err(fault(
                "foreground_scope_unavailable",
                "Reference belongs to another native window; reobserve this exact window.",
            ));
        }
        if !selected.visible || selected.minimized || selected.cloaked != Some(false) {
            return Err(fault(
                "window_not_visible",
                "Target window is hidden, minimized, or cloaked; explicit foreground never restores or unhides silently.",
            ));
        }
        desktop::integrity::require_uipi_compatible(selected.pid)?;
        input::physical_input_clear(false)?;
        let before = desktop::activity::current_foreground_state()?;
        if &before != expected {
            return Err(fault(
                "foreground_changed",
                "Foreground changed after the supplied observation; no focus request sent.",
            ));
        }
        desktop::integrity::require_uipi_compatible(before.pid)?;
        let is_target = |state: &ForegroundState| {
            state.window == selected.window
                && state.pid == selected.pid
                && selected.native_epoch.as_deref() == Some(state.native_epoch.as_str())
        };
        if is_target(&before) {
            return Ok(json!({
                "state": "already_foreground",
                "foreground": before,
                "native_requests": 0,
                "goal_verified": false,
                "input_authority_granted": false,
                "coverage": "sampled_native_identity; not continuous human-input attestation",
            }));
        }
        let target_hwnd = hwnd(&selected.window)?;
        let before_hwnd = hwnd(&before.window)?;
        checkpoint("windows_focus_window_dispatch")?;
        let _call = native_call("windows_explicit_foreground")?;
        // Try plain public SetForegroundWindow first. If Windows's background
        // foreground lock rejects it, perform one strictly RAII-scoped
        // AttachThreadInput + SetForegroundWindow + BringWindowToTop without
        // synthetic keystrokes or window style mutations.
        self.input_counters.focus_requests += 1;
        let mut set_ok = unsafe { SetForegroundWindow(target_hwnd) }.as_bool();
        let mut used_attach = false;
        if !set_ok && unsafe { GetForegroundWindow() } != target_hwnd {
            let fg_tid = unsafe { GetWindowThreadProcessId(before_hwnd, None) };
            let target_tid = unsafe { GetWindowThreadProcessId(target_hwnd, None) };
            let mut active_tid = fg_tid;
            let mut gti = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetGUIThreadInfo(0, &mut gti) }.is_ok() {
                let focus_hwnd = if !gti.hwndFocus.0.is_null() {
                    gti.hwndFocus
                } else {
                    gti.hwndActive
                };
                if !focus_hwnd.0.is_null() {
                    let mut focus_pid = 0u32;
                    let ftid =
                        unsafe { GetWindowThreadProcessId(focus_hwnd, Some(&mut focus_pid)) };
                    if ftid != 0
                        && focus_pid != 0
                        && desktop::integrity::require_uipi_compatible(focus_pid).is_ok()
                    {
                        active_tid = ftid;
                    }
                }
            }
            let g1 = ThreadInputAttach::acquire(active_tid);
            let g2 = ThreadInputAttach::acquire_pair(target_tid, active_tid);
            let g3 = if active_tid != fg_tid {
                Some(ThreadInputAttach::acquire(fg_tid))
            } else {
                None
            };
            used_attach = g1.attached || g2.attached || g3.as_ref().is_some_and(|g| g.attached);
            if used_attach {
                let _ = unsafe { BringWindowToTop(target_hwnd) };
                set_ok = unsafe { SetForegroundWindow(target_hwnd) }.as_bool();
            }
            drop(g3);
            drop(g2);
            drop(g1);
        }
        let route = if used_attach {
            "win32_AttachThreadInput_SetForegroundWindow_once; no synthetic keystroke or style hack"
        } else {
            "win32_SetForegroundWindow_once; no synthetic keystroke or style hack"
        };
        let deadline = Instant::now() + Duration::from_millis(1200);
        loop {
            checkpoint("windows_focus_window_poll")?;
            if desktop::identity()? != self.identity {
                return Err(fault(
                    "session_mismatch",
                    "Native desktop/logon changed after SetForegroundWindow; never replay.",
                ));
            }
            input::physical_input_clear(false)?;
            let now = desktop::activity::current_foreground_state()?;
            if is_target(&now) {
                return Ok(json!({
                    "state": "foreground_observed",
                    "foreground": now,
                    "before_foreground": before,
                    "after_foreground": now,
                    "native_requests": 1,
                    "set_foreground_returned": set_ok,
                    "foreground_lock_attached": used_attach,
                    "goal_verified": false,
                    "input_authority_granted": false,
                    "coverage": "sampled_native_identity; not continuous human-input attestation",
                    "route": route,
                }));
            }
            if now != before {
                return Err(fault(
                    "foreground_changed",
                    "Another foreground window appeared after SetForegroundWindow; yield without restoration or replay.",
                ));
            }
            if Instant::now() >= deadline {
                let mut err = fault(
                    if set_ok {
                        "foreground_observation_timeout"
                    } else {
                        "foreground_lock_rejected"
                    },
                    "SetForegroundWindow did not make the target foreground within 500ms (Windows foreground lock or target refusal); effect may arrive later, never replay.",
                );
                err.diagnostic = Some(Box::new(json!({
                    "set_foreground_returned": set_ok,
                    "foreground_lock_attached": used_attach,
                    "native_requests": 1,
                    "before_foreground": before,
                })));
                return Err(err);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub(super) fn hotkey_impl(
        &mut self,
        key_name: &str,
        expected: &ForegroundState,
    ) -> Result<Value> {
        expected.validate()?;
        if self.fixed_attachment {
            return Err(fault(
                "foreground_scope_unavailable",
                "Global foreground hotkeys belong to the desktop target, not a fixed attached window.",
            ));
        }
        if !self.desktop_policy.as_ref().is_some_and(|p| p.input) {
            return Err(fault(
                "capability_unavailable",
                "Global foreground hotkeys require an input-authorized desktop session.",
            ));
        }
        let keys = input_plan::chord_for_hotkey(key_name, true)?;
        checkpoint("windows_hotkey_guard")?;
        let fg_hwnd = hwnd(&expected.window)?;
        let verify_ready = || -> Result<WindowRecord> {
            if desktop::identity()? != self.identity {
                return Err(fault(
                    "session_mismatch",
                    "Native desktop/logon changed; no SendInput posted.",
                ));
            }
            let live_fg = desktop::activity::current_foreground_state()?;
            if &live_fg != expected {
                return Err(fault(
                    "foreground_changed",
                    "Global keyboard receiver changed; no SendInput posted.",
                ));
            }
            let record = desktop::record(fg_hwnd, 0)?;
            if record.pid != expected.pid
                || record.native_epoch.as_deref() != Some(expected.native_epoch.as_str())
            {
                return Err(fault(
                    "foreground_changed",
                    "Global keyboard receiver changed during readiness check; no SendInput posted.",
                ));
            }
            let last_popup = unsafe { GetLastActivePopup(fg_hwnd) };
            let active_owned_popup = (!last_popup.0.is_null()
                && last_popup != fg_hwnd
                && (!record.enabled || unsafe { IsWindowVisible(last_popup) }.as_bool()))
            .then(|| desktop::window_id(last_popup));
            crate::window_ready_policy::check_hotkey_foreground_ready(
                &record.window,
                record.enabled,
                active_owned_popup.as_deref(),
            )?;
            Ok(record)
        };
        let record = verify_ready()?;
        desktop::integrity::require_uipi_compatible(expected.pid)?;
        desktop::activity::ensure_window_responsive(fg_hwnd, &record.window)?;
        // Re-attest foreground identity, enabled state, and owned-popup readiness
        // after the potentially blocking WM_NULL probe before posting SendInput.
        let _ = verify_ready()?;
        input::physical_input_clear(false)?;
        let posted = input::send_balanced_chord(&keys, &mut self.input_counters)?;
        Ok(json!({
            "route": "win32_SendInput_foreground_chord",
            "posted_events": posted,
            "paired_release_posted": true,
            "before": expected,
            "after": desktop::activity::current_foreground_state().ok(),
            "goal_verified": false,
            "coverage": "sampled session/foreground/UIPI/key-state guards; synthetic input, not continuous physical-human attestation",
            "cleanup": "own paired key-up events posted in reverse order; OS queue and receiver unacknowledged",
        }))
    }

    pub(super) fn move_window_impl(
        &mut self,
        reference: &Resolved,
        display: &DisplayTarget,
    ) -> Result<Value> {
        use super::window_ops::{
            WINDOW_GEOMETRY_SETTLE_POLL_MS, WINDOW_GEOMETRY_SETTLE_TIMEOUT_MS,
        };

        display.validate()?;
        self.check_identity()?;
        let desktop_authorized = self.desktop_policy.as_ref().is_some_and(|p| p.input);
        let move_deadline = if desktop_authorized {
            None
        } else {
            let grant = self.input_grant.as_ref().ok_or_else(|| {
                fault(
                    "input_not_enabled",
                    "Moving a window requires an input-authorized desktop policy or fresh input grant.",
                )
            })?;
            grant.validate(&self.identity, input::now_ms())?;
            let deadline = self.grant_deadline.ok_or_else(|| {
                fault(
                    "input_grant_expired",
                    "Monotonic input grant deadline is missing; obtain a fresh input grant.",
                )
            })?;
            if Instant::now() >= deadline {
                return Err(fault(
                    "input_grant_expired",
                    "Allocated monotonic deadline passed; obtain a fresh input grant.",
                ));
            }
            Some(deadline)
        };
        let _dpi = DpiScope::enter()?;
        let selected = self.current()?;
        if !desktop_authorized
            && let Some(grant) = self.input_grant.as_ref()
            && !grant.allows(&selected)
        {
            return Err(fault(
                "input_window_not_allocated",
                "Only the granted root and native-owned dialogs may move windows.",
            ));
        }
        if reference.scope.pid != selected.pid || reference.scope.window != selected.window {
            return Err(fault(
                "target_mismatch",
                "Reference belongs to another native window; observe this exact one.",
            ));
        }
        if !selected.visible || selected.minimized || selected.cloaked != Some(false) {
            return Err(fault(
                "window_not_visible",
                "Target window is hidden, minimized, or cloaked; refusing to restore or move.",
            ));
        }
        let win_rect = selected.rectangle.ok_or_else(|| {
            fault(
                "window_geometry_unavailable",
                "Outer Win32 window bounds are unavailable.",
            )
        })?;
        let foreground_before = selected.foreground;
        desktop::integrity::require_uipi_compatible(selected.pid)?;
        let displays = desktop::displays()?;
        let target = displays
            .into_iter()
            .find(|candidate| display.matches(candidate.built_in, candidate.id, None))
            .ok_or_else(|| {
                fault(
                    "display_not_found",
                    "No active Windows display matches the requested target (UUID matching is unsupported on Windows); nothing was moved.",
                )
            })?;
        let target_id = target.id;
        let [target_x, target_y] =
            crate::capture_policy::centered_origin_in_display(target.physical_rect, win_rect)?;
        let target_hwnd = hwnd(&selected.window)?;
        desktop::activity::ensure_window_responsive_within(
            target_hwnd,
            &selected.window,
            move_deadline,
        )?;
        checkpoint("windows_move_window_dispatch")?;
        {
            let _call = native_call("windows_set_window_pos_move")?;
            self.input_counters.window_moves += 1;
            desktop::api("move_window_failed", unsafe {
                SetWindowPos(
                    target_hwnd,
                    None,
                    target_x,
                    target_y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                )
            })?;
        }
        let (has_dispatch_budget, settle_cap) = match rwi_core::operation::dispatch_budget() {
            Ok(rem) => (
                true,
                rem.min(Duration::from_millis(WINDOW_GEOMETRY_SETTLE_TIMEOUT_MS)),
            ),
            Err(err) if err.code == "dispatch_budget_unavailable" => (
                false,
                Duration::from_millis(WINDOW_GEOMETRY_SETTLE_TIMEOUT_MS),
            ),
            Err(err) => return Err(err),
        };
        let is_cooperative_abort = |err: &rwi_core::Fault| {
            matches!(
                err.code.as_str(),
                "operation_cancelled"
                    | "operation_deadline"
                    | "operation_finishing"
                    | "lease_expired_during_dispatch"
            )
        };
        let settle_start = Instant::now();
        let mut settled = false;
        while settle_start.elapsed() < settle_cap {
            checkpoint("windows_move_window_settle")?;
            if has_dispatch_budget {
                let _ = rwi_core::operation::dispatch_budget()?;
            }
            let live = match self.current() {
                Ok(live) => live,
                Err(err) if is_cooperative_abort(&err) => return Err(err),
                Err(_) => break,
            };
            if selected.key() != live.key() || selected.native_epoch != live.native_epoch {
                break;
            }
            if crate::window_geometry_policy::move_transition_settled(
                win_rect,
                live.rectangle,
                [target_x, target_y],
            ) {
                settled = true;
                break;
            }
            let remaining = settle_cap.saturating_sub(settle_start.elapsed());
            if remaining.is_zero() {
                break;
            }
            std::thread::sleep(
                Duration::from_millis(WINDOW_GEOMETRY_SETTLE_POLL_MS).min(remaining),
            );
        }
        checkpoint("windows_move_window_after_settle")?;
        if has_dispatch_budget {
            let _ = rwi_core::operation::dispatch_budget()?;
        }
        let after = match self.current() {
            Ok(r) if selected.key() == r.key() && selected.native_epoch == r.native_epoch => {
                Some(r)
            }
            Ok(_) => None,
            Err(err) if is_cooperative_abort(&err) => return Err(err),
            Err(_) => None,
        };
        let after_rect = after.as_ref().and_then(|r| r.rectangle);
        let after_visible = after.as_ref().and_then(|r| r.dwm_visible_frame);
        let foreground_after = after.as_ref().map(|r| r.foreground);
        if !settled {
            settled = crate::window_geometry_policy::move_transition_settled(
                win_rect,
                after_rect,
                [target_x, target_y],
            );
        }
        Ok(json!({
            "window": selected.window,
            "display": {
                "id": target_id,
                "device": target.device,
                "primary": target.primary,
                "built_in": target.built_in,
                "uuid": Value::Null,
            },
            "requested_origin": [target_x, target_y],
            "settled": settled,
            "before": win_rect,
            "after": after_rect,
            "observed_rectangle": after_rect,
            "observed_visible_frame": after_visible,
            "input_sent": false,
            "activated": false,
            "foreground_before": foreground_before,
            "foreground_after": foreground_after,
            "goal_verified": false,
            "route": "win32_SetWindowPos_SWP_NOSIZE_SWP_NOZORDER_SWP_NOACTIVATE_SWP_ASYNCWINDOWPOS",
        }))
    }
}
