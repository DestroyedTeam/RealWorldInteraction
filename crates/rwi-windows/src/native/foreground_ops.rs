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

    fn detach_into(mut self, detach_failed: &mut bool) {
        if self.attached {
            self.attached = false;
            if !unsafe { AttachThreadInput(self.from_tid, self.to_tid, false) }.as_bool() {
                *detach_failed = true;
                rwi_core::operation::resource_release_uncertain();
            }
        }
    }
}

impl Drop for ThreadInputAttach {
    fn drop(&mut self) {
        if self.attached {
            self.attached = false;
            if !unsafe { AttachThreadInput(self.from_tid, self.to_tid, false) }.as_bool() {
                rwi_core::operation::resource_release_uncertain();
            }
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
        // Scope `native_call` strictly to the Win32 foreground request and RAII
        // thread-input attach/detach so post-request read-only observation never
        // leaves `native_call_pending == true`, while `CleanupAudit` + explicit
        // `detach_failed` fail closed with accurate attribution if cleanup fails.
        let can_escalate = || {
            checkpoint("windows_focus_window_attach").is_ok()
                && rwi_core::operation::dispatch_budget().is_ok_and(|d| !d.is_zero())
        };
        let cleanup_audit = rwi_core::operation::CleanupAudit::begin();
        let mut detach_failed = false;
        let (set_ok, used_attach) = {
            let _call = native_call("windows_explicit_foreground")?;
            // Try plain public SetForegroundWindow first. If Windows's background
            // foreground lock rejects it, perform one strictly RAII-scoped
            // AttachThreadInput + SetForegroundWindow + BringWindowToTop without
            // synthetic keystrokes or window style mutations—only while the
            // operation and lease budget remain active.
            self.input_counters.focus_requests =
                self.input_counters.focus_requests.saturating_add(1);
            let mut set_ok = unsafe { SetForegroundWindow(target_hwnd) }.as_bool();
            let mut used_attach = false;
            if !set_ok && unsafe { GetForegroundWindow() } != target_hwnd && can_escalate() {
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
                if can_escalate() {
                    let g1 = ThreadInputAttach::acquire(active_tid);
                    let g2 = ThreadInputAttach::acquire_pair(target_tid, active_tid);
                    let g3 = if active_tid != fg_tid {
                        Some(ThreadInputAttach::acquire(fg_tid))
                    } else {
                        None
                    };
                    used_attach =
                        g1.attached || g2.attached || g3.as_ref().is_some_and(|g| g.attached);
                    if used_attach && can_escalate() {
                        let _ = unsafe { BringWindowToTop(target_hwnd) };
                        set_ok = unsafe { SetForegroundWindow(target_hwnd) }.as_bool();
                    }
                    if let Some(g3) = g3 {
                        g3.detach_into(&mut detach_failed);
                    }
                    g2.detach_into(&mut detach_failed);
                    g1.detach_into(&mut detach_failed);
                }
            }
            (set_ok, used_attach)
        };
        crate::window_ready_policy::require_focus_cleanup_released(
            detach_failed,
            cleanup_audit.uncertain(),
            set_ok,
            used_attach,
        )?;
        drop(cleanup_audit);
        let route = if used_attach {
            "win32_AttachThreadInput_SetForegroundWindow_once; no synthetic keystroke or style hack"
        } else {
            "win32_SetForegroundWindow_once; no synthetic keystroke or style hack"
        };
        let max_wait = Duration::from_millis(if set_ok {
            crate::window_ready_policy::FOCUS_SETTLE_ACCEPTED_MS
        } else {
            crate::window_ready_policy::FOCUS_SETTLE_REJECTED_MS
        });
        let poll_started = Instant::now();
        let outcome = crate::window_ready_policy::poll_focus_window_settle(
            &before,
            max_wait,
            Duration::from_millis(crate::window_ready_policy::FOCUS_SETTLE_POLL_MS),
            || poll_started.elapsed(),
            || {
                if desktop::identity()? != self.identity {
                    return Err(fault(
                        "session_mismatch",
                        "Native desktop/logon changed after SetForegroundWindow; never replay.",
                    ));
                }
                Ok(())
            },
            checkpoint,
            rwi_core::operation::dispatch_budget,
            || input::physical_input_clear(false),
            desktop::activity::current_foreground_state,
            is_target,
            std::thread::sleep,
        )?;
        Ok(crate::window_ready_policy::build_focus_window_activation(
            &before,
            outcome,
            set_ok,
            used_attach,
            route,
        ))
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
        let (settled, final_obs) = crate::window_geometry_policy::poll_move_settle(
            win_rect,
            [target_x, target_y],
            Duration::from_millis(WINDOW_GEOMETRY_SETTLE_TIMEOUT_MS),
            Duration::from_millis(WINDOW_GEOMETRY_SETTLE_POLL_MS),
            rwi_core::operation::dispatch_budget,
            checkpoint,
            || {
                let live = self.current().ok()?;
                if selected.key() != live.key() || selected.native_epoch != live.native_epoch {
                    return None;
                }
                let rect = live.rectangle?;
                Some((rect, live))
            },
            std::thread::sleep,
        );
        let after = final_obs.map(|(_, live)| live);
        let after_rect = after.as_ref().and_then(|r| r.rectangle);
        let after_visible = after.as_ref().and_then(|r| r.dwm_visible_frame);
        let foreground_after = after.as_ref().map(|r| r.foreground);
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
