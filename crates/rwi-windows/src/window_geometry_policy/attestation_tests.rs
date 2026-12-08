//! Fail-closed UWP CoreWindow, host epoch, UIPI unknown-probe, and monitor-drift
//! offline unit tests for `window_geometry_policy` (`AUDIT-20261208-002` C1).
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
