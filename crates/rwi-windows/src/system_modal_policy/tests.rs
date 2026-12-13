use super::*;
use crate::popup_policy::{WDA_EXCLUDEFROMCAPTURE_VALUE, WDA_NONE_VALUE, WS_EX_TOOLWINDOW_MASK};

fn cand<'a>(
    window: &'a str,
    pid: u32,
    owner_name: Option<&'a str>,
    class: &'a str,
    title: &'a str,
) -> DesktopModalCandidate<'a> {
    DesktopModalCandidate {
        window,
        pid,
        owner_name,
        class,
        title,
        style: 0,
        ex_style: 0,
        display_affinity: WDA_NONE_VALUE,
        uipi_blocked: Some(false),
        target_elevated: Some(false),
        rectangle: Some(Rect {
            x: 2000,
            y: 120,
            width: 480,
            height: 320,
        }),
        display: Some(ModalDisplayRef {
            id: 2,
            built_in: false,
        }),
    }
}

#[test]
fn high_priority_windows_system_modals_match_isomorphic_schema() {
    let mut uac = cand(
        "hwnd:1001",
        400,
        Some("consent.exe"),
        "ConsentUI",
        "User Account Control",
    );
    uac.uipi_blocked = Some(true);
    let modal = classify_desktop_system_modal(&uac).expect("UAC modal");
    let val = serde_json::to_value(&modal).unwrap();
    assert_eq!(val["window"], "hwnd:1001");
    assert_eq!(val["pid"], 400);
    assert_eq!(val["owner_name"], "consent.exe");
    assert_eq!(val["interruption_class"], "protected_security_modal");
    assert_eq!(val["requires_human_action"], true);
    assert_eq!(val["recommended_action"], "escalate_to_human_and_wait");
    assert_eq!(val["title"], "User Account Control");
    assert_eq!(
        val["display"],
        serde_json::json!({"id": 2, "built_in": false})
    );
    assert_eq!(val["rectangle"], serde_json::json!([2000, 120, 480, 320]));
    assert!(val.get("semantic_only").is_none());

    for (owner, class, title, expected_class) in [
        (
            "smartscreen.exe",
            "ApplicationFrameWindow",
            "Windows protected your PC",
            "protected_security_modal",
        ),
        (
            "CredentialUIBroker.exe",
            "Credential Dialog Xaml Host",
            "Windows Security",
            "protected_security_modal",
        ),
        (
            "PickerHost.exe",
            "Shell_SystemDialog",
            "Windows Security Alert",
            "protected_security_modal",
        ),
        (
            "WerFault.exe",
            "#32770",
            "App has stopped working",
            "dismissible_os_dialog",
        ),
        (
            "msiexec.exe",
            "MsiDialogCloseClass",
            "Setup",
            "dismissible_os_dialog",
        ),
        (
            "OpenWith.exe",
            "ApplicationFrameWindow",
            "How do you want to open this file?",
            "dismissible_os_dialog",
        ),
    ] {
        let m = classify_desktop_system_modal(&cand("hwnd:2", 500, Some(owner), class, title))
            .unwrap_or_else(|| panic!("expected modal for {owner}/{class}"));
        assert_eq!(m.interruption_class, expected_class);
    }

    // Elevated UIPI dialog is included; ordinary elevated PowerShell window is NOT.
    let mut elev_dlg = cand("hwnd:3", 600, Some("installer.exe"), "#32770", "Confirm");
    elev_dlg.uipi_blocked = Some(true);
    elev_dlg.target_elevated = Some(true);
    let elev_modal = classify_desktop_system_modal(&elev_dlg).expect("elevated dialog");
    assert_eq!(elev_modal.interruption_class, "elevated_uipi_modal");
    assert!(elev_modal.requires_human_action);

    let mut elev_ps = cand(
        "hwnd:4",
        601,
        Some("powershell.exe"),
        "ConsoleWindowClass",
        "Administrator: Windows PowerShell",
    );
    elev_ps.uipi_blocked = Some(true);
    elev_ps.target_elevated = Some(true);
    assert!(classify_desktop_system_modal(&elev_ps).is_none());
}

