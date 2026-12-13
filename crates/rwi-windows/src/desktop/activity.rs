//! Live desktop activity, foreground tuple, window hierarchy and popup discovery.
use super::*;
use crate::integrity_policy::win32_popup_kind;
use crate::recovery_policy::{
    HeldKeysDecision, StaleLatchState, WindowsIdleSample, idle_seconds_from_ticks,
};
use rwi_core::{ForegroundState, Popup, Scope};
use serde_json::{Value, json};
use std::{
    mem::size_of,
    sync::{Mutex, OnceLock},
    time::Instant,
};
use windows::Win32::{
    Foundation::{GetLastError, SetLastError, WIN32_ERROR},
    System::SystemInformation::GetTickCount64,
    UI::Input::KeyboardAndMouse::{
        GetLastInputInfo, INPUT, INPUT_KEYBOARD, KEYEVENTF_UNICODE, LASTINPUTINFO, SendInput,
    },
};

fn stale_latch_state() -> &'static Mutex<StaleLatchState> {
    static STATE: OnceLock<Mutex<StaleLatchState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(StaleLatchState::default()))
}

/// Bounded pre-dispatch window responsiveness probe (`RWI-PROP-20261213-002`,
/// `RWI-TICKET-20261213-012` B2, `RWI-TICKET-20261213-013` P2-1):
/// checks `checkpoint`, `grant_deadline`, and cooperative `dispatch_budget`
/// before `IsHungAppWindow`, verifies the target UI message loop via bounded
/// `SendMessageTimeoutW(WM_NULL, <= 150ms)` with `SetLastError(0)`/`GetLastError()`
/// error capture, and re-checks `checkpoint`, `dispatch_budget`, and
/// `grant_deadline` after the probe so lease/grant/operation expiry is never
/// masked as `window_unresponsive`. Never queues input events.
pub(crate) fn ensure_window_responsive_within(
    w: HWND,
    window: &str,
    grant_deadline: Option<Instant>,
) -> Result<()> {
    use crate::window_ready_policy::{
        WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS, run_window_responsive_probe,
    };

    run_window_responsive_probe(
        window,
        checkpoint,
        || {
            grant_deadline.map(|deadline| {
                deadline
                    .checked_duration_since(Instant::now())
                    .map_or(0, |d| {
                        d.as_millis()
                            .min(u128::from(WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS))
                            as u32
                    })
            })
        },
        rwi_core::operation::dispatch_budget,
        || unsafe { IsHungAppWindow(w) }.as_bool(),
        |cap_ms| {
            let _call = native_call("windows_wm_null_responsive_probe")?;
            let mut msg_result = 0usize;
            unsafe {
                SetLastError(WIN32_ERROR(0));
            }
            let send_ok = unsafe {
                SendMessageTimeoutW(
                    w,
                    WM_NULL,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    cap_ms,
                    Some(&mut msg_result),
                )
            };
            let acked = send_ok.0 != 0;
            let win32_error = (!acked).then(|| unsafe { GetLastError().0 });
            Ok((acked, win32_error))
        },
    )
}

pub(crate) fn ensure_window_responsive(w: HWND, window: &str) -> Result<()> {
    ensure_window_responsive_within(w, window, None)
}

/// Deterministically order enumerated monitors (`primary` first, then Win32
/// device name, then physical top-left origin) before assigning 1-based IDs so
/// `display.id` stays stable across `EnumDisplayMonitors` callback ordering.
pub(super) fn sort_and_assign_display_ids(items: &mut [Display]) {
    items.sort_by(|a, b| {
        (!a.primary, &a.device, a.physical_rect.x, a.physical_rect.y).cmp(&(
            !b.primary,
            &b.device,
            b.physical_rect.x,
            b.physical_rect.y,
        ))
    });
    for (idx, item) in items.iter_mut().enumerate() {
        item.id = (idx + 1) as u32;
    }
}

pub fn hit_window(point: [f64; 2]) -> Option<String> {
    if !point.iter().all(|x| x.is_finite()) {
        return None;
    }
    let w = unsafe {
        WindowFromPoint(POINT {
            x: point[0].round() as i32,
            y: point[1].round() as i32,
        })
    };
    if w.0.is_null() {
        return None;
    }
    Some(window_id(unsafe { GetAncestor(w, GA_ROOT) }))
}

