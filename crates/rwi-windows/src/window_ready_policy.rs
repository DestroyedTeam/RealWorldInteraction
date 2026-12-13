//! Portable pre-dispatch window-readiness and SendInput failure/cleanup policies
//! (`RWI-TICKET-20261208-013` & `RWI-TICKET-20261208-014`).
use rwi_core::{Fault, Result, fault};
use serde_json::json;

/// Bounded timeout (ms) for pre-dispatch `SendMessageTimeoutW(WM_NULL)` window
/// responsiveness probes (`RWI-PROP-20261213-002`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS: u32 = 150;

/// Win32 `ERROR_ACCESS_DENIED` (`5`) returned by `GetLastError()` when UIPI
/// blocks a Medium-IL `SendMessageTimeoutW(WM_NULL)` probe to a High-IL window.
pub(crate) const WIN32_ERROR_ACCESS_DENIED: u32 = 5;

/// Win32 `ERROR_INVALID_WINDOW_HANDLE` (`1400`) returned by `GetLastError()`
/// when the target HWND was destroyed before `SendMessageTimeoutW(WM_NULL)`.
pub(crate) const WIN32_ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;

/// Win32 `ERROR_TIMEOUT` (`1460`) returned by `GetLastError()` when
/// `SendMessageTimeoutW` times out (`P2-1` / `RWI-TICKET-20261213-013`).
pub(crate) const WIN32_ERROR_TIMEOUT: u32 = 1460;

/// Outcome of the two-step pre-dispatch window responsiveness probe
/// (`IsHungAppWindow` fast-fail + bounded `SendMessageTimeoutW(WM_NULL)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResponsiveProbe {
    Responsive,
    IsHungAppWindow,
    UipiAccessDenied,
    InvalidWindowHandle,
    WmNullTimeout,
    WmNullError,
}

impl ResponsiveProbe {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Responsive => "responsive",
            Self::IsHungAppWindow => "IsHungAppWindow",
            Self::UipiAccessDenied => "SendMessageTimeoutW(WM_NULL)_uipi_access_denied",
            Self::InvalidWindowHandle => "SendMessageTimeoutW(WM_NULL)_invalid_window_handle",
            Self::WmNullTimeout => "SendMessageTimeoutW(WM_NULL)",
            Self::WmNullError => "SendMessageTimeoutW(WM_NULL)_error",
        }
    }
}

/// Pure-Rust responsiveness combiner (`RWI-PROP-20261213-002`, `RWI-TICKET-20261213-013`,
/// `AUDIT-20261213-021` P1-1, `AUDIT-20261213-023` P2-1): short-circuits on
/// `is_hung == true`; when `SendMessageTimeoutW` returns 0, distinguishes UIPI
/// `ERROR_ACCESS_DENIED (5)`, destroyed `ERROR_INVALID_WINDOW_HANDLE (1400)`,
/// and timeout (`ERROR_TIMEOUT = 1460` or `0`/`None`) from other Win32 errors.
pub(crate) fn classify_window_responsiveness(
    is_hung: bool,
    wm_null_acked: Option<bool>,
    win32_error: Option<u32>,
) -> ResponsiveProbe {
    if is_hung {
        ResponsiveProbe::IsHungAppWindow
    } else if wm_null_acked == Some(true) {
        ResponsiveProbe::Responsive
    } else if win32_error == Some(WIN32_ERROR_ACCESS_DENIED) {
        ResponsiveProbe::UipiAccessDenied
    } else if win32_error == Some(WIN32_ERROR_INVALID_WINDOW_HANDLE) {
        ResponsiveProbe::InvalidWindowHandle
    } else if matches!(win32_error, None | Some(0) | Some(WIN32_ERROR_TIMEOUT)) {
        ResponsiveProbe::WmNullTimeout
    } else {
        ResponsiveProbe::WmNullError
    }
}

