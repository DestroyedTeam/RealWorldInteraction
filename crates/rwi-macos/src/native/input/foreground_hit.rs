//! Controlled CGWindowList point-unoccluded fallback for macOS foreground HID
//! pointer events when an application explicitly does not implement
//! `AXUIElementCopyElementAtPosition` (`kAXErrorNotImplemented` / `-25208`,
//! e.g. LibreOffice VCL `SalFrame`; `RWI-TICKET-20261214-001` BUG-4).
//!
//! Strictly fail-closed:
//! - Only `ax_error == -25208` enters this fallback (never `-25204` timeout or unknown error).
//! - Rejects active Secure Event Input (`IsSecureEventInputEnabled`).
//! - Requires exact foreground window match (`activation::foreground_state() == *expected`)
//!   both before and after the CoreGraphics z-order check.
//! - Rejects ANY window above the target covering `point` (foreign window OR same-PID
//!   popup/sheet; ZERO `<2%` area exemption) unless verified transparent non-blocking
//!   system chrome by `occlusion::resolve_chrome`.
//! - Rejects any active human-action-required `desktop_system_modals` or any system modal
//!   covering `point`.
use super::*;
use crate::native::metadata::is_excluded_name;
use crate::native::occlusion::{
    ChromeEnv, ChromeResolution, LiveChromeEnv, OnScreenWindow, desktop_modals, on_screen_windows,
    resolve_chrome,
};

const AX_ERROR_NOT_IMPLEMENTED: i64 = -25208;

/// 5-field excluded-app (WeChat/WXWork/WeCom) check on an occluding CG window row
/// (`AUDIT-20261214-001` P1-1): checks CG `owner_name`, CG `title`, executable path,
/// localized app name, and bundle identifier before serializing any occlusion diagnostic.
fn is_excluded_occluding_row(row: &OnScreenWindow, env: &mut impl ChromeEnv) -> bool {
    if row.owner_name.as_deref().is_some_and(is_excluded_name)
        || row.title.as_deref().is_some_and(is_excluded_name)
    {
        return true;
    }
    if env
        .executable_path(row.pid)
        .as_deref()
        .is_some_and(is_excluded_name)
    {
        return true;
    }
    let (localized_name, bundle_id) = env.app_identity(row.pid);
    localized_name.as_deref().is_some_and(is_excluded_name)
        || bundle_id.as_deref().is_some_and(is_excluded_name)
}

pub(super) fn is_ax_hit_test_not_implemented(error: &rwi_core::Fault) -> bool {
    error
        .diagnostic
        .as_deref()
        .and_then(|d| d.get("ax_error"))
        .and_then(serde_json::Value::as_i64)
        == Some(AX_ERROR_NOT_IMPLEMENTED)
}

