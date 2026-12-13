//! Portable pure-Rust window resize & state transition policies for Windows
//! (`RWI-PROP-20261208-003` & `AUDIT-20261208-002` C1). Compiled on Windows
//! and in cross-platform tests so every bounds, visibility, UWP identity,
//! UIPI, epoch-matching, monitor-freshness, async-settle, and state-machine
//! branch has offline coverage.
use crate::uia_semantics::is_excluded_wechat_process;
use rwi_core::{Result, WindowSize, WindowStateAction, fault};
use rwi_imaging::Rect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShowWindowAction {
    Minimize,
    Maximize,
    Restore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StateDisposition {
    AlreadySatisfied(&'static str),
    Dispatch(ShowWindowAction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct WindowEpochSnapshot<'a> {
    pub window: &'a str,
    pub pid: u32,
    pub process_created: Option<u64>,
    pub native_epoch: Option<&'a str>,
    pub class: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct UwpCoreWindowAttestation {
    pub core_hwnd: isize,
    pub core_pid: u32,
    pub core_birth: u64,
    pub image_path: String,
    pub aumid: Option<String>,
}

/// Returns `true` when `path_or_name` refers to the Windows UWP host binary
/// `ApplicationFrameHost.exe` (full path or basename, case-insensitive).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_application_frame_host_path(path_or_name: &str) -> bool {
    let trimmed = path_or_name.trim();
    let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed);
    file.eq_ignore_ascii_case("applicationframehost.exe")
        || file.eq_ignore_ascii_case("applicationframehost")
}

/// Verify that two top-level window observations share the exact same HWND, PID,
/// process birth timestamp, native epoch digest, and window class, and (when
/// provided) match the kernel-pinned host process birth timestamp.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn verify_window_epoch_match(
    expected: &WindowEpochSnapshot<'_>,
    actual: &WindowEpochSnapshot<'_>,
    pinned_host_birth: Option<u64>,
) -> Result<()> {
    let Some(expected_birth) = expected.process_created else {
        return Err(fault(
            "window_epoch_changed",
            "Target process creation epoch is unavailable; reobserve.",
        ));
    };
    let Some(expected_epoch) = expected.native_epoch.filter(|s| !s.is_empty()) else {
        return Err(fault(
            "window_epoch_changed",
            "Target native window epoch is unavailable; reobserve.",
        ));
    };
    let birth_matches_pin = pinned_host_birth.is_none_or(|b| b == expected_birth);
    if actual.window != expected.window
        || actual.pid != expected.pid
        || actual.process_created != Some(expected_birth)
        || actual.native_epoch != Some(expected_epoch)
        || actual.class != expected.class
        || !birth_matches_pin
    {
        return Err(fault(
            "window_epoch_changed",
            "Target HWND/PID/birth/class epoch changed before dispatch; reobserve.",
        ));
    }
    Ok(())
}

/// Verify that a hosted UWP `Windows.UI.Core.CoreWindow` still has the exact same
/// child HWND, PID, process birth timestamp, full executable path, and AUMID.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn verify_uwp_core_window_match(
    expected: &UwpCoreWindowAttestation,
    live: Option<&UwpCoreWindowAttestation>,
) -> Result<()> {
    let Some(live) = live else {
        return Err(fault(
            "window_epoch_changed",
            "Hosted UWP CoreWindow disappeared or could not be re-attested; reobserve.",
        ));
    };
    let aumid_matches = match (expected.aumid.as_deref(), live.aumid.as_deref()) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (None, None) => true,
        _ => false,
    };
    if live.core_hwnd == 0
        || live.core_pid == 0
        || live.core_hwnd != expected.core_hwnd
        || live.core_pid != expected.core_pid
        || live.core_birth != expected.core_birth
        || !live.image_path.eq_ignore_ascii_case(&expected.image_path)
        || !aumid_matches
    {
        return Err(fault(
            "window_epoch_changed",
            "Hosted UWP CoreWindow HWND/PID/birth/image identity changed; reobserve.",
        ));
    }
    Ok(())
}

