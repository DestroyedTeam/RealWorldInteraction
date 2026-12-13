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
    let sec_cg = visible_frame_to_cg_top_left(1169.0, 1800.0, -271.0, 2560.0, 1415.0, secondary)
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
fn display_for_window_accepts_single_display_edge_clip_and_rejects_multi_display_span() {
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
    let secondary = Display {
        id: 2,
        uuid: None,
        built_in: false,
        rect: Rect {
            x: 1512.0,
            y: 0.0,
            w: 1920.0,
            h: 1080.0,
        },
        pixels: [1920, 1080],
        rotation: 0.0,
    };
    let edge_clipped = Rect {
        x: 180.0,
        y: 577.0,
        w: 640.0,
        h: 420.0,
    };
    assert!(
        crate::native::containing_display(std::slice::from_ref(&primary), edge_clipped).is_none()
    );
    assert_eq!(
        display_for_window(&[primary.clone(), secondary.clone()], edge_clipped)
            .unwrap()
            .id,
        1
    );

    // AUDIT-20261213-020 P2-1: 51%/49% cross-display spanning MUST fail closed (`None`).
    let spanning = Rect {
        x: 1200.0,
        y: 100.0,
        w: 640.0,
        h: 420.0,
    };
    assert!(display_for_window(&[primary, secondary], spanning).is_none());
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
    clean_missing.diagnostic = Some(Box::new(serde_json::json!({"ax_search_truncated": false})));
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
    let third = Display {
        id: 3,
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

    // RWI-TICKET-20261213-022(b): when `place_on_bind == false`, a window explicitly
    // bound/attached on Display 2 (e.g. BetterDisplay) is authorized on its own bound
    // display, while missing/offscreen (`None`), display drift (`id=3`), or strict
    // `place_on_bind == true` MUST still fail closed with `unauthorized_display`.
    assert!(check_authorized_display_policy_for_bound(Some(auth), Some(&other), Some(2)).is_ok());
    assert_eq!(
        check_authorized_display_policy_for_bound(Some(auth), Some(&third), Some(2))
            .unwrap_err()
            .code,
        "unauthorized_display"
    );
    assert_eq!(
        check_authorized_display_policy_for_bound(Some(auth), None, Some(2))
            .unwrap_err()
            .code,
        "unauthorized_display"
    );
    let strict_auth = crate::catalog::AuthorizedDisplay {
        place_on_bind: true,
        ..auth
    };
    assert_eq!(
        check_authorized_display_policy_for_bound(Some(strict_auth), Some(&other), Some(2))
            .unwrap_err()
            .code,
        "unauthorized_display"
    );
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
