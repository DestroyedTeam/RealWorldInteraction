//! Pure-Rust policy, geometry, WeChat exclusion, and convergence rules for
//! macOS `computer.resize_window` and `computer.window_state`
//! (`RWI-PROP-20261208-003`, `AUDIT-20261208-002` B2 & B4).
use super::chromium_ax;
use crate::native::{Display, Rect};
use rwi_core::{Result, WindowSize, WindowStateAction, fault};
use std::path::Path;

const FALLBACK_MENU_BAR_INSET_PT: f64 = 38.0;
const WORK_AREA_MATCH_TOLERANCE_PT: f64 = 4.0;
const VISIBLE_FRAME_CONTAINMENT_TOLERANCE_PT: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StatePlan {
    DispatchMinimize,
    DispatchMaximize,
    DispatchRestoreMinimized,
    DispatchRestoreMaximized,
    AlreadySatisfied(&'static str),
}

/// Fail-closed zero-pre-IPC WeChat/WeCom & executable-path gate matching
/// Windows `window_ops.rs` (`target_excluded` / `target_identity_unavailable`).
pub(super) fn check_process_allowed_for_geometry(
    exec_path: Option<&Path>,
    bundle_id: Option<&str>,
    localized_name: Option<&str>,
    owner_name: Option<&str>,
) -> Result<()> {
    if owner_name.is_some_and(chromium_ax::is_excluded_name) {
        return Err(fault(
            "target_excluded",
            "Target process is excluded from native automation; zero AX IPC sent.",
        ));
    }
    let Some(path) = exec_path else {
        return Err(fault(
            "target_identity_unavailable",
            "Target process executable path could not be verified before native accessibility access; zero AX IPC sent.",
        ));
    };
    if chromium_ax::precheck_process_allowed(Some(path), bundle_id, localized_name).is_none() {
        return Err(fault(
            "target_excluded",
            "Target process is excluded from native automation; zero AX IPC sent.",
        ));
    }
    Ok(())
}

/// Select the unrotated active display uniquely owning `rect` (`AUDIT-20261213-020` P2-1):
/// prefers exact full containment; otherwise accepts an edge-clipped window ONLY when
/// it intersects exactly ONE active display (unrotated). Windows spanning two or more
/// displays fail closed (`None`) so cross-display drift can never bypass `authorized_display`.
pub(crate) fn display_for_window(displays: &[Display], rect: Rect) -> Option<&Display> {
    if !rect.valid() {
        return None;
    }
    if let Some(exact) = crate::native::containing_display(displays, rect) {
        return Some(exact);
    }
    let mut intersecting = displays.iter().filter(|d| {
        let ix0 = rect.x.max(d.rect.x);
        let iy0 = rect.y.max(d.rect.y);
        let ix1 = (rect.x + rect.w).min(d.rect.x + d.rect.w);
        let iy1 = (rect.y + rect.h).min(d.rect.y + d.rect.h);
        (ix1 - ix0) > 0.0 && (iy1 - iy0) > 0.0
    });
    let only = intersecting.next()?;
    if intersecting.next().is_some() {
        return None;
    }
    (only.rotation.abs() < 0.01 && only.rect.w > 0.0 && only.rect.h > 0.0).then_some(only)
}

/// Convert AppKit `NSScreen.visibleFrame` (bottom-left origin relative to
/// primary display bottom-left) into CoreGraphics/AX top-left desktop points.
pub(super) fn visible_frame_to_cg_top_left(
    primary_height: f64,
    ns_x: f64,
    ns_y: f64,
    ns_w: f64,
    ns_h: f64,
    display_rect: Rect,
) -> Option<Rect> {
    if !primary_height.is_finite()
        || primary_height <= 0.0
        || ![ns_x, ns_y, ns_w, ns_h].into_iter().all(f64::is_finite)
    {
        return None;
    }
    let min_edge = f64::from(rwi_core::window_geometry::MIN_WINDOW_EDGE_PT);
    if ns_w < min_edge || ns_h < min_edge {
        return None;
    }
    let rect = Rect {
        x: ns_x,
        y: primary_height - (ns_y + ns_h),
        w: ns_w,
        h: ns_h,
    };
    let tol = VISIBLE_FRAME_CONTAINMENT_TOLERANCE_PT;
    if rect.x + tol < display_rect.x
        || rect.y + tol < display_rect.y
        || rect.x + rect.w > display_rect.x + display_rect.w + tol
        || rect.y + rect.h > display_rect.y + display_rect.h + tol
    {
        return None;
    }
    Some(rect)
}

/// Conservative fallback work area when `NSScreen` is unavailable (e.g. headless test).
pub(super) fn fallback_work_area(display: Rect) -> Result<Rect> {
    let inset = if display.y.abs() < 1.0 {
        FALLBACK_MENU_BAR_INSET_PT
    } else {
        0.0
    };
    let h = (display.h - inset).max(0.0);
    let min_edge = f64::from(rwi_core::window_geometry::MIN_WINDOW_EDGE_PT);
    if display.w < min_edge || h < min_edge {
        return Err(fault(
            "placement_impossible",
            "Containing display has insufficient usable area for safe maximize.",
        ));
    }
    Ok(Rect {
        x: display.x,
        y: display.y + inset,
        w: display.w,
        h,
    })
}

pub(super) fn validate_resize_within_bounds(size: WindowSize, work_area: Rect) -> Result<()> {
    size.validate()?;
    if f64::from(size.width) > work_area.w + 0.5 || f64::from(size.height) > work_area.h + 0.5 {
        return Err(fault(
            "resize_exceeds_display",
            "Requested window size exceeds the usable work area of its containing display; nothing was resized.",
        ));
    }
    Ok(())
}

pub(super) fn rect_matches_work_area(rect: Rect, work_area: Rect) -> bool {
    (rect.x - work_area.x).abs() <= WORK_AREA_MATCH_TOLERANCE_PT
        && (rect.y - work_area.y).abs() <= WORK_AREA_MATCH_TOLERANCE_PT
        && (rect.w - work_area.w).abs() <= WORK_AREA_MATCH_TOLERANCE_PT
        && (rect.h - work_area.h).abs() <= WORK_AREA_MATCH_TOLERANCE_PT
}

/// Parity with Windows `validate_resize_window_state`: reject resize when
/// minimized (`window_not_visible`) or maximized (`window_maximized`).
pub(super) fn validate_resize_window_state(minimized: bool, maximized: bool) -> Result<()> {
    if minimized {
        return Err(fault(
            "window_not_visible",
            "Target window is minimized; call computer.window_state(state='restore') before resizing.",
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

/// Parity with Windows `plan_window_state`: reject `maximize` while minimized,
/// short-circuit idempotent no-ops without dispatch, and distinguish minimize vs
/// maximize restoration.
pub(super) fn plan_window_state(
    action: WindowStateAction,
    minimized: bool,
    maximized: bool,
    has_saved_bounds: bool,
) -> Result<StatePlan> {
    match action {
        WindowStateAction::Minimize => {
            if minimized {
                Ok(StatePlan::AlreadySatisfied("already_minimized"))
            } else {
                Ok(StatePlan::DispatchMinimize)
            }
        }
        WindowStateAction::Maximize => {
            if minimized {
                Err(fault(
                    "window_minimized",
                    "Target window is minimized; call computer.window_state(state='restore') before maximizing.",
                ))
            } else if maximized {
                Ok(StatePlan::AlreadySatisfied("already_maximized"))
            } else {
                Ok(StatePlan::DispatchMaximize)
            }
        }
        WindowStateAction::Restore => {
            if minimized {
                Ok(StatePlan::DispatchRestoreMinimized)
            } else if maximized {
                if has_saved_bounds {
                    Ok(StatePlan::DispatchRestoreMaximized)
                } else {
                    Err(fault(
                        "restore_bounds_unavailable",
                        "Target window is maximized without saved prior bounds; cannot infer restore size automatically.",
                    ))
                }
            } else {
                Ok(StatePlan::AlreadySatisfied("already_normal"))
            }
        }
    }
}

/// Fail-closed display authorization policy (`RWI-TICKET-20261208-009`,
/// `RWI-TICKET-20261213-022`): whenever `authorized` is configured, an
/// unverified/absent/rotated display (`None`) MUST fail closed with
/// `unauthorized_display`. When `place_on_bind == false` and the window was
/// already explicitly bound/attached (or explicitly moved) onto `bound_display_id`,
/// geometry ops stay allowed on that exact bound display (consistent with
/// `discover`/`bind`/`attach`/`click`/`move_window`) while still rejecting drift
/// onto any other display or offscreen state.
pub(super) fn check_authorized_display_policy_for_bound(
    authorized: Option<crate::catalog::AuthorizedDisplay>,
    display: Option<&Display>,
    bound_display_id: Option<u32>,
) -> Result<()> {
    let Some(auth) = authorized else {
        return Ok(());
    };
    let Some(display) = display else {
        return Err(fault(
            "unauthorized_display",
            "Pinned window display could not be verified within the authorized display; nothing was modified.",
        ));
    };
    let record = crate::catalog::DisplayRecord::from_native(display);
    if auth.allows(Some(&record)) || (!auth.place_on_bind && bound_display_id == Some(display.id)) {
        return Ok(());
    }
    Err(fault(
        "unauthorized_display",
        "Pinned window display could not be verified within the authorized display; nothing was modified.",
    ))
}

#[cfg(test)]
pub(super) fn check_authorized_display_policy(
    authorized: Option<crate::catalog::AuthorizedDisplay>,
    display: Option<&Display>,
) -> Result<()> {
    check_authorized_display_policy_for_bound(authorized, display, None)
}

/// Fail-closed AX attribute classifier for `AXRole`/`AXSubrole` sheet checks
/// (`RWI-TICKET-20261208-007`): only explicit attribute absence maps to `Ok(None)`;
/// real AX IPC errors (e.g. `-25204`) propagate `Err` and are never cached as `false`.
pub(super) fn classify_sheet_attr_read(
    attr: &str,
    read: std::result::Result<Option<String>, rwi_core::Fault>,
) -> Result<Option<String>> {
    match read {
        Ok(val) => Ok(val),
        Err(err) if crate::ffi::attribute_is_absent(&err, attr) => Ok(None),
        Err(err) => Err(err),
    }
}

pub(super) fn state_transition_settled(
    plan: StatePlan,
    minimized_after: Option<bool>,
    after_rect: Option<Rect>,
    target_rect: Option<Rect>,
) -> bool {
    match plan {
        StatePlan::AlreadySatisfied(_) => true,
        StatePlan::DispatchMinimize => minimized_after == Some(true),
        StatePlan::DispatchRestoreMinimized => minimized_after == Some(false),
        StatePlan::DispatchMaximize | StatePlan::DispatchRestoreMaximized => {
            minimized_after == Some(false)
                && after_rect
                    .zip(target_rect)
                    .is_some_and(|(after, target)| rect_matches_work_area(after, target))
        }
    }
}

/// Classify an AX sheet-probe error: only an explicit attribute absence or a
/// complete, non-truncated AX search proving no AX window exists may yield
/// `Ok(false)`. Any AX timeout (`-25204`), truncated search, or ambiguity fails
/// closed so a real `AXSheet` never silently degrades to parent-window capture.
pub(super) fn classify_sheet_probe_error(err: &rwi_core::Fault) -> Result<bool> {
    let clean_absent = crate::ffi::attribute_is_absent(err, "AXWindows")
        || (err.code == "window_missing"
            && err
                .diagnostic
                .as_deref()
                .is_some_and(|d| d["ax_search_truncated"] == false));
    if clean_absent {
        Ok(false)
    } else {
        Err(fault(
            "sheet_classification_unavailable",
            &format!(
                "Unable to verify AXSheet classification before visual capture ({}): refusing silent parent-window fallback.",
                err.code
            ),
        ))
    }
}

#[cfg(test)]
#[path = "window_geometry_policy_tests.rs"]
mod tests;
