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
fn validate_window_process_identity_fails_closed_on_unresolved_uwp_and_wechat() {
    // Ordinary non-UWP app passes when image path is attested and non-excluded.
    assert!(
        validate_window_process_identity(
            Some("msedge.exe"),
            Some(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
            None,
            None,
        )
        .is_ok()
    );

    // Unreadable or blank host image path always fails closed.
    assert_eq!(
        validate_window_process_identity(Some("msedge.exe"), None, None, None)
            .unwrap_err()
            .code,
        "target_identity_unavailable"
    );
    assert_eq!(
        validate_window_process_identity(None, Some("   "), None, None)
            .unwrap_err()
            .code,
        "target_identity_unavailable"
    );

    // Direct WeChat/WeWork/WeCom variants in owner_name or host_image_path fail closed.
    assert_eq!(
        validate_window_process_identity(Some("WeChat.exe"), Some(r"C:\foo\bar.exe"), None, None)
            .unwrap_err()
            .code,
        "target_excluded"
    );
    assert_eq!(
        validate_window_process_identity(None, Some(r"C:\Tencent\WXWork\WXWork.exe"), None, None)
            .unwrap_err()
            .code,
        "target_excluded"
    );

    // AUDIT-20261208-002 C1.3 exact regression: ApplicationFrameHost.exe with owner_name=None
    // and unresolved CoreWindow process MUST fail closed with target_identity_unavailable.
    let afh = r"C:\Windows\System32\ApplicationFrameHost.exe";
    assert!(is_application_frame_host_path(afh));
    assert!(is_application_frame_host_path("applicationframehost"));
    assert!(!is_application_frame_host_path("CalculatorApp.exe"));
    assert_eq!(
        validate_window_process_identity(None, Some(afh), None, None)
            .unwrap_err()
            .code,
        "target_identity_unavailable"
    );
    assert_eq!(
        validate_window_process_identity(None, Some(afh), Some("  "), None)
            .unwrap_err()
            .code,
        "target_identity_unavailable"
    );
    // CoreWindow resolving back to ApplicationFrameHost.exe itself also fails closed.
    assert_eq!(
        validate_window_process_identity(None, Some(afh), Some(afh), None)
            .unwrap_err()
            .code,
        "target_identity_unavailable"
    );
    // Excluded UWP binary or package AUMID fails closed with target_excluded.
    assert_eq!(
        validate_window_process_identity(
            None,
            Some(afh),
            Some(r"C:\Program Files\WindowsApps\TencentWeChat\WeChat.exe"),
            None,
        )
        .unwrap_err()
        .code,
        "target_excluded"
    );
    assert_eq!(
        validate_window_process_identity(
            None,
            Some(afh),
            Some(r"C:\Program Files\WindowsApps\AppHost\Runner.exe"),
            Some("Tencent.WeChatForWindows_1234!App"),
        )
        .unwrap_err()
        .code,
        "target_excluded"
    );
    // Verified benign UWP CoreWindow (CalculatorApp.exe) passes.
    assert!(
        validate_window_process_identity(
            Some("CalculatorApp.exe"),
            Some(afh),
            Some(r"C:\Program Files\WindowsApps\Microsoft.WindowsCalculator\CalculatorApp.exe"),
            Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
        )
        .is_ok()
    );
}

#[test]
fn epoch_uwp_uipi_and_monitor_freshness_reject_races_and_unknown_probes() {
    let base = WindowEpochSnapshot {
        window: "hwnd:0x100",
        pid: 4242,
        process_created: Some(133_900_000_000),
        native_epoch: Some("epoch-abc"),
        class: "Notepad",
    };
    assert!(verify_window_epoch_match(&base, &base, Some(133_900_000_000)).is_ok());
    // Recycled host PID detected via pinned kernel birth mismatch.
    assert_eq!(
        verify_window_epoch_match(&base, &base, Some(133_900_000_999))
            .unwrap_err()
            .code,
        "window_epoch_changed"
    );
    // Missing birth or native_epoch fails closed even if both sides are None.
    let no_birth = WindowEpochSnapshot {
        process_created: None,
        ..base
    };
    assert_eq!(
        verify_window_epoch_match(&no_birth, &no_birth, None)
            .unwrap_err()
            .code,
        "window_epoch_changed"
    );
    let swapped_class = WindowEpochSnapshot {
        class: "ApplicationFrameWindow",
        ..base
    };
    assert_eq!(
        verify_window_epoch_match(&base, &swapped_class, Some(133_900_000_000))
            .unwrap_err()
            .code,
        "window_epoch_changed"
    );

    let calc = UwpCoreWindowAttestation {
        core_hwnd: 0x2002,
        core_pid: 8080,
        core_birth: 133_900_111_222,
        image_path: r"C:\Program Files\WindowsApps\Calc\CalculatorApp.exe".into(),
        aumid: Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into()),
    };
    assert!(verify_uwp_core_window_match(&calc, Some(&calc)).is_ok());
    assert_eq!(
        verify_uwp_core_window_match(&calc, None).unwrap_err().code,
        "window_epoch_changed"
    );
    // Swapped CoreWindow HWND under same PID fails closed.
    let swapped_hwnd = UwpCoreWindowAttestation {
        core_hwnd: 0x2009,
        ..calc.clone()
    };
    assert_eq!(
        verify_uwp_core_window_match(&calc, Some(&swapped_hwnd))
            .unwrap_err()
            .code,
        "window_epoch_changed"
    );
    // Recycled CoreWindow PID detected via birth timestamp mismatch.
    let recycled_birth = UwpCoreWindowAttestation {
        core_birth: 133_900_999_999,
        ..calc.clone()
    };
    assert_eq!(
        verify_uwp_core_window_match(&calc, Some(&recycled_birth))
            .unwrap_err()
            .code,
        "window_epoch_changed"
    );
    // Different AUMID or image path fails closed.
    let swapped_aumid = UwpCoreWindowAttestation {
        aumid: Some("Other.Package!App".into()),
        ..calc.clone()
    };
    assert_eq!(
        verify_uwp_core_window_match(&calc, Some(&swapped_aumid))
            .unwrap_err()
            .code,
        "window_epoch_changed"
    );

    // UIPI fails closed on BOTH proven block (Some(true)) AND unknown probe failure (None).
    assert!(validate_uipi_facts(Some(false), None).is_ok());
    assert_eq!(
        validate_uipi_facts(Some(true), Some("OpenProcess(0x00000005)"))
            .unwrap_err()
            .code,
        "uipi_integrity_mismatch"
    );
    assert_eq!(
        validate_uipi_facts(None, Some("target_token_integrity_unavailable"))
            .unwrap_err()
            .code,
        "target_uipi_unknown"
    );
    assert_eq!(
        validate_uipi_facts(None, None).unwrap_err().code,
        "target_uipi_unknown"
    );

    // Monitor freshness catches window moving to smaller monitor OR work-area drift before dispatch.
    let big = rect(0, 0, 3840, 2100);
    let small = rect(3840, 0, 1280, 720);
    let req = WindowSize {
        width: 1600,
        height: 900,
    };
    assert!(
        validate_resize_monitor_freshness(
            req,
            big,
            rect(0, 0, 3840, 2160),
            r"\\.\DISPLAY1",
            big,
            rect(0, 0, 3840, 2160),
            r"\\.\DISPLAY1",
        )
        .is_ok()
    );
    assert_eq!(
        validate_resize_monitor_freshness(
            req,
            big,
            rect(0, 0, 3840, 2160),
            r"\\.\DISPLAY1",
            small,
            rect(3840, 0, 1280, 760),
            r"\\.\DISPLAY2",
        )
        .unwrap_err()
        .code,
        "resize_exceeds_display"
    );
    assert_eq!(
        validate_resize_monitor_freshness(
            WindowSize {
                width: 1000,
                height: 600,
            },
            big,
            rect(0, 0, 3840, 2160),
            r"\\.\DISPLAY1",
            small,
            rect(3840, 0, 1280, 760),
            r"\\.\DISPLAY2",
        )
        .unwrap_err()
        .code,
        "window_monitor_changed"
    );
}