#[test]
fn ordinary_windows_app_dialogs_idle_shell_and_wechat_do_not_false_positive() {
    assert!(
        classify_desktop_system_modal(&cand(
            "hwnd:10",
            100,
            Some("notepad.exe"),
            "Notepad",
            "Untitled - Notepad",
        ))
        .is_none()
    );
    // Ordinary app-owned #32770 Save dialog is not a desktop system modal.
    assert!(
        classify_desktop_system_modal(&cand(
            "hwnd:11",
            100,
            Some("WinRAR.exe"),
            "#32770",
            "Extraction path and options",
        ))
        .is_none()
    );
    // Idle Start menu / shell flyout must not pollute clean desktops.
    assert!(
        classify_desktop_system_modal(&cand(
            "hwnd:12",
            101,
            Some("StartMenuExperienceHost.exe"),
            "Windows.UI.Core.CoreWindow",
            "Start",
        ))
        .is_none()
    );
    // Non-topmost ordinary DRM app with WDA_EXCLUDEFROMCAPTURE is not a system modal.
    let mut drm = cand(
        "hwnd:13",
        102,
        Some("chrome.exe"),
        "Chrome_WidgetWin_1",
        "Video",
    );
    drm.display_affinity = WDA_EXCLUDEFROMCAPTURE_VALUE;
    assert!(classify_desktop_system_modal(&drm).is_none());
    // WeChat is strictly excluded even if elevated/dialog-shaped or missing owner_name.
    let mut wx = cand("hwnd:14", 103, Some("WeChat.exe"), "#32770", "微信");
    wx.uipi_blocked = Some(true);
    wx.ex_style = WS_EX_TOOLWINDOW_MASK;
    assert!(classify_desktop_system_modal(&wx).is_none());
    let mut wx_cls = cand("hwnd:15", 104, None, "WeChatMainWndForPC", "");
    wx_cls.uipi_blocked = Some(true);
    wx_cls.ex_style = WS_EX_TOOLWINDOW_MASK;
    assert!(classify_desktop_system_modal(&wx_cls).is_none());
    // Ordinary browser/editor tabs mentioning security terms MUST NOT false-positive.
    for (owner, class, title) in [
        (
            "chrome.exe",
            "Chrome_WidgetWin_1",
            "Fix Windows Security Alert - Docs",
        ),
        (
            "msedge.exe",
            "Chrome_WidgetWin_1",
            "Windows Hello setup guide",
        ),
        ("notepad.exe", "Notepad", "User Account Control notes.txt"),
        ("Code.exe", "Chrome_WidgetWin_1", "smartscreen_policy.rs"),
        (
            "chrome.exe",
            "Chrome_WidgetWin_1",
            "Windows Defender Firewall settings",
        ),
        ("notepad.exe", "Notepad", "Windows 安全中心说明"),
    ] {
        assert!(
            classify_desktop_system_modal(&cand("hwnd:tab", 105, Some(owner), class, title))
                .is_none(),
            "ordinary app window must not false-positive: {owner}/{title}"
        );
        // Elevated (uipi_blocked=true) non-dialog app windows must also NOT false-positive.
        let mut elev_app = cand("hwnd:elev_tab", 106, Some(owner), class, title);
        elev_app.uipi_blocked = Some(true);
        elev_app.target_elevated = Some(true);
        assert!(
            classify_desktop_system_modal(&elev_app).is_none(),
            "elevated non-dialog app window must not false-positive: {owner}/{title}"
        );
    }
}