/// Reject input/hotkey dispatch with `uipi_blocked` when UIPI refuses `WM_NULL`
/// (`ERROR_ACCESS_DENIED = 5`), `window_gone` when the HWND was destroyed
/// (`ERROR_INVALID_WINDOW_HANDLE = 1400`), or `window_unresponsive` (zero
/// events queued) when the target window is hung or fails a bounded `WM_NULL`
/// probe. `timeout_ms` records the actual effective `SendMessageTimeoutW`
/// timeout used (`None` when fast-failed by `IsHungAppWindow`).
pub(crate) fn check_window_responsive(
    window: &str,
    responsive: bool,
    probe: &str,
    timeout_ms: Option<u32>,
    win32_error: Option<u32>,
) -> Result<()> {
    if !responsive {
        if win32_error == Some(WIN32_ERROR_ACCESS_DENIED)
            || probe == ResponsiveProbe::UipiAccessDenied.as_str()
        {
            let mut err = fault(
                "uipi_blocked",
                "Windows UIPI denied cross-integrity probe to an elevated target window; zero input events were queued. Run at matching privilege or escalate to the user.",
            );
            err.diagnostic = Some(Box::new(json!({
                "window": window,
                "uipi_blocked": true,
                "probe": probe,
                "timeout_ms": timeout_ms,
                "win32_error": win32_error,
                "input_sent": false,
                "replay_allowed": false,
            })));
            return Err(err);
        }
        if win32_error == Some(WIN32_ERROR_INVALID_WINDOW_HANDLE)
            || probe == ResponsiveProbe::InvalidWindowHandle.as_str()
        {
            let mut err = fault(
                "window_gone",
                "Target window handle is no longer valid (ERROR_INVALID_WINDOW_HANDLE); zero input events were queued. Discover and bind a live window before retrying.",
            );
            err.diagnostic = Some(Box::new(json!({
                "window": window,
                "window_gone": true,
                "probe": probe,
                "timeout_ms": timeout_ms,
                "win32_error": win32_error,
                "input_sent": false,
                "replay_allowed": false,
            })));
            return Err(err);
        }
        let mut err = fault(
            "window_unresponsive",
            "Target window is hung or did not respond to a bounded responsiveness probe; zero input events were queued. Wait for the window to recover, then reobserve before retrying with a fresh request_id.",
        );
        err.diagnostic = Some(Box::new(json!({
            "window": window,
            "responsive": false,
            "probe": probe,
            "timeout_ms": timeout_ms,
            "win32_error": win32_error,
            "input_sent": false,
            "replay_allowed": false,
        })));
        return Err(err);
    }
    Ok(())
}

/// Portable orchestration for `ensure_window_responsive_within`
/// (`RWI-TICKET-20261213-012` B2 + `RWI-TICKET-20261213-013` P2-1):
/// checks `checkpoint`, `grant_deadline`, and cooperative `dispatch_budget`
/// BEFORE `IsHungAppWindow`, bounds `WM_NULL` by the minimum remaining budget,
/// and re-checks `checkpoint`, `dispatch_budget` (when active), and
/// `grant_deadline` AFTER `WM_NULL` so lease/grant expiry is never masked as
/// `window_unresponsive`.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn run_window_responsive_probe(
    window: &str,
    mut check_point: impl FnMut(&'static str) -> Result<()>,
    mut grant_remaining_ms: impl FnMut() -> Option<u32>,
    mut read_dispatch_budget: impl FnMut() -> Result<std::time::Duration>,
    mut is_hung: impl FnMut() -> bool,
    mut probe_wm_null: impl FnMut(u32) -> Result<(bool, Option<u32>)>,
) -> Result<()> {
    check_point("windows_before_responsive_probe")?;
    let grant_cap_ms = match grant_remaining_ms() {
        Some(0) => {
            return Err(fault(
                "input_grant_expired",
                "Allocated monotonic deadline passed before responsiveness probe; no input.",
            ));
        }
        other => other,
    };
    let (has_dispatch_budget, mut cap_ms) = match read_dispatch_budget() {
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
            (true, ms)
        }
        Err(err) if err.code == "dispatch_budget_unavailable" => {
            (false, WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS)
        }
        Err(err) => return Err(err),
    };
    if let Some(caller_ms) = grant_cap_ms {
        cap_ms = cap_ms.min(caller_ms);
    }
    if is_hung() {
        let probe = classify_window_responsiveness(true, None, None);
        return check_window_responsive(window, false, probe.as_str(), None, None);
    }
    let (acked, win32_error) = probe_wm_null(cap_ms)?;
    check_point("windows_after_responsive_probe")?;
    if has_dispatch_budget {
        let _ = read_dispatch_budget()?;
    }
    if grant_remaining_ms() == Some(0) {
        return Err(fault(
            "input_grant_expired",
            "Allocated monotonic deadline passed during responsiveness probe; no input.",
        ));
    }
    let probe = classify_window_responsiveness(false, Some(acked), win32_error);
    check_window_responsive(
        window,
        probe == ResponsiveProbe::Responsive,
        probe.as_str(),
        Some(cap_ms),
        win32_error,
    )
}

