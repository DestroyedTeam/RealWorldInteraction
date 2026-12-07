//! Portable pure-Rust window resize & state transition policies for Windows
//! (`RWI-PROP-20261208-003`). Compiled on Windows and in cross-platform tests
//! so every bounds, visibility, and state-machine branch has offline coverage.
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
        _ => true,
    };
    match action {
        WindowStateAction::Minimize => minimized,
        WindowStateAction::Maximize => !minimized && maximized && geometry_updated,
        WindowStateAction::Restore => !minimized && !maximized && geometry_updated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn select_owning_display_prefers_containment_then_largest_intersection() {
        let displays = [rect(0, 0, 1920, 1080), rect(1920, 0, 2560, 1440)];
        assert_eq!(
            select_owning_display(&displays, rect(2100, 100, 800, 600)),
            Some(1)
        );
        assert_eq!(
            select_owning_display(&displays, rect(-50, 800, 600, 400)),
            Some(0)
        );
        assert_eq!(
            select_owning_display(&displays, rect(1700, 100, 800, 600)),
            Some(1)
        );
        assert_eq!(
            select_owning_display(&displays, rect(-2000, -2000, 400, 300)),
            None
        );
    }

    #[test]
    fn validate_resize_bounds_enforces_shared_limits_and_work_area() {
        let work = rect(0, 0, 1920, 1032);
        let mon = rect(0, 0, 1920, 1080);

        assert!(
            validate_resize_within_bounds(
                WindowSize {
                    width: 64,
                    height: 64
                },
                work,
                mon
            )
            .is_ok()
        );
        assert!(
            validate_resize_within_bounds(
                WindowSize {
                    width: 1920,
                    height: 1032
                },
                work,
                mon
            )
            .is_ok()
        );
        assert_eq!(
            validate_resize_within_bounds(
                WindowSize {
                    width: 63,
                    height: 400
                },
                work,
                mon
            )
            .unwrap_err()
            .code,
            "invalid_window_size"
        );
        assert_eq!(
            validate_resize_within_bounds(
                WindowSize {
                    width: 800,
                    height: 16_385
                },
                work,
                mon
            )
            .unwrap_err()
            .code,
            "invalid_window_size"
        );
        assert_eq!(
            validate_resize_within_bounds(
                WindowSize {
                    width: 1200,
                    height: 1050
                },
                work,
                mon
            )
            .unwrap_err()
            .code,
            "resize_exceeds_display"
        );
        assert!(
            validate_resize_within_bounds(
                WindowSize {
                    width: 1200,
                    height: 1050
                },
                rect(0, 0, 0, 0),
                mon
            )
            .is_ok()
        );
        assert_eq!(
            validate_resize_within_bounds(
                WindowSize {
                    width: 800,
                    height: 600
                },
                rect(0, 0, 0, 0),
                rect(0, 0, 0, 0)
            )
            .unwrap_err()
            .code,
            "display_not_found"
        );
    }

    #[test]
    fn validate_resize_window_state_rejects_hidden_minimized_cloaked_and_maximized() {
        assert!(validate_resize_window_state(true, Some(false), false, false).is_ok());
        assert_eq!(
            validate_resize_window_state(false, Some(false), false, false)
                .unwrap_err()
                .code,
            "window_not_visible"
        );
        assert_eq!(
            validate_resize_window_state(true, Some(true), false, false)
                .unwrap_err()
                .code,
            "window_not_visible"
        );
        assert_eq!(
            validate_resize_window_state(true, None, false, false)
                .unwrap_err()
                .code,
            "window_not_visible"
        );
        assert_eq!(
            validate_resize_window_state(true, Some(false), true, false)
                .unwrap_err()
                .code,
            "window_not_visible"
        );
        assert_eq!(
            validate_resize_window_state(true, Some(false), false, true)
                .unwrap_err()
                .code,
            "window_maximized"
        );
    }

    #[test]
    fn plan_window_state_and_settle_cover_all_transitions() {
        for action in [
            WindowStateAction::Minimize,
            WindowStateAction::Maximize,
            WindowStateAction::Restore,
        ] {
            assert_eq!(
                plan_window_state(action, false, Some(false), false, false)
                    .unwrap_err()
                    .code,
                "window_not_visible"
            );
            assert_eq!(
                plan_window_state(action, true, Some(true), false, false)
                    .unwrap_err()
                    .code,
                "window_not_visible"
            );
            assert_eq!(
                plan_window_state(action, true, None, true, false)
                    .unwrap_err()
                    .code,
                "window_not_visible"
            );
        }

        assert_eq!(
            plan_window_state(WindowStateAction::Minimize, true, Some(false), false, false)
                .unwrap(),
            StateDisposition::Dispatch(ShowWindowAction::Minimize)
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Maximize, true, Some(false), false, false)
                .unwrap(),
            StateDisposition::Dispatch(ShowWindowAction::Maximize)
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Restore, true, Some(false), false, false).unwrap(),
            StateDisposition::AlreadySatisfied("already_normal")
        );

        assert_eq!(
            plan_window_state(WindowStateAction::Restore, true, Some(false), true, false).unwrap(),
            StateDisposition::Dispatch(ShowWindowAction::Restore)
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Minimize, true, Some(false), true, false).unwrap(),
            StateDisposition::AlreadySatisfied("already_minimized")
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Maximize, true, Some(false), true, false)
                .unwrap_err()
                .code,
            "window_minimized"
        );

        assert_eq!(
            plan_window_state(WindowStateAction::Maximize, true, Some(false), false, true).unwrap(),
            StateDisposition::AlreadySatisfied("already_maximized")
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Restore, true, Some(false), false, true).unwrap(),
            StateDisposition::Dispatch(ShowWindowAction::Restore)
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Minimize, true, Some(false), false, true).unwrap(),
            StateDisposition::Dispatch(ShowWindowAction::Minimize)
        );

        let normal_rect = Some(rect(20, 20, 1280, 840));
        let max_rect = Some(rect(-8, -8, 3616, 2102));
        assert!(state_transition_settled(
            WindowStateAction::Minimize,
            true,
            false,
            normal_rect,
            normal_rect
        ));
        assert!(!state_transition_settled(
            WindowStateAction::Minimize,
            false,
            false,
            normal_rect,
            normal_rect
        ));
        // Live Win11 regression: IsZoomed flips before GetWindowRect updates -> not settled yet.
        assert!(!state_transition_settled(
            WindowStateAction::Maximize,
            false,
            true,
            normal_rect,
            normal_rect
        ));
        assert!(state_transition_settled(
            WindowStateAction::Maximize,
            false,
            true,
            normal_rect,
            max_rect
        ));
        assert!(!state_transition_settled(
            WindowStateAction::Maximize,
            true,
            true,
            normal_rect,
            max_rect
        ));
        assert!(!state_transition_settled(
            WindowStateAction::Restore,
            false,
            false,
            max_rect,
            max_rect
        ));
        assert!(state_transition_settled(
            WindowStateAction::Restore,
            false,
            false,
            max_rect,
            normal_rect
        ));
        assert!(!state_transition_settled(
            WindowStateAction::Restore,
            true,
            false,
            max_rect,
            normal_rect
        ));
        assert!(!state_transition_settled(
            WindowStateAction::Restore,
            false,
            true,
            max_rect,
            normal_rect
        ));
    }
}