/// Sample `(LASTINPUTINFO.dwTime, elapsed_seconds)` from the interactive session.
fn last_input_sample() -> Option<(u32, f64)> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return None;
    }
    let now_tick = unsafe { GetTickCount64() } as u32;
    let secs = idle_seconds_from_ticks(now_tick, info.dwTime)?;
    Some((info.dwTime, secs))
}

/// Elapsed seconds since the last physical HID event in this interactive session.
pub(crate) fn seconds_since_user_input() -> Option<f64> {
    last_input_sample().map(|(_, secs)| secs)
}

/// Execute `SendInput` while preserving `GetLastError()` on partial insertion,
/// verifying pre-`SendInput` continuity before kernel `dwTime` is overwritten,
/// and recording clean own-input timestamps for stale-latch carry-over.
pub(crate) fn send_input_recorded(events: &[INPUT], allow_carry_over: bool) -> (u32, u32) {
    let need_continuity_check = stale_latch_state()
        .lock()
        .map(|s| s.has_proven_stale_vk())
        .unwrap_or(false);
    let carry_pre_dw_time = if need_continuity_check {
        let session_key = if allow_carry_over {
            identity().ok().map(|id| id.key())
        } else {
            None
        };
        let pre_last_input = if allow_carry_over {
            last_input_sample()
        } else {
            None
        };
        let touched_vks: Vec<i32> = events
            .iter()
            .filter_map(|ev| {
                if ev.r#type != INPUT_KEYBOARD {
                    return None;
                }
                let ki = unsafe { ev.Anonymous.ki };
                if ki.dwFlags.contains(KEYEVENTF_UNICODE) || ki.wVk.0 == 0 {
                    return None;
                }
                Some(i32::from(ki.wVk.0))
            })
            .collect();
        stale_latch_state().lock().ok().and_then(|mut state| {
            state.prepare_own_send_input(
                session_key.as_deref(),
                pre_last_input,
                &touched_vks,
                allow_carry_over,
                Instant::now(),
            )
        })
    } else {
        None
    };

    let start_tick = unsafe { GetTickCount64() } as u32;
    unsafe { SetLastError(WIN32_ERROR(0)) };
    let inserted = unsafe { SendInput(events, size_of::<INPUT>() as i32) };
    let win32_error = if inserted != events.len() as u32 {
        unsafe { GetLastError().0 }
    } else {
        0
    };
    let complete = inserted > 0 && inserted as usize == events.len();
    if carry_pre_dw_time.is_some() || !complete {
        let end_tick = unsafe { GetTickCount64() } as u32;
        let post_last_input_tick = if complete && carry_pre_dw_time.is_some() {
            last_input_sample().map(|(dw_time, _)| dw_time)
        } else {
            None
        };
        if let Ok(mut state) = stale_latch_state().lock() {
            state.finish_own_send_input(
                carry_pre_dw_time,
                complete,
                start_tick,
                end_tick,
                post_last_input_tick,
                Instant::now(),
            );
        }
    }
    (inserted, win32_error)
}

/// Evaluate held `GetAsyncKeyState(1..=254)` keys against the fail-closed,
/// session-bound Windows stale-latch policy without injecting any synthetic `KEYUP`.
pub(crate) fn evaluate_held_virtual_keys(held: &[i32]) -> (HeldKeysDecision, WindowsIdleSample) {
    let last_input = last_input_sample();
    let session_key = if held.is_empty() {
        None
    } else {
        identity().ok().map(|id| id.key())
    };
    if let Ok(mut state) = stale_latch_state().lock() {
        return state.evaluate(session_key.as_deref(), held, last_input, Instant::now());
    }
    (
        HeldKeysDecision::Blocked {
            clear_prior_stale: true,
        },
        WindowsIdleSample {
            raw_idle_secs: last_input.map(|(_, secs)| secs),
            last_input_matches_own_send_input: false,
            prior_proven_stale_vk: None,
        },
    )
}

