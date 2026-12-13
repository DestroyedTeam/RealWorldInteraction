//! Grounded SendInput only. No focus stealing, clipboard, PostMessage or UIA mutation.
mod trajectory;
use crate::{
    InputGrant, WindowRecord, desktop,
    input_plan::{self, Batch, GuardPhases, Plan, Sink},
    uia::InputScope,
};
use rwi_core::{
    Identity, MutationContext, Resolved, Result, fault,
    operation::{checkpoint, native_call},
};
use std::{
    mem::size_of,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{GetLastError, SetLastError, WIN32_ERROR},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Default, serde::Serialize)]
pub(crate) struct Counters {
    pub sendinput_calls: u64,
    pub events_inserted: u64,
    pub uia_actions: u64,
    pub focus_requests: u64,
    pub window_moves: u64,
    pub window_geometry_ops: u64,
    pub release_cleanup_calls: u64,
    pub release_events_inserted: u64,
    pub last_drag: Option<rwi_core::input_trajectory::DragStats>,
    pub drag_guard_phases: trajectory::GuardTiming,
}

impl Counters {
    pub(crate) fn total_dispatches(&self) -> u64 {
        self.sendinput_calls
            .saturating_add(self.uia_actions)
            .saturating_add(self.focus_requests)
            .saturating_add(self.window_moves)
            .saturating_add(self.window_geometry_ops)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dispatch(
    grant: &InputGrant,
    grant_deadline: Instant,
    identity: &Identity,
    window: &WindowRecord,
    foreground: Option<&crate::foreground::Anchor>,
    target: &Resolved,
    context: Option<&MutationContext>,
    plan: &Plan,
    counters: &mut Counters,
    agent_authority: Option<&crate::agent_binding::AgentInputAuthority>,
) -> Result<Option<bool>> {
    let foreground = foreground.ok_or_else(|| {
        fault(
            "input_foreground_unproven",
            "Reobserve the selected window and its foreground anchor.",
        )
    })?;
    if plan.drag.is_some() {
        counters.last_drag = None;
        counters.drag_guard_phases = trajectory::GuardTiming::default();
    }
    grant.validate(identity, now_ms())?;
    if !grant.allows(window) {
        return Err(fault(
            "input_window_not_allocated",
            "Only the granted root and native-owned dialogs may receive input.",
        ));
    }
    desktop::integrity::require_uipi_compatible(window.pid)?;
    let scope = InputScope::new(
        desktop::hwnd(&window.window)?,
        window.pid,
        window
            .native_epoch
            .as_deref()
            .ok_or_else(|| fault("window_epoch_unknown", "Reobserve."))?,
        target.scope.element.as_deref(),
        target.point,
        plan.keyboard,
        plan.text,
    )?;
    let mut sink = NativeSink {
        grant,
        identity,
        window,
        foreground,
        target,
        context,
        first_batch: true,
        current_point: target.point,
        owned_left: false,
        left_press_dispatched: false,
        trajectory_clock: Instant::now(),
        scope,
        last_clock: now_ms(),
        grant_deadline,
        counters,
        display_layout: serde_json::to_value(desktop::displays()?).map_err(|_| {
            fault(
                "display_mapping_unavailable",
                "Native display serialization failed.",
            )
        })?,
        agent_selection: agent_authority
            .map(|authority| authority.retain_selection(window))
            .transpose()?,
        feedback: crate::pointer_feedback::Gesture::new(),
    };
    if let Some(path) = &plan.drag {
        let stats = rwi_core::input_trajectory::execute(path, target.point, &mut sink).map_err(
            |mut e| {
                let mut diagnostic = e
                    .diagnostic
                    .take()
                    .map(|v| *v)
                    .unwrap_or_else(|| serde_json::json!({}));
                if !diagnostic.is_object() {
                    diagnostic = serde_json::json!({"original_diagnostic":diagnostic});
                }
                diagnostic["native_guard_phases"] =
                    serde_json::json!(sink.counters.drag_guard_phases);
                e.diagnostic = Some(Box::new(diagnostic));
                e
            },
        )?;
        sink.counters.last_drag = Some(stats);
    } else {
        input_plan::execute(plan, &mut sink)?;
    }
    sink.feedback.finish();
    // Only an insertion count. The core always returns goal_verified=false.
    Ok(Some(true))
}

struct NativeSink<'a> {
    grant: &'a InputGrant,
    identity: &'a Identity,
    window: &'a WindowRecord,
    foreground: &'a crate::foreground::Anchor,
    target: &'a Resolved,
    context: Option<&'a MutationContext>,
    first_batch: bool,
    current_point: [f64; 2],
    owned_left: bool,
    left_press_dispatched: bool,
    trajectory_clock: Instant,
    scope: InputScope,
    last_clock: u64,
    grant_deadline: Instant,
    counters: &'a mut Counters,
    display_layout: serde_json::Value,
    agent_selection: Option<crate::agent_binding::AgentInputSelection<'a>>,
    feedback: crate::pointer_feedback::Gesture,
}
impl NativeSink<'_> {
    fn check_allocation_clock(&mut self) -> Result<()> {
        if Instant::now() >= self.grant_deadline {
            return Err(fault(
                "input_grant_expired",
                "Allocated monotonic deadline passed; no further input.",
            ));
        }
        let now = now_ms();
        if now < self.last_clock {
            return Err(fault(
                "clock_rollback",
                "Input slot clock moved backwards; no further input.",
            ));
        }
        self.last_clock = now;
        self.grant.validate(self.identity, now)
    }
}
impl GuardPhases for NativeSink<'_> {
    fn document_precondition(&mut self) -> Result<()> {
        self.check_allocation_clock()?;
        if self.first_batch {
            let target_hwnd = desktop::hwnd(&self.window.window)?;
            let pre = desktop::record(target_hwnd, 0)?;
            if pre.pid != self.window.pid || pre.native_epoch != self.window.native_epoch {
                return Err(fault(
                    "input_focus_or_window_changed",
                    "Allocated window PID or native epoch changed before responsiveness probe; no input.",
                ));
            }
            desktop::activity::ensure_window_responsive_within(
                target_hwnd,
                &self.window.window,
                Some(self.grant_deadline),
            )?;
        }
        if let Some(selection) = &self.agent_selection {
            selection.verify_root_runtime()?;
        }
        if self.first_batch
            && let Some(context) = self.context
            && let Some(expected_document) = &context.document_state
        {
            let walk = crate::uia::walk(
                desktop::hwnd(&self.window.window)?,
                self.window.pid,
                self.window
                    .native_epoch
                    .as_deref()
                    .ok_or_else(|| fault("window_epoch_unknown", "Reobserve."))?,
            )?;
            if walk.document_state.as_deref() != Some(expected_document) {
                return Err(fault(
                    "input_document_changed",
                    "Document state changed before the first native batch; no input.",
                ));
            }
        }
        Ok(())
    }
    fn exact_input_scope(&mut self) -> Result<()> {
        // The document walk can block or pump provider work. Its return is not
        // proof that the previously focused/hit-tested element is still current.
        if self.owned_left {
            // Held-drag samples match macOS parity: initial press (!owned_left)
            // already proved UIA element/password/enabled scope; held motion uses
            // fast Win32 session/window/foreground/hit-test guards without COM walks.
            return Ok(());
        }
        self.scope.check()
    }
    fn final_native_state(&mut self) -> Result<()> {
        self.check_allocation_clock()?;
        if &desktop::identity()? != self.identity {
            return Err(fault(
                "session_mismatch",
                "Native desktop/logon changed; no further input.",
            ));
        }
        if serde_json::to_value(desktop::displays()?).ok().as_ref() != Some(&self.display_layout) {
            return Err(fault(
                "input_display_changed",
                "Physical display topology changed; no further input.",
            ));
        }
        let current = desktop::record(desktop::hwnd(&self.window.window)?, 0)?;
        if self
            .context
            .is_some_and(|c| current.title_truncated || current.title != c.window_title)
        {
            return Err(fault(
                "input_window_title_changed",
                "Window context changed before input; no implicit retry.",
            ));
        }
        let foreground = desktop::input_foreground(&current, self.agent_selection.is_none())?;
        if foreground.anchor.as_ref() != Some(self.foreground)
            || !current.enabled
            || !current.visible
            || current.minimized
            || current.cloaked != Some(false)
            || current.native_epoch != self.window.native_epoch
            || current.pid != self.window.pid
            || current.rectangle != self.window.rectangle
            || current.dwm_visible_frame != self.window.dwm_visible_frame
            || current.window_dpi != self.window.window_dpi
            || current.owner_chain != self.window.owner_chain
            || current.owner_chain_complete != self.window.owner_chain_complete
            || self
                .context
                .is_some_and(|c| current.title_truncated || current.title != c.window_title)
            || !self.grant.allows(&current)
        {
            return Err(fault(
                "input_focus_or_window_changed",
                "Allocated foreground window/epoch/geometry changed; no further input; never refocus automatically.",
            ));
        }
        if desktop::hit_window(self.current_point).as_deref() != Some(&self.window.window) {
            return Err(fault(
                "input_target_occluded",
                "Native hit-test is outside the allocated window; no input.",
            ));
        }
        if let Some(selection) = &self.agent_selection {
            selection.verify_native()?;
        }
        // No further document walk follows the exact UIA/native checks. This
        // closes the avoidable stale-guard interval, not the OS SendInput race.
        if desktop::window_id(unsafe { GetForegroundWindow() }) != self.foreground.key.window {
            return Err(fault(
                "input_focus_changed",
                "Foreground changed during the native guard; no input.",
            ));
        }
        self.check_allocation_clock()?;
        physical_input_clear(self.owned_left)
    }
}
impl Sink for NativeSink<'_> {
    fn guard(&mut self) -> Result<()> {
        input_plan::guard_before_batch(self)
    }
    fn send(&mut self, batch: &Batch) -> Result<()> {
        let (events, releases) = events(batch, self.target.point)?;
        checkpoint("before_sendinput")?;
        let call = native_call("sendinput_balanced_gesture")?;
        self.counters.sendinput_calls += 1;
        unsafe { SetLastError(WIN32_ERROR(0)) };
        let inserted = unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
        let win32_error = if inserted != events.len() as u32 {
            unsafe { GetLastError().0 }
        } else {
            0
        };
        self.counters.events_inserted += u64::from(inserted);
        drop(call);
        if inserted != events.len() as u32 {
            // Release-only cleanup is intentionally allowed after cancellation
            // when at least one event entered the OS input stream (inserted > 0).
            // Never retry a down event or replay an uncertain gesture.
            let (released, release_win32_error) =
                if crate::window_ready_policy::should_post_release_cleanup(inserted, releases.len())
                {
                    self.counters.release_cleanup_calls += 1;
                    unsafe { SetLastError(WIN32_ERROR(0)) };
                    let r = unsafe { SendInput(&releases, size_of::<INPUT>() as i32) };
                    let err = if r != releases.len() as u32 {
                        Some(unsafe { GetLastError().0 })
                    } else {
                        None
                    };
                    (r, err)
                } else {
                    (0, None)
                };
            self.counters.release_events_inserted += u64::from(released);
            return Err(crate::window_ready_policy::sendinput_partial_fault(
                "SendInput",
                inserted,
                events.len(),
                released,
                releases.len(),
                win32_error,
                release_win32_error,
            ));
        }
        match batch {
            Batch::Click { .. } => self.feedback.click(self.window, self.target.point),
            Batch::Move | Batch::Wheel { .. } => {
                self.feedback.show(self.window, self.target.point, false)
            }
            _ => {}
        }
        self.first_batch = false;
        Ok(())
    }
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(crate) fn physical_input_clear(owned_left: bool) -> Result<()> {
    // Do not cancel, release or otherwise alter keys held by the user. Escape
    // additionally provides a local stop signal without registering a hotkey.
    let primary_mouse_vk = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 {
        2
    } else {
        1
    };
    let mut held = Vec::new();
    for key in 1..=254 {
        if key == primary_mouse_vk && owned_left {
            continue;
        }
        if unsafe { GetAsyncKeyState(key) } < 0 && held.len() < 32 {
            held.push(key);
        }
    }
    if !held.is_empty() {
        let mut error = fault(
            "user_input_active",
            "Transient input occupancy: a key or mouse button is currently held; stopped without altering user input state. This is not an RWI policy denial; wait about 1000ms, re-observe and retry with a fresh request_id.",
        );
        error.diagnostic = Some(Box::new(serde_json::json!({
            "source": "GetAsyncKeyState",
            "held_virtual_keys": held,
            "input_sent": false,
            "replay_allowed": false,
        })));
        rwi_core::fault_class::annotate(
            &mut error,
            rwi_core::fault_class::FaultClass::TransientInputHeld,
            None,
        );
        return Err(error);
    }
    if owned_left && unsafe { GetAsyncKeyState(primary_mouse_vk) } >= 0 {
        return Err(fault(
            "drag_button_state_changed",
            "The injected left button is no longer held; stop the path and release only.",
        ));
    }
    Ok(())
}

