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
use crate::native::occlusion::{
    ChromeEnv, ChromeResolution, LiveChromeEnv, OnScreenWindow, desktop_modals, on_screen_windows,
    resolve_chrome,
};

const AX_ERROR_NOT_IMPLEMENTED: i64 = -25208;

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
            error.diagnostic = Some(Box::new(serde_json::json!({
                "reason": "point_occluded_in_cg_z_order",
                "point": point,
                "occluding_window": format!("cgwindow:{}", row.id),
                "occluding_pid": row.pid,
                "occluding_owner": row.owner_name,
                "occluding_layer": row.layer,
                "same_pid": row.pid == target_pid,
                "current_batch_native_input_dispatched": false,
                "replay_allowed": false,
            })));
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
    let rows = on_screen_windows()?;
    let mut env = LiveChromeEnv::new();
    verify_point_unoccluded_in_z_order(
        native.window,
        native.pid,
        window_record.rect,
        point,
        &rows,
        std::process::id(),
        &mut env,
    )?;
    require_nonsecure_input(&element_description(root)?)?;
    if let Some(candidate) = element_at_point(root, point)? {
        require_nonsecure_input(&element_description(&candidate)?)?;
    }
    if activation::foreground_state()? != *expected {
        return Err(fault(
            "foreground_changed",
            "Exact foreground receiver changed after CGWindowList point verification; no global event.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestChromeEnv;
    impl ChromeEnv for TestChromeEnv {
        fn executable_path(&mut self, _pid: u32) -> Option<String> {
            None
        }
        fn active_displays(&self) -> &[Rect] {
            &[]
        }
        fn notification_center_regions(
            &mut self,
            _pid: u32,
            _window_id: u32,
            _window_rect: Rect,
        ) -> Option<Vec<Rect>> {
            None
        }
    }

    fn row(id: u32, pid: u32, owner: &str, layer: i64, rect: Rect) -> OnScreenWindow {
        OnScreenWindow {
            id,
            pid,
            owner_name: Some(owner.into()),
            title: Some(format!("{owner} window")),
            layer,
            alpha: 1.0,
            rect,
        }
    }

    #[test]
    fn only_exact_ax_not_implemented_enters_cg_fallback() {
        let mut not_impl = fault("hit_test_unknown", "unavailable");
        not_impl.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyElementAtPosition",
            "ax_error": -25208,
        })));
        assert!(is_ax_hit_test_not_implemented(&not_impl));

        for code in [-25204i64, -25200, -25205, -25212, 0] {
            let mut other = fault("hit_test_unknown", "unavailable");
            other.diagnostic = Some(Box::new(serde_json::json!({
                "api": "AXUIElementCopyElementAtPosition",
                "ax_error": code,
            })));
            assert!(
                !is_ax_hit_test_not_implemented(&other),
                "ax_error {code} must never trigger -25208 fallback"
            );
        }
        assert!(!is_ax_hit_test_not_implemented(&fault(
            "hit_test_unknown",
            "no diagnostic"
        )));
    }

    #[test]
    fn z_order_point_check_allows_unoccluded_point_and_rejects_any_covering_window_or_modal() {
        let target_rect = Rect {
            x: 100.0,
            y: 100.0,
            w: 1000.0,
            h: 800.0,
        };
        let target = row(77, 500, "LibreOffice", 0, target_rect);
        let side_foreign = row(
            88,
            600,
            "Finder",
            0,
            Rect {
                x: 1200.0,
                y: 100.0,
                w: 400.0,
                h: 400.0,
            },
        );
        // 1. Disjoint foreign window above target does not cover point (300, 300).
        let mut env = TestChromeEnv;
        assert!(
            verify_point_unoccluded_in_z_order(
                77,
                500,
                target_rect,
                [300.0, 300.0],
                &[side_foreign.clone(), target.clone()],
                999,
                &mut env,
            )
            .is_ok()
        );

        // 2. Even a tiny (<1% area) foreign floating widget covering the exact point fails closed.
        let tiny_foreign = row(
            89,
            601,
            "MiniWidget",
            3,
            Rect {
                x: 295.0,
                y: 295.0,
                w: 20.0,
                h: 20.0,
            },
        );
        let err = verify_point_unoccluded_in_z_order(
            77,
            500,
            target_rect,
            [300.0, 300.0],
            &[tiny_foreign, target.clone()],
            999,
            &mut env,
        )
        .unwrap_err();
        assert_eq!(err.code, "foreground_hit_unproven");
        assert_eq!(
            err.diagnostic.unwrap()["reason"],
            "point_occluded_in_cg_z_order"
        );

        // 3. Same-PID popup/sheet above target covering point also fails closed.
        let same_pid_popup = row(
            90,
            500,
            "LibreOffice",
            0,
            Rect {
                x: 200.0,
                y: 200.0,
                w: 300.0,
                h: 200.0,
            },
        );
        let err = verify_point_unoccluded_in_z_order(
            77,
            500,
            target_rect,
            [300.0, 300.0],
            &[same_pid_popup, target.clone()],
            999,
            &mut env,
        )
        .unwrap_err();
        assert_eq!(err.code, "foreground_hit_unproven");

        // 4. Protected security system modal fails closed even when disjoint from point.
        let security_modal = row(
            91,
            700,
            "SecurityAgent",
            1000,
            Rect {
                x: 1500.0,
                y: 500.0,
                w: 400.0,
                h: 250.0,
            },
        );
        let err = verify_point_unoccluded_in_z_order(
            77,
            500,
            target_rect,
            [300.0, 300.0],
            &[security_modal, target.clone()],
            999,
            &mut env,
        )
        .unwrap_err();
        assert_eq!(err.code, "foreground_hit_unproven");
        assert_eq!(
            err.diagnostic.unwrap()["reason"],
            "desktop_system_modal_present"
        );

        // 5. Point outside target bounds or missing target window fails closed.
        assert_eq!(
            verify_point_unoccluded_in_z_order(
                77,
                500,
                target_rect,
                [50.0, 50.0],
                std::slice::from_ref(&target),
                999,
                &mut env,
            )
            .unwrap_err()
            .code,
            "foreground_hit_unproven"
        );
        assert_eq!(
            verify_point_unoccluded_in_z_order(
                77,
                500,
                target_rect,
                [300.0, 300.0],
                &[side_foreign],
                999,
                &mut env,
            )
            .unwrap_err()
            .code,
            "foreground_hit_unproven"
        );
    }
}