/// Reject foreground hotkeys when the target window is disabled (`!IsWindowEnabled`)
/// or blocked by an active owned popup (`GetLastActivePopup != hwnd`).
pub(crate) fn check_hotkey_foreground_ready(
    window: &str,
    enabled: bool,
    active_owned_popup: Option<&str>,
) -> Result<()> {
    if !enabled || active_owned_popup.is_some() {
        let mut err = fault(
            "window_disabled_or_modal_blocked",
            if !enabled {
                "Foreground window is disabled (for example by an owned modal dialog); inspect active_owned_popup before sending hotkeys."
            } else {
                "Foreground window has an active owned popup; inspect or bind the popup before sending hotkeys."
            },
        );
        err.diagnostic = Some(Box::new(json!({
            "window": window,
            "enabled": enabled,
            "active_owned_popup": active_owned_popup,
            "blocked_by_owned_popup": active_owned_popup.is_some(),
        })));
        return Err(err);
    }
    Ok(())
}

/// Reject native UIA semantic actions when the bound window is disabled
/// (`!IsWindowEnabled`), without touching `SendInput` or UIA mutation.
pub(crate) fn check_semantic_window_enabled(window: &str, enabled: bool) -> Result<()> {
    if !enabled {
        let mut err = fault(
            "window_disabled",
            "Target window is disabled (for example by a modal dialog); no native UIA action dispatched.",
        );
        err.diagnostic = Some(Box::new(json!({
            "window": window,
            "enabled": false,
        })));
        return Err(err);
    }
    Ok(())
}

/// Only post release-only cleanup events when at least one input event was
/// inserted (`inserted > 0`). When `inserted == 0`, zero events entered the OS
/// input stream so posting synthetic key-up/button-up cleanup is skipped.
pub(crate) fn should_post_release_cleanup(inserted: u32, release_len: usize) -> bool {
    inserted > 0 && release_len > 0
}

/// Only post synthetic `MOUSEEVENTF_LEFTUP` during drag release cleanup when
/// `press_left` actually inserted at least one event into the OS input stream
/// (`RWI-TICKET-20261209-015`). When `press_left` failed before `SendInput` or
/// `SendInput` returned `0`, skipping `LEFTUP` avoids injecting an orphan click
/// release.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn should_release_drag_left(left_press_dispatched: bool) -> bool {
    left_press_dispatched
}

/// Build an `input_partial_unconfirmed` fault carrying `win32_error` from
/// `GetLastError()`, optional `release_win32_error` if cleanup short-wrote, and
/// exact insertion/cleanup counts. Never authorizes replay.
pub(crate) fn sendinput_partial_fault(
    kind: &str,
    inserted: u32,
    requested: usize,
    released: u32,
    release_requested: usize,
    win32_error: u32,
    release_win32_error: Option<u32>,
) -> Fault {
    let release_cleanup_attempted = should_post_release_cleanup(inserted, release_requested);
    let release_suffix = match release_win32_error {
        Some(code) => format!(" (release_win32_error={code})"),
        None => String::new(),
    };
    let mut err = fault(
        "input_partial_unconfirmed",
        &format!(
            "{kind} inserted {inserted}/{requested} events (win32_error={win32_error}); release-only cleanup inserted {released}/{release_requested}{release_suffix}. Effect and UIPI cause are not inferred. No replay."
        ),
    );
    err.diagnostic = Some(Box::new(json!({
        "win32_error": win32_error,
        "release_win32_error": release_win32_error,
        "inserted": inserted,
        "requested": requested,
        "release_cleanup_attempted": release_cleanup_attempted,
        "released": released,
        "release_requested": release_requested,
        "replay_allowed": false,
    })));
    err
}

/// Build a `drag_release_unconfirmed` fault carrying `win32_error`.
pub(crate) fn drag_release_fault(win32_error: u32) -> Fault {
    let mut err = fault(
        "drag_release_unconfirmed",
        &format!(
            "SendInput did not acknowledge the release (win32_error={win32_error}); inspect native state, never replay."
        ),
    );
    err.diagnostic = Some(Box::new(json!({
        "win32_error": win32_error,
        "replay_allowed": false,
    })));
    err
}

#[cfg(test)]
mod tests;