/// Fresh OS foreground tuple in the cross-platform `ForegroundState` schema.
pub(crate) fn current_foreground_state() -> Result<ForegroundState> {
    let _call = native_call("windows_foreground_state")?;
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.0.is_null() {
        return Err(fault(
            "foreground_identity_unknown",
            "No native foreground window is currently reported; do not guess.",
        ));
    }
    let record = record(foreground, 0)?;
    let created = record.process_created.ok_or_else(|| {
        fault(
            "foreground_identity_unknown",
            "Foreground process birth time is unavailable.",
        )
    })?;
    let epoch = record.native_epoch.ok_or_else(|| {
        fault(
            "foreground_identity_unknown",
            "Foreground native epoch is unavailable.",
        )
    })?;
    if unsafe { GetForegroundWindow() } != foreground {
        return Err(fault(
            "foreground_changed",
            "Foreground changed during native tuple read; reobserve.",
        ));
    }
    let state = ForegroundState {
        pid: record.pid,
        window: record.window,
        process_start: format!("{}:{created}", record.pid),
        native_epoch: epoch,
    };
    state.validate()?;
    Ok(state)
}

/// Read-only Win32 hierarchy and modal-popup facts for one selected window.
pub(crate) fn window_hierarchy_facts(w: HWND, selected: &WindowRecord) -> Value {
    let style = unsafe { GetWindowLongPtrW(w, GWL_STYLE) } as u32;
    let ex_style = unsafe { GetWindowLongPtrW(w, GWL_EXSTYLE) } as u32;
    let last_popup = unsafe { GetLastActivePopup(w) };
    let active_popup = if !last_popup.0.is_null() && last_popup != w {
        Some(window_id(last_popup))
    } else {
        None
    };
    let mut gui = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let thread_id = unsafe { GetWindowThreadProcessId(w, None) };
    let gui_info = if thread_id != 0 && unsafe { GetGUIThreadInfo(thread_id, &mut gui) }.is_ok() {
        json!({
            "active": (!gui.hwndActive.0.is_null()).then(|| window_id(gui.hwndActive)),
            "focus": (!gui.hwndFocus.0.is_null()).then(|| window_id(gui.hwndFocus)),
            "capture": (!gui.hwndCapture.0.is_null()).then(|| window_id(gui.hwndCapture)),
            "menu_owner": (!gui.hwndMenuOwner.0.is_null()).then(|| window_id(gui.hwndMenuOwner)),
            "in_menu_mode": (gui.flags.0 & GUI_INMENUMODE.0) != 0,
            "popup_menu_mode": (gui.flags.0 & GUI_POPUPMENUMODE.0) != 0,
            "system_menu_mode": (gui.flags.0 & GUI_SYSTEMMENUMODE.0) != 0,
        })
    } else {
        Value::Null
    };
    let blocked_by_owned_popup = !selected.enabled && active_popup.is_some();
    json!({
        "z_index": selected.z_index,
        "topmost": (ex_style & WS_EX_TOPMOST.0) != 0,
        "tool_window": (ex_style & WS_EX_TOOLWINDOW.0) != 0,
        "no_activate": (ex_style & WS_EX_NOACTIVATE.0) != 0,
        "popup_style": (style & WS_POPUP.0) != 0,
        "owned": !selected.owner_chain.is_empty(),
        "owner_chain_len": selected.owner_chain.len(),
        "active_owned_popup": active_popup,
        "blocked_by_owned_popup": blocked_by_owned_popup,
        "gui_thread_info": gui_info,
    })
}

/// Detect WinUI 3 / DirectComposition XAML Island child-HWND fallthrough where
/// legacy `WindowFromPoint` hits a sibling Win32 child HWND (e.g. `RichEditD2DPT`)
/// under the exact same top-level `root` window while the UIA control belongs to
/// a visible DirectComposition XAML Island child HWND composited visually above it.
pub(crate) fn same_window_xaml_island_fallthrough(
    root: HWND,
    point: [f64; 2],
    elem_hwnd: Option<HWND>,
) -> bool {
    let Some(elem_hwnd) = elem_hwnd else {
        return false;
    };
    if elem_hwnd.0.is_null()
        || !point.iter().all(|x| x.is_finite())
        || !unsafe { IsWindow(Some(elem_hwnd)) }.as_bool()
        || !unsafe { IsWindowVisible(root) }.as_bool()
    {
        return false;
    }
    let hit = unsafe {
        WindowFromPoint(POINT {
            x: point[0].round() as i32,
            y: point[1].round() as i32,
        })
    };
    if hit.0.is_null() || hit == elem_hwnd {
        return false;
    }
    if unsafe { GetAncestor(hit, GA_ROOT) } != root
        || unsafe { GetAncestor(elem_hwnd, GA_ROOT) } != root
    {
        return false;
    }
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(elem_hwnd, &mut buf) } as usize;
    if len == 0 {
        return false;
    }
    let class = String::from_utf16_lossy(&buf[..len.min(buf.len())]);
    crate::uia_semantics::is_xaml_island_host_class(&class)
}