/// Fail-closed UIPI compatibility gate for window geometry mutations.
/// Rejects both proven UIPI blocks (`Some(true)`) AND unknown/failed probes (`None`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn validate_uipi_facts(
    uipi_blocked: Option<bool>,
    probe_error: Option<&str>,
) -> Result<()> {
    match uipi_blocked {
        Some(false) => Ok(()),
        Some(true) => Err(fault(
            "uipi_integrity_mismatch",
            "Target window runs at a higher Windows Integrity Level than rwi-agent; UIPI blocks geometry mutation.",
        )),
        None => {
            let msg = match probe_error.map(str::trim).filter(|s| !s.is_empty()) {
                Some(err) => format!(
                    "Could not attest UIPI integrity compatibility ({err}); refusing window geometry mutation."
                ),
                None => "Could not attest UIPI integrity compatibility; refusing window geometry mutation.".to_owned(),
            };
            Err(fault("target_uipi_unknown", &msg))
        }
    }
}

/// Fail-closed process identity & 0-WeChat exclusion gate for window geometry mutations.
///
/// - Any WeChat/WeWork/WeCom match in `owner_name`, `host_image_path`,
///   `hosted_uwp_image_path`, or `hosted_uwp_aumid` fails closed with `target_excluded`.
/// - An unreadable/blank `host_image_path` fails closed with `target_identity_unavailable`.
/// - When `host_image_path` is `ApplicationFrameHost.exe`, a distinct non-empty,
///   non-excluded `hosted_uwp_image_path` MUST be attested; unresolved UWP hosts
///   fail closed with `target_identity_unavailable`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn validate_window_process_identity(
    owner_name: Option<&str>,
    host_image_path: Option<&str>,
    hosted_uwp_image_path: Option<&str>,
    hosted_uwp_aumid: Option<&str>,
) -> Result<()> {
    if owner_name.is_some_and(is_excluded_wechat_process)
        || hosted_uwp_aumid.is_some_and(is_excluded_wechat_process)
    {
        return Err(fault(
            "target_excluded",
            "Window belongs to an excluded process; refusing window geometry mutation.",
        ));
    }
    let Some(host_path) = host_image_path.map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(fault(
            "target_identity_unavailable",
            "Could not attest target process image path; refusing window geometry mutation.",
        ));
    };
    if is_excluded_wechat_process(host_path) {
        return Err(fault(
            "target_excluded",
            "Window belongs to an excluded process; refusing window geometry mutation.",
        ));
    }
    if is_application_frame_host_path(host_path) {
        let Some(core_path) = hosted_uwp_image_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return Err(fault(
                "target_identity_unavailable",
                "Could not attest hosted UWP CoreWindow process behind ApplicationFrameHost.exe; refusing window geometry mutation.",
            ));
        };
        if is_application_frame_host_path(core_path) {
            return Err(fault(
                "target_identity_unavailable",
                "Hosted UWP process resolved back to ApplicationFrameHost.exe; refusing window geometry mutation.",
            ));
        }
        if is_excluded_wechat_process(core_path) {
            return Err(fault(
                "target_excluded",
                "Hosted UWP CoreWindow belongs to an excluded process; refusing window geometry mutation.",
            ));
        }
    } else if hosted_uwp_image_path.is_some_and(is_excluded_wechat_process) {
        return Err(fault(
            "target_excluded",
            "Window belongs to an excluded process; refusing window geometry mutation.",
        ));
    }
    Ok(())
}

/// Select the owning display for `window`: prefers exact full containment,
/// falling back to the display with the largest positive intersection area so
/// windows partially clipped at a screen edge can still be resized cleanly.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn select_owning_display(displays: &[Rect], window: Rect) -> Option<usize> {
    if let Some(exact) = displays.iter().position(|d| d.contains(window)) {
        return Some(exact);
    }
    let wx0 = i64::from(window.x);
    let wy0 = i64::from(window.y);
    let wx1 = wx0 + i64::from(window.width);
    let wy1 = wy0 + i64::from(window.height);
    displays
        .iter()
        .enumerate()
        .filter_map(|(idx, d)| {
            let dx0 = i64::from(d.x);
            let dy0 = i64::from(d.y);
            let dx1 = dx0 + i64::from(d.width);
            let dy1 = dy0 + i64::from(d.height);
            let iw = (wx1.min(dx1) - wx0.max(dx0)).max(0);
            let ih = (wy1.min(dy1) - wy0.max(dy0)).max(0);
            let area = iw.saturating_mul(ih);
            (area > 0).then_some((area, idx))
        })
        .max_by_key(|(area, _)| *area)
        .map(|(_, idx)| idx)
}