#[test]
fn fit_modals_to_byte_budget_preserves_highest_priority_prefix() {
    let mut uac = cand("hwnd:uac", 1, Some("consent.exe"), "ConsentUI", "UAC");
    uac.uipi_blocked = Some(true);
    let mut entries = vec![(0, classify_desktop_system_modal(&uac).unwrap())];
    let long_title = "错误详情".repeat(30);
    for i in 1..=6usize {
        let m = classify_desktop_system_modal(&cand(
            &format!("hwnd:w{i}"),
            10 + i as u32,
            Some("WerFault.exe"),
            "#32770",
            &long_title,
        ))
        .unwrap();
        entries.push((i, m));
    }
    let sorted = finalize_desktop_system_modals(entries);
    let trimmed = fit_modals_to_byte_budget(&sorted, 600);
    assert!(!trimmed.is_empty() && trimmed.len() < sorted.len());
    assert_eq!(trimmed[0].window, "hwnd:uac");
    assert!(serde_json::to_vec(&trimmed).unwrap().len() <= 600);
    assert!(fit_modals_to_byte_budget(&sorted, 10).is_empty());
}

#[test]
fn finalize_orders_by_human_action_priority_z_order_and_caps_at_eight() {
    let mut entries = Vec::new();
    for i in 0..10usize {
        let m = classify_desktop_system_modal(&cand(
            &format!("hwnd:wer{i}"),
            100 + i as u32,
            Some("WerFault.exe"),
            "#32770",
            "Crash",
        ))
        .unwrap();
        entries.push((i, m));
    }
    let mut elev = cand("hwnd:elev", 200, Some("setup.exe"), "#32770", "Elevated");
    elev.uipi_blocked = Some(true);
    entries.push((20, classify_desktop_system_modal(&elev).unwrap()));
    let uac = cand(
        "hwnd:uac",
        300,
        Some("consent.exe"),
        "ConsentUI",
        "User Account Control",
    );
    entries.push((30, classify_desktop_system_modal(&uac).unwrap()));
    // Duplicate window must be deduplicated cleanly.
    entries.push((31, classify_desktop_system_modal(&uac).unwrap()));

    let out = finalize_desktop_system_modals(entries);
    assert_eq!(out.len(), MAX_DESKTOP_SYSTEM_MODALS);
    assert_eq!(out[0].window, "hwnd:uac");
    assert_eq!(out[1].window, "hwnd:elev");
    assert_eq!(out[2].window, "hwnd:wer0");
    assert_eq!(out[7].window, "hwnd:wer5");
}

#[test]
fn resolve_modal_display_handles_secondary_and_straddling_modals_and_truncates_utf8() {
    let displays = [
        (
            1,
            true,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
        ),
        (
            2,
            false,
            Rect {
                x: 1920,
                y: 0,
                width: 2560,
                height: 1440,
            },
        ),
    ];
    assert_eq!(
        resolve_modal_display(
            Rect {
                x: 2100,
                y: 100,
                width: 400,
                height: 300,
            },
            &displays,
        ),
        Some(ModalDisplayRef {
            id: 2,
            built_in: false,
        })
    );
    assert_eq!(
        resolve_modal_display(
            Rect {
                x: 1910,
                y: 100,
                width: 400,
                height: 300,
            },
            &displays,
        ),
        Some(ModalDisplayRef {
            id: 2,
            built_in: false,
        })
    );
    let long_owner = "安全".repeat(80);
    let long_title = "提示".repeat(80);
    let mut c = cand("hwnd:utf8", 9, Some(&long_owner), "ConsentUI", &long_title);
    c.uipi_blocked = Some(true);
    let m = classify_desktop_system_modal(&c).unwrap();
    assert_eq!(m.owner_name.chars().count(), MAX_MODAL_OWNER_NAME_CHARS);
    assert_eq!(
        m.title.as_ref().unwrap().chars().count(),
        MAX_MODAL_TITLE_CHARS
    );
    let mut empty_title = cand("hwnd:empty", 10, Some("consent.exe"), "ConsentUI", "   ");
    empty_title.uipi_blocked = Some(true);
    assert!(
        classify_desktop_system_modal(&empty_title)
            .unwrap()
            .title
            .is_none()
    );
}