/// Advisory per-process and owned-popup window inventory for `Observation.popups`.
/// Reports owned dialogs (including cross-process owned dialogs), active modal
/// popups, menu owners and same-PID visible top-level windows without guessing.
pub(crate) fn popups_for_scope(scope: &Scope) -> Result<Vec<Popup>> {
    let (all_windows, _complete) = windows()?;
    let displays = displays().ok();
    let target_hwnd = hwnd(&scope.window).ok();
    let active_popup_id = target_hwnd.and_then(|w| {
        let popup = unsafe { GetLastActivePopup(w) };
        (!popup.0.is_null() && popup != w).then(|| window_id(popup))
    });
    let menu_owner_id = target_hwnd.and_then(|w| {
        let thread_id = unsafe { GetWindowThreadProcessId(w, None) };
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if thread_id != 0
            && unsafe { GetGUIThreadInfo(thread_id, &mut gui) }.is_ok()
            && !gui.hwndMenuOwner.0.is_null()
        {
            Some(window_id(gui.hwndMenuOwner))
        } else {
            None
        }
    });
    let mut rows = Vec::new();
    for w in all_windows {
        if !w.visible || w.cloaked == Some(true) {
            continue;
        }
        let owned_by_target = w.owner_chain.iter().any(|k| k.window == scope.window);
        let is_active_popup = active_popup_id.as_deref() == Some(w.window.as_str());
        let is_menu_owner = menu_owner_id.as_deref() == Some(w.window.as_str());
        let same_pid = w.pid == scope.pid;
        if !same_pid && !owned_by_target && !is_active_popup && !is_menu_owner {
            continue;
        }
        let Ok(handle) = hwnd(&w.window) else {
            continue;
        };
        let style = unsafe { GetWindowLongPtrW(handle, GWL_STYLE) } as u32;
        let ex_style = unsafe { GetWindowLongPtrW(handle, GWL_EXSTYLE) } as u32;
        let is_tool = (ex_style & WS_EX_TOOLWINDOW.0) != 0;
        let is_popup_style = (style & WS_POPUP.0) != 0;
        let kind = win32_popup_kind(
            &w.class,
            owned_by_target || !w.owner_chain.is_empty(),
            is_active_popup,
            is_menu_owner,
            is_tool,
            is_popup_style,
        );
        let bounds = w.dwm_visible_frame.or(w.rectangle);
        let display = bounds.and_then(|rect| {
            displays.as_ref().and_then(|list| {
                let rects: Vec<Rect> = list.iter().map(|d| d.physical_rect).collect();
                crate::capture_policy::resolve_single_monitor_capture_rect(
                    rect,
                    is_window_maximized(handle),
                    &rects,
                )
                .and_then(|(idx, _)| serde_json::to_value(&list[idx]).ok())
            })
        });
        let relation = if is_active_popup {
            "active_modal_popup"
        } else if is_menu_owner {
            "menu_owner"
        } else if owned_by_target {
            "owned_popup"
        } else if w.window == scope.window {
            "selected_window"
        } else {
            "same_pid_window"
        };
        rows.push(Popup {
            window: Some(w.window),
            title: (!w.title.is_empty()).then_some(w.title),
            role: Some(format!("Win32:{}", w.class)),
            subrole: Some(relation.into()),
            kind: kind.into(),
            bounds: bounds.map(|r| {
                [
                    f64::from(r.x),
                    f64::from(r.y),
                    f64::from(r.width),
                    f64::from(r.height),
                ]
            }),
            display,
        });
        if rows.len() >= 32 {
            break;
        }
    }
    Ok(rows)
}