/// Validate window visibility/state preconditions before resizing via `SetWindowPos`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn validate_resize_window_state(
    visible: bool,
    cloaked: Option<bool>,
    minimized: bool,
    maximized: bool,
) -> Result<()> {
    if !visible || minimized || cloaked != Some(false) {
        return Err(fault(
            "window_not_visible",
            "Target window is hidden, minimized, or cloaked; restore it explicitly before resizing.",
        ));
    }
    if maximized {
        return Err(fault(
            "window_maximized",
            "Target window is maximized; call computer.window_state(state='restore') before resizing.",
        ));
    }
    Ok(())
}

/// Validate requested physical-pixel window size against shared edge limits and
/// the owning monitor work area (falling back to full monitor bounds only if
/// `work_area` is degenerate).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn validate_resize_within_bounds(
    size: WindowSize,
    work_area: Rect,
    monitor_rect: Rect,
) -> Result<()> {
    size.validate()?;
    let limit = if work_area.width > 0 && work_area.height > 0 {
        work_area
    } else if monitor_rect.width > 0 && monitor_rect.height > 0 {
        monitor_rect
    } else {
        return Err(fault(
            "display_not_found",
            "Owning display bounds are unavailable; nothing was resized.",
        ));
    };
    if size.width > limit.width || size.height > limit.height {
        return Err(fault(
            "resize_exceeds_display",
            "Requested window size exceeds the owning display work area in PMv2 physical pixels; nothing was resized.",
        ));
    }
    Ok(())
}

/// Re-validate owning display bounds immediately before `SetWindowPos` so a window
/// moving onto a different monitor or experiencing a work-area change never dispatches
/// against stale bounds.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn validate_resize_monitor_freshness(
    size: WindowSize,
    initial_work_area: Rect,
    initial_monitor_rect: Rect,
    initial_device: &str,
    live_work_area: Rect,
    live_monitor_rect: Rect,
    live_device: &str,
) -> Result<()> {
    validate_resize_within_bounds(size, live_work_area, live_monitor_rect)?;
    if live_work_area != initial_work_area
        || live_monitor_rect != initial_monitor_rect
        || live_device != initial_device
    {
        return Err(fault(
            "window_monitor_changed",
            "Target window moved to another display or work area changed immediately before resize; reobserve.",
        ));
    }
    Ok(())
}

/// Returns true once read-only observed geometry reflects an async `SWP_ASYNCWINDOWPOS`
/// resize (either matching `requested` exactly, or changing size when an app clamps
/// via `WM_GETMINMAXINFO`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn resize_transition_settled(
    before: Rect,
    after: Option<Rect>,
    requested: WindowSize,
) -> bool {
    let Some(after) = after else {
        return false;
    };
    if after.width == requested.width && after.height == requested.height {
        return true;
    }
    (before.width != requested.width || before.height != requested.height)
        && (after.width != before.width || after.height != before.height)
}

/// Returns true once read-only observed geometry reflects an async
/// `SWP_ASYNCWINDOWPOS` move (either matching `target_origin` exactly, or
/// moving to a different origin when an app clamps via `WM_WINDOWPOSCHANGING`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn move_transition_settled(
    before: Rect,
    after: Option<Rect>,
    target_origin: [i32; 2],
) -> bool {
    let Some(after) = after else {
        return false;
    };
    if after.x == target_origin[0] && after.y == target_origin[1] {
        return true;
    }
    (before.x != target_origin[0] || before.y != target_origin[1])
        && (after.x != before.x || after.y != before.y)
}