#[test]
fn resize_transition_settled_handles_async_pending_exact_clamped_and_noop() {
    let before = rect(20, 20, 1800, 1280);
    let req = WindowSize {
        width: 1280,
        height: 840,
    };
    // Missing after or unchanged before async SWP_ASYNCWINDOWPOS runs -> not settled yet.
    assert!(!resize_transition_settled(before, None, req));
    assert!(!resize_transition_settled(before, Some(before), req));
    // Exact target size reached -> settled.
    assert!(resize_transition_settled(
        before,
        Some(rect(20, 20, 1280, 840)),
        req
    ));
    // Clamped app updates size to a different geometry -> settled without stalling full timeout.
    assert!(resize_transition_settled(
        before,
        Some(rect(20, 20, 1300, 860)),
        req
    ));
    // No-op resize requesting exact current dimensions settles immediately.
    assert!(resize_transition_settled(
        before,
        Some(before),
        WindowSize {
            width: 1800,
            height: 1280
        }
    ));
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
        plan_window_state(WindowStateAction::Minimize, true, Some(false), false, false).unwrap(),
        StateDisposition::Dispatch(ShowWindowAction::Minimize)
    );
    assert_eq!(
        plan_window_state(WindowStateAction::Maximize, true, Some(false), false, false).unwrap(),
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
