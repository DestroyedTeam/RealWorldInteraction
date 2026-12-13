use super::*;
use crate::popup_policy::{WDA_EXCLUDEFROMCAPTURE_VALUE, WDA_NONE_VALUE};

fn base_occlusion<'a>(
    window: &'a str,
    pid: u32,
    rec_owner_name: Option<&'a str>,
    sec_process_name: Option<&'a str>,
    class: &'a str,
    title: &'a str,
) -> OcclusionEntryInput<'a> {
    OcclusionEntryInput {
        window,
        pid,
        rec_owner_name,
        sec_process_name,
        class,
        title,
        owned_by_target: false,
        style: 0,
        ex_style: 0,
        display_affinity: WDA_NONE_VALUE,
        target_integrity: Some("medium"),
        target_elevated: Some(false),
        uipi_blocked: Some(false),
        bounds: Some(([0, 0, 800, 600], [100, 100, 400, 300], 0.25)),
    }
}

#[test]
fn occlusion_entry_redacts_wechat_and_wxwork_with_zero_title_or_identity_leak() {
    for (rec_owner, sec_proc, class, title) in [
        (
            Some("WeChat.exe"),
            Some("WeChat.exe"),
            "WeChatMainWndForPC",
            "Secret Private Chat - Alice",
        ),
        (
            None,
            Some("WXWork.exe"),
            "WeWorkWindow",
            "企业微信私聊-机密群",
        ),
        (Some("unknown.exe"), None, "#32770", "微信支付确认"),
    ] {
        let entry = build_redacted_occlusion_entry(&base_occlusion(
            "hwnd:deadbeef",
            98765,
            rec_owner,
            sec_proc,
            class,
            title,
        ));
        assert!(entry["window"].is_null());
        assert!(entry["pid"].is_null());
        assert!(entry["process_name"].is_null());
        assert!(entry["class"].is_null());
        assert!(entry["title"].is_null());
        assert_eq!(entry["redacted_excluded_app"], true);
        assert_eq!(entry["overlap_ratio"], 0.25);
        assert!(entry.get("bounds").is_none());
        let serialized = serde_json::to_string(&entry).unwrap();
        assert!(!serialized.contains("deadbeef"));
        assert!(!serialized.contains("98765"));
        assert!(!serialized.contains("WeChat"));
        assert!(!serialized.contains("WXWork"));
        assert!(!serialized.contains("WeWork"));
        assert!(!serialized.contains("Secret"));
        assert!(!serialized.contains("企业微信"));
        assert!(!serialized.contains("微信"));
    }
}

#[test]
fn occlusion_entry_suppresses_unverified_title_when_owner_unavailable_or_unresolved_uwp() {
    // Protected unreadable process (ERROR_ACCESS_DENIED -> both owner_name and sec.process_name None).
    let mut protected = base_occlusion(
        "hwnd:777",
        4321,
        None,
        None,
        "#32770",
        "Sensitive Protected Password Prompt",
    );
    protected.uipi_blocked = Some(true);
    protected.target_elevated = Some(true);
    let entry = build_redacted_occlusion_entry(&protected);
    assert!(entry["process_name"].is_null());
    assert!(entry["title"].is_null());
    assert_eq!(entry["interruption_class"], "elevated_uipi_modal");
    let serialized = serde_json::to_string(&entry).unwrap();
    assert!(!serialized.contains("Sensitive Protected Password Prompt"));

    // Unresolved UWP ApplicationFrameHost.exe must never resurrect host name or leak title.
    let uwp = base_occlusion(
        "hwnd:888",
        4322,
        None,
        Some("ApplicationFrameHost.exe"),
        "ApplicationFrameWindow",
        "Unresolved UWP Secret Window",
    );
    let uwp_entry = build_redacted_occlusion_entry(&uwp);
    assert!(uwp_entry["process_name"].is_null());
    assert!(uwp_entry["title"].is_null());
    let uwp_serialized = serde_json::to_string(&uwp_entry).unwrap();
    assert!(!uwp_serialized.contains("ApplicationFrameHost"));
    assert!(!uwp_serialized.contains("Unresolved UWP Secret Window"));

    // Ordinary verified app retains its metadata normally.
    let normal = base_occlusion(
        "hwnd:999",
        4323,
        Some("notepad.exe"),
        Some("notepad.exe"),
        "Notepad",
        "notes.txt - Notepad",
    );
    let normal_entry = build_redacted_occlusion_entry(&normal);
    assert_eq!(normal_entry["process_name"], "notepad.exe");
    assert_eq!(normal_entry["title"], "notes.txt - Notepad");
}

#[test]
fn third_party_32770_capture_protected_dialog_does_not_false_positive_as_system_modal() {
    let keepass = DesktopModalCandidate {
        window: "hwnd:kp1",
        pid: 5500,
        owner_name: Some("KeePass.exe"),
        class: "#32770",
        title: "Open Database",
        style: WS_POPUP_MASK,
        ex_style: WS_EX_TOPMOST_MASK,
        display_affinity: WDA_EXCLUDEFROMCAPTURE_VALUE,
        uipi_blocked: Some(false),
        target_elevated: Some(false),
        rectangle: Some(Rect {
            x: 100,
            y: 100,
            width: 480,
            height: 300,
        }),
        display: Some(ModalDisplayRef {
            id: 1,
            built_in: true,
        }),
    };
    assert!(classify_desktop_system_modal(&keepass).is_none());

    // Native TaskDialog with WDA_EXCLUDEFROMCAPTURE remains recognized.
    let mut native_td = keepass;
    native_td.class = "TaskDialog";
    assert_eq!(
        classify_desktop_system_modal(&native_td)
            .unwrap()
            .interruption_class,
        "protected_security_modal"
    );
}