/// Pure, offline-testable CoreGraphics z-order point occlusion check.
/// Returns `Ok(())` iff `target_id`/`target_pid` is on-screen with matching bounds
/// containing `point`, zero blocking desktop system modals exist, and zero non-ignored
/// windows above `target_id` cover `point`.
pub(super) fn verify_point_unoccluded_in_z_order(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
    point: [f64; 2],
    rows: &[OnScreenWindow],
    self_pid: u32,
    env: &mut impl ChromeEnv,
) -> Result<()> {
    if !target_rect.valid() || !target_rect.contains(point) {
        return Err(fault(
            "foreground_hit_unproven",
            "Target window bounds do not contain the foreground pointer point; no fallback.",
        ));
    }
    let Some(target_index) = rows
        .iter()
        .position(|row| row.id == target_id && row.pid == target_pid)
    else {
        return Err(fault(
            "foreground_hit_unproven",
            "Target window is absent from live CoreGraphics on-screen z-order; no fallback.",
        ));
    };
    let target_row = &rows[target_index];
    if !target_row.rect.same(target_rect) || !target_row.rect.contains(point) {
        return Err(fault(
            "foreground_hit_unproven",
            "Target window geometry changed in CoreGraphics z-order; no fallback.",
        ));
    }
    let modals =
        desktop_modals::collect_desktop_system_modals_from_on_screen(rows, None, self_pid, env);
    if let Some(blocking) = modals.iter().find(|modal| {
        modal.requires_human_action
            || modal.rectangle.is_some_and(|b| {
                Rect {
                    x: b[0],
                    y: b[1],
                    w: b[2],
                    h: b[3],
                }
                .contains(point)
            })
    }) {
        let mut error = fault(
            "foreground_hit_unproven",
            "A desktop system modal is active or covers the foreground pointer point; no fallback.",
        );
        error.diagnostic = Some(Box::new(serde_json::json!({
            "reason": "desktop_system_modal_present",
            "point": point,
            "modal": blocking,
            "current_batch_native_input_dispatched": false,
            "replay_allowed": false,
        })));
        return Err(error);
    }
    for row in &rows[..target_index] {
        let effective_rects = match resolve_chrome(row, self_pid, env) {
            ChromeResolution::Ignore => continue,
            ChromeResolution::KeepOriginal => vec![row.rect],
            ChromeResolution::SubRegions(rects) => rects,
        };
        if effective_rects.iter().any(|r| r.contains(point)) {
            let mut error = fault(
                "foreground_hit_unproven",
                "Another on-screen window or popup covers the foreground pointer point in CoreGraphics z-order; no fallback.",
            );
            let redacted = is_excluded_occluding_row(row, env);
            error.diagnostic = Some(Box::new(if redacted {
                serde_json::json!({
                    "reason": "point_occluded_in_cg_z_order",
                    "point": point,
                    "occluding_window": serde_json::Value::Null,
                    "occluding_pid": serde_json::Value::Null,
                    "occluding_owner": serde_json::Value::Null,
                    "redacted_excluded_app": true,
                    "current_batch_native_input_dispatched": false,
                    "replay_allowed": false,
                })
            } else {
                serde_json::json!({
                    "reason": "point_occluded_in_cg_z_order",
                    "point": point,
                    "occluding_window": format!("cgwindow:{}", row.id),
                    "occluding_pid": row.pid,
                    "occluding_owner": row.owner_name,
                    "occluding_layer": row.layer,
                    "same_pid": row.pid == target_pid,
                    "current_batch_native_input_dispatched": false,
                    "replay_allowed": false,
                })
            }));
            return Err(error);
        }
    }
    Ok(())
}

pub(super) fn verify_not_implemented_fallback(
    native: &NativeMac,
    expected: &rwi_core::ForegroundState,
    root: &Cf,
    point: [f64; 2],
) -> Result<()> {
    if unsafe { ffi::IsSecureEventInputEnabled() != 0 } {
        return Err(fault(
            "secure_input_blocked",
            "macOS Secure Event Input is active; refusing foreground pointer fallback.",
        ));
    }
    if activation::foreground_state()? != *expected {
        return Err(fault(
            "foreground_changed",
            "Exact foreground receiver changed before CGWindowList point verification; no global event.",
        ));
    }
    let window_record = native.window_record()?;
    if !ax_rect(root)?.same(window_record.rect) || !window_record.rect.contains(point) {
        return Err(fault(
            "foreground_hit_unproven",
            "Exact AX window geometry changed or does not contain the point; no fallback.",
        ));
    }
    // Run slower non-secure AX classification FIRST (`AUDIT-20261214-001` P2-1),
    // then run fresh Secure Event Input + CGWindowList z-order + final foreground check
    // immediately before returning so a floating window cannot slide over `point` unnoticed.
    require_nonsecure_input(&element_description(root)?)?;
    if let Some(candidate) = element_at_point(root, point)? {
        require_nonsecure_input(&element_description(&candidate)?)?;
    }
    if unsafe { ffi::IsSecureEventInputEnabled() != 0 } {
        return Err(fault(
            "secure_input_blocked",
            "macOS Secure Event Input became active; refusing foreground pointer fallback.",
        ));
    }
    let fresh_record = native.window_record()?;
    if !fresh_record.rect.same(window_record.rect)
        || !ax_rect(root)?.same(fresh_record.rect)
        || !fresh_record.rect.contains(point)
    {
        return Err(fault(
            "foreground_hit_unproven",
            "Exact AX window geometry changed during fallback verification; no fallback.",
        ));
    }
    let rows = on_screen_windows()?;
    let mut env = LiveChromeEnv::new();
    verify_point_unoccluded_in_z_order(
        native.window,
        native.pid,
        fresh_record.rect,
        point,
        &rows,
        std::process::id(),
        &mut env,
    )?;
    if activation::foreground_state()? != *expected {
        return Err(fault(
            "foreground_changed",
            "Exact foreground receiver changed after CGWindowList point verification; no global event.",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "foreground_hit_tests.rs"]
mod tests;
