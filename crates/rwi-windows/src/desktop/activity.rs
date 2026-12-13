//! Live desktop activity, foreground tuple, window hierarchy and popup discovery.
use super::*;
use crate::integrity_policy::win32_popup_kind;
use rwi_core::{ForegroundState, Popup, Scope};
use serde_json::{Value, json};
use std::time::Instant;
use windows::Win32::{
    System::SystemInformation::GetTickCount64,
    UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
};

/// Bounded pre-dispatch window responsiveness probe (`RWI-PROP-20261213-002`):
/// fast-fails via `IsHungAppWindow` and verifies the target UI message loop via
/// bounded `SendMessageTimeoutW(WM_NULL, <= 150ms)`. Honors both operation
/// `dispatch_budget` and optional monotonic `grant_deadline` before and after
/// the probe so grant/lease/operation expiry is never masked as
/// `window_unresponsive`, and never queues input.
pub(crate) fn ensure_window_responsive_within(
    w: HWND,
    window: &str,
    grant_deadline: Option<Instant>,
) -> Result<()> {
    use crate::window_ready_policy::{
        ResponsiveProbe, WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS, check_window_responsive,
        classify_window_responsiveness,
    };

    checkpoint("windows_before_responsive_probe")?;
    let grant_cap_ms = match grant_deadline {
        Some(deadline) => {
            let rem_ms = deadline
                .checked_duration_since(Instant::now())
                .map_or(0, |d| {
                    d.as_millis()
                        .min(u128::from(WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS))
                        as u32
                });
            if rem_ms == 0 {
                return Err(fault(
                    "input_grant_expired",
                    "Allocated monotonic deadline passed before responsiveness probe; no input.",
                ));
            }
            Some(rem_ms)
        }
        None => None,
    };
    if unsafe { IsHungAppWindow(w) }.as_bool() {
        let probe = classify_window_responsiveness(true, None);
        return check_window_responsive(window, false, probe.as_str(), None);
    }
    let mut cap_ms = match rwi_core::operation::dispatch_budget() {
        Ok(rem) => {
            let ms = rem
                .as_millis()
                .min(u128::from(WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS)) as u32;
            if ms == 0 {
                return Err(fault(
                    "lease_expired_during_dispatch",
                    "Original dispatch deadline expired before responsiveness probe; no input.",
                ));
            }
            ms
        }
        Err(err) if err.code == "dispatch_budget_unavailable" => WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS,
        Err(err) => return Err(err),
    };
    if let Some(caller_ms) = grant_cap_ms {
        cap_ms = cap_ms.min(caller_ms);
    }
    let send_ok = {
        let _call = native_call("windows_wm_null_responsive_probe")?;
        let mut msg_result = 0usize;
        unsafe {
            SendMessageTimeoutW(
                w,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                cap_ms,
                Some(&mut msg_result),
            )
        }
    };
    checkpoint("windows_after_responsive_probe")?;
    if grant_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        return Err(fault(
            "input_grant_expired",
            "Allocated monotonic deadline passed during responsiveness probe; no input.",
        ));
    }
    let probe = classify_window_responsiveness(false, Some(send_ok.0 != 0));
    check_window_responsive(
        window,
        probe == ResponsiveProbe::Responsive,
        probe.as_str(),
        Some(cap_ms),
    )
}

pub(crate) fn ensure_window_responsive(w: HWND, window: &str) -> Result<()> {
    ensure_window_responsive_within(w, window, None)
}

/// Elapsed seconds since the last physical HID event in this interactive session.
pub(crate) fn seconds_since_user_input() -> Option<f64> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
        return None;
    }
    let now_tick = unsafe { GetTickCount64() } as u32;
    let delta_ms = now_tick.wrapping_sub(info.dwTime);
    Some(f64::from(delta_ms) / 1000.0)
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
                list.iter()
                    .find(|d| d.physical_rect.contains(rect))
                    .and_then(|d| serde_json::to_value(d).ok())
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
