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

/// Select the unrotated active display owning `rect`: prefers exact full
/// containment, falling back to the unrotated display with largest positive
/// intersection area (supporting windows clipped near Dock/display edges).
pub(super) fn display_for_window(displays: &[Display], rect: Rect) -> Option<&Display> {
    if let Some(exact) = crate::native::containing_display(displays, rect) {
        return Some(exact);
    }
    displays
        .iter()
        .filter(|d| d.rotation.abs() < 0.01 && d.rect.w > 0.0 && d.rect.h > 0.0)
        .filter_map(|d| {
            let ix0 = rect.x.max(d.rect.x);
            let iy0 = rect.y.max(d.rect.y);
            let ix1 = (rect.x + rect.w).min(d.rect.x + d.rect.w);
            let iy1 = (rect.y + rect.h).min(d.rect.y + d.rect.h);
            let area = (ix1 - ix0).max(0.0) * (iy1 - iy0).max(0.0);
            (area > 0.0).then_some((area, d))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, d)| d)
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

/// Fail-closed display authorization policy (`RWI-TICKET-20261208-009`):
/// whenever `authorized` is configured, an unverified/absent/rotated display
/// (`None`) or mismatched display MUST fail closed with `unauthorized_display`.
pub(super) fn check_authorized_display_policy(
    authorized: Option<crate::catalog::AuthorizedDisplay>,
    display: Option<&Display>,
) -> Result<()> {
    let Some(auth) = authorized else {
        return Ok(());
    };
    let record = display.map(crate::catalog::DisplayRecord::from_native);
    if !auth.allows(record.as_ref()) {
        return Err(fault(
            "unauthorized_display",
            "Pinned window display could not be verified within the authorized display; nothing was modified.",
        ));
    }
    Ok(())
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
mod tests {
    use super::*;

    #[test]
    fn zero_pre_ipc_exclusion_blocks_wechat_variants_and_missing_path() {
        let missing = check_process_allowed_for_geometry(None, None, None, Some("TextEdit"))
            .expect_err("missing path must fail closed");
        assert_eq!(missing.code, "target_identity_unavailable");

        for bad in [
            "/Applications/WeChat.app/Contents/MacOS/WeChat",
            "/Applications/Weixin.app/Contents/MacOS/Weixin",
            "/Applications/WXWork.app/Contents/MacOS/WXWork",
            "/Applications/WeWork.app/Contents/MacOS/WeWork",
            "/Applications/WeCom.app/Contents/MacOS/WeCom",
            "/Applications/微信.app/Contents/MacOS/微信",
            "/Applications/企业微信.app/Contents/MacOS/企业微信",
            "/Applications/企業微信.app/Contents/MacOS/企業微信",
        ] {
            let err = check_process_allowed_for_geometry(Some(Path::new(bad)), None, None, None)
                .expect_err("excluded executable must fail closed");
            assert_eq!(err.code, "target_excluded", "failed for {bad}");
        }

        let owner_err = check_process_allowed_for_geometry(
            Some(Path::new("/usr/bin/helper")),
            None,
            None,
            Some("WeChat"),
        )
        .expect_err("excluded owner must fail closed");
        assert_eq!(owner_err.code, "target_excluded");

        assert!(
            check_process_allowed_for_geometry(
                Some(Path::new(
                    "/System/Applications/TextEdit.app/Contents/MacOS/TextEdit"
                )),
                Some("com.apple.TextEdit"),
                Some("TextEdit"),
                Some("TextEdit"),
            )
            .is_ok()
        );
    }

    #[test]
    fn visible_frame_conversion_handles_notch_dock_and_secondary_display() {
        let primary = Rect {
            x: 0.0,
            y: 0.0,
            w: 1800.0,
            h: 1169.0,
        };
        // 38pt notch menu bar + 70pt bottom Dock => visibleFrame (0, 70, 1800, 1061)
        let cg = visible_frame_to_cg_top_left(1169.0, 0.0, 70.0, 1800.0, 1061.0, primary)
            .expect("valid primary visibleFrame");
        assert_eq!(cg.x, 0.0);
        assert_eq!(cg.y, 38.0);
        assert_eq!(cg.w, 1800.0);
        assert_eq!(cg.h, 1061.0);

        // Secondary display to the right of primary, 25pt menu bar.
        let secondary = Rect {
            x: 1800.0,
            y: 0.0,
            w: 2560.0,
            h: 1440.0,
        };
        let sec_cg =
            visible_frame_to_cg_top_left(1169.0, 1800.0, -271.0, 2560.0, 1415.0, secondary)
                .expect("valid secondary visibleFrame");
        assert_eq!(sec_cg.x, 1800.0);
        assert_eq!(sec_cg.y, 25.0);
        assert_eq!(sec_cg.w, 2560.0);
        assert_eq!(sec_cg.h, 1415.0);

        // Out-of-display frame fails closed (returns None).
        assert!(visible_frame_to_cg_top_left(1169.0, 9999.0, 0.0, 500.0, 500.0, primary).is_none());
    }

    #[test]
    fn window_state_machine_matches_windows_parity_and_convergence() {
        assert_eq!(
            validate_resize_window_state(true, false).unwrap_err().code,
            "window_not_visible"
        );
        assert_eq!(
            validate_resize_window_state(false, true).unwrap_err().code,
            "window_maximized"
        );
        assert!(validate_resize_window_state(false, false).is_ok());

        assert_eq!(
            plan_window_state(WindowStateAction::Minimize, true, false, false).unwrap(),
            StatePlan::AlreadySatisfied("already_minimized")
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Maximize, true, false, false)
                .unwrap_err()
                .code,
            "window_minimized"
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Maximize, false, true, true).unwrap(),
            StatePlan::AlreadySatisfied("already_maximized")
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Restore, false, false, false).unwrap(),
            StatePlan::AlreadySatisfied("already_normal")
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Restore, false, true, false)
                .unwrap_err()
                .code,
            "restore_bounds_unavailable"
        );
        assert_eq!(
            plan_window_state(WindowStateAction::Restore, false, true, true).unwrap(),
            StatePlan::DispatchRestoreMaximized
        );

        let before = Rect {
            x: 100.0,
            y: 100.0,
            w: 640.0,
            h: 420.0,
        };
        let work = Rect {
            x: 0.0,
            y: 38.0,
            w: 1800.0,
            h: 1061.0,
        };
        assert!(!state_transition_settled(
            StatePlan::DispatchMinimize,
            Some(false),
            None,
            None
        ));
        assert!(state_transition_settled(
            StatePlan::DispatchMinimize,
            Some(true),
            None,
            None
        ));
        // 1px drift from `before` (during maximize) or from `work` (during restore),
        // or unreadable `minimized_after: None`, must NOT settle.
        let before_nudged = Rect {
            x: before.x + 1.0,
            ..before
        };
        let work_nudged = Rect {
            x: work.x + 1.0,
            ..work
        };
        assert!(!state_transition_settled(
            StatePlan::DispatchMaximize,
            Some(false),
            Some(before_nudged),
            Some(work)
        ));
        assert!(!state_transition_settled(
            StatePlan::DispatchMaximize,
            None,
            Some(work),
            Some(work)
        ));
        assert!(state_transition_settled(
            StatePlan::DispatchMaximize,
            Some(false),
            Some(work),
            Some(work)
        ));
        assert!(!state_transition_settled(
            StatePlan::DispatchRestoreMaximized,
            None,
            Some(before),
            Some(before)
        ));
        assert!(!state_transition_settled(
            StatePlan::DispatchRestoreMaximized,
            Some(false),
            Some(work_nudged),
            Some(before)
        ));
        assert!(state_transition_settled(
            StatePlan::DispatchRestoreMaximized,
            Some(false),
            Some(before),
            Some(before)
        ));
    }

    #[test]
    fn display_for_window_falls_back_to_largest_unrotated_intersection() {
        let primary = Display {
            id: 1,
            uuid: None,
            built_in: true,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 1512.0,
                h: 982.0,
            },
            pixels: [3024, 1964],
            rotation: 0.0,
        };
        let edge_clipped = Rect {
            x: 180.0,
            y: 577.0,
            w: 640.0,
            h: 420.0,
        };
        assert!(
            crate::native::containing_display(std::slice::from_ref(&primary), edge_clipped)
                .is_none()
        );
        assert_eq!(display_for_window(&[primary], edge_clipped).unwrap().id, 1);
    }

    #[test]
    fn sheet_probe_error_fails_closed_on_timeout_truncation_or_ambiguity() {
        let timeout = crate::ffi::attribute_read_fault("AXWindows", -25204);
        assert_eq!(
            classify_sheet_probe_error(&timeout).unwrap_err().code,
            "sheet_classification_unavailable"
        );
        let mut truncated = fault("window_missing", "truncated");
        truncated.diagnostic = Some(Box::new(serde_json::json!({"ax_search_truncated": true})));
        assert_eq!(
            classify_sheet_probe_error(&truncated).unwrap_err().code,
            "sheet_classification_unavailable"
        );
        assert_eq!(
            classify_sheet_probe_error(&fault("window_binding_ambiguous", "ambig"))
                .unwrap_err()
                .code,
            "sheet_classification_unavailable"
        );

        let absent = crate::ffi::attribute_read_fault("AXWindows", -25205);
        assert!(!classify_sheet_probe_error(&absent).unwrap());
        let mut clean_missing = fault("window_missing", "complete search");
        clean_missing.diagnostic =
            Some(Box::new(serde_json::json!({"ax_search_truncated": false})));
        assert!(!classify_sheet_probe_error(&clean_missing).unwrap());
    }

    #[test]
    fn authorized_display_policy_fails_closed_when_display_missing_or_mismatched() {
        let auth = crate::catalog::AuthorizedDisplay {
            built_in: true,
            id: Some(1),
            place_on_bind: false,
        };
        let matching = Display {
            id: 1,
            uuid: None,
            built_in: true,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 1800.0,
                h: 1169.0,
            },
            pixels: [3600, 2338],
            rotation: 0.0,
        };
        let other = Display {
            id: 2,
            built_in: false,
            ..matching.clone()
        };
        assert_eq!(
            check_authorized_display_policy(Some(auth), None)
                .unwrap_err()
                .code,
            "unauthorized_display"
        );
        assert_eq!(
            check_authorized_display_policy(Some(auth), Some(&other))
                .unwrap_err()
                .code,
            "unauthorized_display"
        );
        assert!(check_authorized_display_policy(Some(auth), Some(&matching)).is_ok());
        assert!(check_authorized_display_policy(None, None).is_ok());
    }

    #[test]
    fn sheet_attr_read_never_turns_ax_timeout_into_false() {
        let timeout = crate::ffi::attribute_read_fault("AXSubrole", -25204);
        assert!(classify_sheet_attr_read("AXSubrole", Err(timeout)).is_err());
        let absent = crate::ffi::attribute_read_fault("AXSubrole", -25212);
        assert_eq!(
            classify_sheet_attr_read("AXSubrole", Err(absent)).unwrap(),
            None
        );
        assert_eq!(
            classify_sheet_attr_read("AXSubrole", Ok(Some("AXSheet".into()))).unwrap(),
            Some("AXSheet".into())
        );
    }
}