pub(crate) fn key(vk: u16, unicode: Option<u16>, up: bool) -> INPUT {
    let mut flags = if up {
        KEYEVENTF_KEYUP
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let scan = if let Some(unit) = unicode {
        flags |= KEYEVENTF_UNICODE;
        unit
    } else {
        if [
            0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x2d, 0x2e, 0x5b,
        ]
        .contains(&vk)
        {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) as u16 }
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(if unicode.is_some() { 0 } else { vk }),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
pub(crate) fn mouse(flags: MOUSE_EVENT_FLAGS, data: u32, x: i32, y: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: x,
                dy: y,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
pub(crate) fn move_to(point: [f64; 2]) -> Result<INPUT> {
    let x = input_plan::absolute_axis(
        point[0],
        unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) },
        unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) },
    )?;
    let y = input_plan::absolute_axis(
        point[1],
        unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) },
        unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) },
    )?;
    Ok(mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        0,
        x,
        y,
    ))
}
fn encode_batch(batch: &Batch, pointer_move: Option<INPUT>) -> (Vec<INPUT>, Vec<INPUT>) {
    let mut out = vec![];
    let mut release = vec![];
    match batch {
        Batch::Unicode(units) => {
            for unit in units {
                out.extend([key(0, Some(*unit), false), key(0, Some(*unit), true)]);
                release.push(key(0, Some(*unit), true));
            }
        }
        Batch::Chord(keys) => {
            out.extend(keys.iter().map(|k| key(*k, None, false)));
            release.extend(keys.iter().rev().map(|k| key(*k, None, true)));
            out.extend(release.iter().copied());
        }
        Batch::Move => {
            if let Some(m) = pointer_move {
                out.push(m);
            }
        }
        Batch::Click { right, modifiers } => {
            let (down, up) = if *right {
                (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
            } else {
                (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
            };
            if let Some(m) = pointer_move {
                out.push(m);
            }
            out.extend(modifiers.iter().map(|vk| key(*vk, None, false)));
            out.extend([mouse(down, 0, 0, 0), mouse(up, 0, 0, 0)]);
            let mod_ups: Vec<INPUT> = modifiers
                .iter()
                .rev()
                .map(|vk| key(*vk, None, true))
                .collect();
            out.extend(mod_ups.iter().copied());
            release.push(mouse(up, 0, 0, 0));
            release.extend(mod_ups);
        }
        Batch::Wheel { delta_x, delta_y } => {
            if let Some(m) = pointer_move {
                out.push(m);
            }
            if *delta_y != 0 {
                out.push(mouse(MOUSEEVENTF_WHEEL, *delta_y as u32, 0, 0));
            }
            if *delta_x != 0 {
                out.push(mouse(MOUSEEVENTF_HWHEEL, *delta_x as u32, 0, 0));
            }
        }
    }
    (out, release)
}
fn events(batch: &Batch, point: [f64; 2]) -> Result<(Vec<INPUT>, Vec<INPUT>)> {
    let pointer_move = matches!(
        batch,
        Batch::Move | Batch::Click { .. } | Batch::Wheel { .. }
    )
    .then(|| move_to(point))
    .transpose()?;
    Ok(encode_batch(batch, pointer_move))
}

/// Post one balanced foreground keyboard chord with release-only cleanup on
/// partial SendInput insertion. Never retries or replays down events.
pub(crate) fn send_balanced_chord(keys: &[u16], counters: &mut Counters) -> Result<u32> {
    let mut events = Vec::with_capacity(keys.len() * 2);
    let mut releases = Vec::with_capacity(keys.len());
    events.extend(keys.iter().map(|k| key(*k, None, false)));
    releases.extend(keys.iter().rev().map(|k| key(*k, None, true)));
    events.extend(releases.iter().copied());
    checkpoint("windows_before_hotkey_sendinput")?;
    let call = native_call("windows_foreground_keyboard_chord")?;
    counters.sendinput_calls += 1;
    unsafe { SetLastError(WIN32_ERROR(0)) };
    let inserted = unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
    let win32_error = if inserted != events.len() as u32 {
        unsafe { GetLastError().0 }
    } else {
        0
    };
    counters.events_inserted += u64::from(inserted);
    drop(call);
    if inserted != events.len() as u32 {
        let (released, release_win32_error) =
            if crate::window_ready_policy::should_post_release_cleanup(inserted, releases.len()) {
                counters.release_cleanup_calls += 1;
                unsafe { SetLastError(WIN32_ERROR(0)) };
                let r = unsafe { SendInput(&releases, size_of::<INPUT>() as i32) };
                let err = if r != releases.len() as u32 {
                    Some(unsafe { GetLastError().0 })
                } else {
                    None
                };
                (r, err)
            } else {
                (0, None)
            };
        counters.release_events_inserted += u64::from(released);
        return Err(crate::window_ready_policy::sendinput_partial_fault(
            "SendInput foreground chord",
            inserted,
            events.len(),
            released,
            releases.len(),
            win32_error,
            release_win32_error,
        ));
    }
    Ok(inserted)
}

#[cfg(test)]
mod tests;