/// Run bounded read-only settle polling AFTER `SetWindowPos` succeeded
/// (`AUDIT-20261213-023` P1-1). Never returns `Err` on dispatch-budget expiry
/// or cancellation (since the move was already dispatched, throwing here would
/// flip the receipt to `uncertain` and fence the Windows input domain). Always
/// computes `settled` exclusively from the final same-identity observation so
/// `after == None` or a late regression forces `settled == false`.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn poll_move_settle<T>(
    before: Rect,
    target_origin: [i32; 2],
    max_timeout: std::time::Duration,
    poll_step: std::time::Duration,
    mut read_budget: impl FnMut() -> Result<std::time::Duration>,
    mut check_point: impl FnMut(&'static str) -> Result<()>,
    mut observe_same_identity: impl FnMut() -> Option<(Rect, T)>,
    mut sleep: impl FnMut(std::time::Duration),
) -> (bool, Option<(Rect, T)>) {
    let settle_cap = match read_budget() {
        Ok(rem) => rem.min(max_timeout),
        Err(err) if err.code == "dispatch_budget_unavailable" => max_timeout,
        Err(_) => std::time::Duration::ZERO,
    };
    let start = std::time::Instant::now();
    while start.elapsed() < settle_cap {
        if check_point("windows_move_window_settle").is_err() {
            break;
        }
        match read_budget() {
            Ok(rem) if !rem.is_zero() => {}
            Err(err) if err.code == "dispatch_budget_unavailable" => {}
            _ => break,
        }
        let Some((live_rect, _)) = observe_same_identity() else {
            break;
        };
        if move_transition_settled(before, Some(live_rect), target_origin) {
            break;
        }
        let remaining = settle_cap.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            break;
        }
        sleep(poll_step.min(remaining));
    }
    let final_obs = observe_same_identity();
    let settled = move_transition_settled(
        before,
        final_obs.as_ref().map(|(rect, _)| *rect),
        target_origin,
    );
    (settled, final_obs)
}

/// Decide whether a `computer.window_state` request should fail closed,
/// short-circuit as already satisfied, or dispatch a single `ShowWindowAsync`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn plan_window_state(
    action: WindowStateAction,
    visible: bool,
    cloaked: Option<bool>,
    minimized: bool,
    maximized: bool,
) -> Result<StateDisposition> {
    if !visible || cloaked != Some(false) {
        return Err(fault(
            "window_not_visible",
            "Target window is hidden or cloaked; refusing to change window state.",
        ));
    }
    match action {
        WindowStateAction::Minimize => {
            if minimized {
                Ok(StateDisposition::AlreadySatisfied("already_minimized"))
            } else {
                Ok(StateDisposition::Dispatch(ShowWindowAction::Minimize))
            }
        }
        WindowStateAction::Maximize => {
            if minimized {
                return Err(fault(
                    "window_minimized",
                    "Target window is minimized; call computer.window_state(state='restore') before maximizing.",
                ));
            }
            if maximized {
                Ok(StateDisposition::AlreadySatisfied("already_maximized"))
            } else {
                Ok(StateDisposition::Dispatch(ShowWindowAction::Maximize))
            }
        }
        WindowStateAction::Restore => {
            if !minimized && !maximized {
                Ok(StateDisposition::AlreadySatisfied("already_normal"))
            } else {
                Ok(StateDisposition::Dispatch(ShowWindowAction::Restore))
            }
        }
    }
}

/// Returns true once read-only OS window flags AND observed geometry reflect
/// the requested transition. Requiring `after_rect != before_rect` on maximize
/// and restore guards against the Win32 DWM race where `IsZoomed` flips before
/// `GetWindowRect` finishes updating asynchronously after `ShowWindowAsync`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn state_transition_settled(
    action: WindowStateAction,
    minimized: bool,
    maximized: bool,
    before_rect: Option<Rect>,
    after_rect: Option<Rect>,
) -> bool {
    let geometry_updated = match (before_rect, after_rect) {
        (Some(before), Some(after)) => after != before,
        _ => false,
    };
    match action {
        WindowStateAction::Minimize => minimized,
        WindowStateAction::Maximize => !minimized && maximized && geometry_updated,
        WindowStateAction::Restore => !minimized && !maximized && geometry_updated,
    }
}

#[cfg(test)]
mod attestation_tests;
#[cfg(test)]
mod tests;
