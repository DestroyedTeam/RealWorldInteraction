//! Portable Windows 11 interruption, third-party ad/app popup, elevated UIPI
//! modal, capture-protected (`WDA_EXCLUDEFROMCAPTURE` / `WDA_MONITOR`), and
//! click-through / IME non-blocking overlay classification.
//!
//! Pure rules fed by native Win32 style, process-name, integrity, and display
//! affinity facts; never performs hidden bypasses or UI elevation.
use serde::Serialize;

pub const WS_POPUP_MASK: u32 = 0x8000_0000;
pub const WS_CAPTION_MASK: u32 = 0x00C0_0000;
pub const WS_EX_TRANSPARENT_MASK: u32 = 0x0000_0020;
pub const WS_EX_TOPMOST_MASK: u32 = 0x0000_0008;
pub const WS_EX_TOOLWINDOW_MASK: u32 = 0x0000_0080;
pub const WS_EX_LAYERED_MASK: u32 = 0x0008_0000;
pub const WS_EX_NOACTIVATE_MASK: u32 = 0x0800_0000;

pub const WDA_NONE_VALUE: u32 = 0x0000_0000;
pub const WDA_MONITOR_VALUE: u32 = 0x0000_0001;
pub const WDA_EXCLUDEFROMCAPTURE_VALUE: u32 = 0x0000_0011;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupStyleFacts<'a> {
    pub class: &'a str,
    pub title: &'a str,
    pub process_name: Option<&'a str>,
    pub style: u32,
    pub ex_style: u32,
    pub display_affinity: u32,
    pub uipi_blocked: Option<bool>,
    pub target_elevated: Option<bool>,
    pub owned_by_target: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InterruptionClassification {
    pub interruption_class: &'static str,
    pub popup_subtype: &'static str,
    pub requires_human_action: bool,
    pub system_modal_likely: bool,
    pub capture_protected: bool,
    pub recommended_action: &'static str,
}

pub fn display_affinity_label(affinity: u32) -> &'static str {
    match affinity {
        WDA_NONE_VALUE => "none",
        WDA_MONITOR_VALUE => "monitor_only",
        WDA_EXCLUDEFROMCAPTURE_VALUE => "exclude_from_capture",
        _ => "other_protected",
    }
}

pub fn is_capture_protected(affinity: u32) -> bool {
    affinity != WDA_NONE_VALUE
}

/// True for shell backdrops, RWI's own cursor/panel overlays, non-blocking IME
/// or tooltip surfaces, and click-through HUDs (`WS_EX_LAYERED | WS_EX_TRANSPARENT`).
pub fn is_non_blocking_overlay(class: &str, ex_style: u32) -> bool {
    if matches!(
        class,
        "RWI.PointerFeedback.v1"
            | "RWI.LivePanel.v1"
            | "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "DummyDWMListenerWindow"
            | "EdgeUiInputTopWndClass"
            | "ForegroundStaging"
            | "MSCTFIME UI"
            | "IME"
            | "CiceroUIWndFrame"
            | "tooltips_class32"
            | "SysShadow"
            | "TaskListThumbnailWnd"
    ) {
        return true;
    }
    (ex_style & WS_EX_LAYERED_MASK) != 0 && (ex_style & WS_EX_TRANSPARENT_MASK) != 0
}

pub fn interruption_priority(class: &str) -> u8 {
    match class {
        "protected_security_modal" => 5,
        "elevated_uipi_modal" => 4,
        "dismissible_os_dialog" => 3,
        "app_popup_overlay" => 2,
        _ => 1,
    }
}

pub fn classify_interruption(facts: &PopupStyleFacts<'_>) -> InterruptionClassification {
    let cls = facts.class;
    let ttl = facts.title.trim();
    let ttl_lower = ttl.to_ascii_lowercase();
    let proc_lower = facts
        .process_name
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let capture_protected = is_capture_protected(facts.display_affinity);
    let is_topmost = (facts.ex_style & WS_EX_TOPMOST_MASK) != 0;
    let is_tool_window = (facts.ex_style & WS_EX_TOOLWINDOW_MASK) != 0;
    let is_no_activate = (facts.ex_style & WS_EX_NOACTIVATE_MASK) != 0;
    let is_popup_style = (facts.style & WS_POPUP_MASK) != 0;
    let has_caption = (facts.style & WS_CAPTION_MASK) == WS_CAPTION_MASK;
    let uipi_blocked = facts.uipi_blocked == Some(true);

    // 1. Protected security / credential / SmartScreen / Firewall / capture-protected modals.
    if let Some(subtype) = protected_security_subtype(
        cls,
        ttl,
        &ttl_lower,
        &proc_lower,
        capture_protected,
        uipi_blocked,
    ) {
        return InterruptionClassification {
            interruption_class: "protected_security_modal",
            popup_subtype: subtype,
            requires_human_action: true,
            system_modal_likely: true,
            capture_protected,
            recommended_action: "escalate_to_human_and_wait",
        };
    }

    // 2. Any other higher-IL process blocked by Windows UIPI from the agent's current IL.
    if uipi_blocked {
        let subtype = if is_os_dialog_class(cls) || is_popup_style || is_tool_window {
            "elevated_uipi_dialog"
        } else {
            "elevated_uipi_window"
        };
        return InterruptionClassification {
            interruption_class: "elevated_uipi_modal",
            popup_subtype: subtype,
            requires_human_action: true,
            system_modal_likely: true,
            capture_protected,
            recommended_action: "escalate_to_human_or_run_elevated",
        };
    }

    // 3. UIPI-compatible OS dialogs, toasts, installers, WER crash & Open With prompts.
    if let Some(subtype) = os_dialog_subtype(cls, ttl, &ttl_lower, &proc_lower) {
        return InterruptionClassification {
            interruption_class: "dismissible_os_dialog",
            popup_subtype: subtype,
            requires_human_action: false,
            system_modal_likely: true,
            capture_protected,
            recommended_action: "inspect_or_dismiss_dialog",
        };
    }

    // 4. Third-party app popups, corner ads, promo banners, floating updaters & tool popups.
    if !facts.owned_by_target
        && let Some(subtype) = app_popup_subtype(
            cls,
            ttl,
            is_topmost,
            is_tool_window,
            is_no_activate,
            is_popup_style,
            has_caption,
        )
    {
        return InterruptionClassification {
            interruption_class: "app_popup_overlay",
            popup_subtype: subtype,
            requires_human_action: false,
            system_modal_likely: false,
            capture_protected,
            recommended_action: "inspect_close_or_dismiss_app_popup",
        };
    }

    // 5. Ordinary overlapping user application window.
    InterruptionClassification {
        interruption_class: "ordinary_app_interruption",
        popup_subtype: "standard_app_window",
        requires_human_action: false,
        system_modal_likely: false,
        capture_protected,
        recommended_action: "inspect_dismiss_or_reclaim_foreground",
    }
}

fn protected_security_subtype(
    cls: &str,
    ttl: &str,
    ttl_lower: &str,
    proc_lower: &str,
    capture_protected: bool,
    uipi_blocked: bool,
) -> Option<&'static str> {
    if matches!(cls, "ConsentUI" | "SecureDesktop")
        || proc_lower == "consent.exe"
        || ttl_lower.contains("user account control")
        || ttl.contains("用户帐户控制")
    {
        return Some("uac_consent");
    }
    let win11_firewall_host = (cls == "Shell_SystemDialog" || proc_lower == "pickerhost.exe")
        && (ttl_lower.contains("windows security") || ttl.contains("Windows 安全中心"));
    if win11_firewall_host
        || ttl_lower.contains("windows security alert")
        || ttl_lower.contains("windows defender firewall")
        || ttl.contains("Windows 安全中心警报")
        || ttl.contains("Windows Defender 防火墙")
    {
        return Some("firewall_network_alert");
    }
    if cls == "Credential Dialog Xaml Host"
        || proc_lower == "credentialuibroker.exe"
        || ttl_lower.contains("windows security") && !ttl_lower.contains("security alert")
        || ttl_lower.contains("windows hello")
        || (ttl.contains("Windows 安全中心") && !ttl.contains("警报"))
    {
        return Some("credential_or_hello_prompt");
    }
    if proc_lower == "smartscreen.exe"
        || ttl_lower.contains("smartscreen")
        || ttl_lower.contains("windows protected your pc")
        || ttl.contains("已保护你的电脑")
    {
        return Some("smartscreen_filter");
    }
    if matches!(proc_lower, "csrss.exe" | "winlogon.exe" | "lsass.exe") && uipi_blocked {
        return Some("system_security_modal");
    }
    if capture_protected {
        return Some("capture_protected_modal");
    }
    None
}

pub(crate) fn is_os_dialog_class(cls: &str) -> bool {
    matches!(
        cls,
        "#32770"
            | "Shell_Dialog"
            | "Shell_SystemDialog"
            | "TaskDialog"
            | "OperationStatusWindow"
            | "MsiDialogCloseClass"
            | "NUIDialog"
            | "Xaml_WindowedPopupClass"
    )
}

fn os_dialog_subtype(
    cls: &str,
    ttl: &str,
    ttl_lower: &str,
    proc_lower: &str,
) -> Option<&'static str> {
    if cls == "Windows.UI.Core.CoreWindow"
        && (ttl_lower.contains("notification")
            || ttl_lower.contains("toast")
            || ttl.contains("通知"))
    {
        return Some("win11_os_toast");
    }
    if cls == "Windows.UI.Core.CoreWindow"
        && (ttl_lower.contains("dialog")
            || ttl_lower.contains("quick settings")
            || ttl.contains("提示")
            || matches!(
                proc_lower,
                "shellexperiencehost.exe" | "startmenuexperiencehost.exe"
            ))
    {
        return Some("os_shell_flyout");
    }
    if proc_lower == "openwith.exe" {
        return Some("os_open_with_dialog");
    }
    if matches!(proc_lower, "werfault.exe" | "werfaultsecure.exe") {
        return Some("os_app_crash_wer");
    }
    if matches!(
        proc_lower,
        "musnotificationux.exe" | "musnotification.exe" | "usocoreworker.exe"
    ) {
        return Some("os_windows_update_prompt");
    }
    if cls == "MsiDialogCloseClass" || proc_lower == "msiexec.exe" {
        return Some("os_installer_dialog");
    }
    if cls == "Shell_SystemDim" {
        return Some("system_modal_dim_backdrop");
    }
    if matches!(proc_lower, "useroobebroker.exe" | "pickerhost.exe") {
        return Some("os_privacy_consent_dialog");
    }
    if is_os_dialog_class(cls) {
        return Some("os_file_or_confirm_dialog");
    }
    None
}

fn app_popup_subtype(
    cls: &str,
    ttl: &str,
    is_topmost: bool,
    is_tool_window: bool,
    is_no_activate: bool,
    is_popup_style: bool,
    has_caption: bool,
) -> Option<&'static str> {
    let frameless_popup = (is_popup_style || is_tool_window || is_topmost) && !has_caption;
    if ttl.is_empty() && (is_topmost || is_tool_window || frameless_popup) {
        return Some("borderless_topmost_ad_or_promo");
    }
    if is_topmost && (is_tool_window || is_no_activate || !has_caption) {
        return Some("floating_tool_or_ad_popup");
    }
    if is_topmost {
        return Some("floating_topmost_app_popup");
    }
    if is_tool_window
        || (is_popup_style && !has_caption)
        || cls.contains("ToolSaveBits")
        || cls.contains("PopupDropShadow")
    {
        return Some("app_modal_or_promo_popup");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base<'a>() -> PopupStyleFacts<'a> {
        PopupStyleFacts {
            class: "ExampleWindow",
            title: "Example App",
            process_name: Some("example.exe"),
            style: WS_CAPTION_MASK,
            ex_style: 0,
            display_affinity: WDA_NONE_VALUE,
            uipi_blocked: Some(false),
            target_elevated: Some(false),
            owned_by_target: false,
        }
    }

    #[test]
    fn skips_clickthrough_hud_and_ime_non_blocking_overlays() {
        assert!(is_non_blocking_overlay(
            "WindowsForms10.Window",
            WS_EX_LAYERED_MASK | WS_EX_TRANSPARENT_MASK | WS_EX_TOPMOST_MASK
        ));
        assert!(is_non_blocking_overlay("MSCTFIME UI", 0));
        assert!(is_non_blocking_overlay("tooltips_class32", 0));
        assert!(is_non_blocking_overlay("RWI.PointerFeedback.v1", 0));
        assert!(!is_non_blocking_overlay(
            "WindowsForms10.Window",
            WS_EX_LAYERED_MASK | WS_EX_TOPMOST_MASK | WS_EX_TOOLWINDOW_MASK
        ));
    }

    #[test]
    fn classifies_empty_title_corner_ad_popup_as_app_popup_overlay() {
        let mut f = base();
        f.title = "";
        f.style = WS_POPUP_MASK;
        f.ex_style = WS_EX_TOPMOST_MASK | WS_EX_TOOLWINDOW_MASK | WS_EX_NOACTIVATE_MASK;
        let c = classify_interruption(&f);
        assert_eq!(c.interruption_class, "app_popup_overlay");
        assert_eq!(c.popup_subtype, "borderless_topmost_ad_or_promo");
        assert!(!c.requires_human_action);
        assert!(!c.system_modal_likely);
    }

    #[test]
    fn classifies_titled_topmost_update_banner_as_app_popup_overlay() {
        let mut f = base();
        f.title = "Software Update Available";
        f.ex_style = WS_EX_TOPMOST_MASK | WS_EX_TOOLWINDOW_MASK;
        let c = classify_interruption(&f);
        assert_eq!(c.interruption_class, "app_popup_overlay");
        assert_eq!(c.popup_subtype, "floating_tool_or_ad_popup");
        assert!(!c.requires_human_action);
    }

    #[test]
    fn classifies_wda_capture_protected_modal_as_protected_security_modal() {
        let mut f = base();
        f.title = "DRM Protected Vault Modal";
        f.display_affinity = WDA_EXCLUDEFROMCAPTURE_VALUE;
        let c = classify_interruption(&f);
        assert_eq!(c.interruption_class, "protected_security_modal");
        assert_eq!(c.popup_subtype, "capture_protected_modal");
        assert!(c.requires_human_action);
        assert!(c.capture_protected);
        assert_eq!(display_affinity_label(WDA_NONE_VALUE), "none");
        assert_eq!(display_affinity_label(WDA_MONITOR_VALUE), "monitor_only");
        assert_eq!(
            display_affinity_label(WDA_EXCLUDEFROMCAPTURE_VALUE),
            "exclude_from_capture"
        );
        assert_eq!(display_affinity_label(0x99), "other_protected");
    }

    #[test]
    fn classifies_elevated_uipi_blocked_dialog_and_allows_when_same_il() {
        let mut f = base();
        f.class = "#32770";
        f.title = "Admin Driver Setup";
        f.target_elevated = Some(true);
        f.uipi_blocked = Some(true);
        let blocked = classify_interruption(&f);
        assert_eq!(blocked.interruption_class, "elevated_uipi_modal");
        assert_eq!(blocked.popup_subtype, "elevated_uipi_dialog");
        assert!(blocked.requires_human_action);

        // When agent itself runs at matching High IL, UIPI does not block this dialog.
        f.uipi_blocked = Some(false);
        let matching = classify_interruption(&f);
        assert_eq!(matching.interruption_class, "dismissible_os_dialog");
        assert!(!matching.requires_human_action);
    }

    #[test]
    fn classifies_firewall_smartscreen_credential_and_os_popups() {
        let mut fw = base();
        fw.title = "Windows Security Alert";
        fw.class = "#32770";
        assert_eq!(
            classify_interruption(&fw).popup_subtype,
            "firewall_network_alert"
        );
        assert!(classify_interruption(&fw).requires_human_action);

        let mut ss = base();
        ss.process_name = Some("smartscreen.exe");
        ss.title = "Windows Defender SmartScreen";
        assert_eq!(
            classify_interruption(&ss).popup_subtype,
            "smartscreen_filter"
        );
        assert!(classify_interruption(&ss).requires_human_action);

        let mut ow = base();
        ow.process_name = Some("OpenWith.exe");
        ow.title = "Select an app to open this file";
        let ow_c = classify_interruption(&ow);
        assert_eq!(ow_c.interruption_class, "dismissible_os_dialog");
        assert_eq!(ow_c.popup_subtype, "os_open_with_dialog");
        assert!(!ow_c.requires_human_action);

        let mut wer = base();
        wer.process_name = Some("WerFault.exe");
        wer.title = "App has stopped working";
        assert_eq!(
            classify_interruption(&wer).popup_subtype,
            "os_app_crash_wer"
        );

        let mut toast = base();
        toast.class = "Windows.UI.Core.CoreWindow";
        toast.title = "New notification";
        toast.process_name = Some("ShellExperienceHost.exe");
        let tc = classify_interruption(&toast);
        assert_eq!(tc.interruption_class, "dismissible_os_dialog");
        assert_eq!(tc.popup_subtype, "win11_os_toast");

        // Win11 24H2 Windows Defender Firewall dialog (PickerHost.exe / Shell_SystemDialog)
        // uses title "Windows Security" and pairs with full-screen Shell_SystemDim backdrop.
        let mut fw = base();
        fw.class = "Shell_SystemDialog";
        fw.title = "Windows Security";
        fw.process_name = Some("PickerHost.exe");
        fw.style = WS_POPUP_MASK;
        fw.ex_style = WS_EX_TOPMOST_MASK;
        let fwc = classify_interruption(&fw);
        assert_eq!(fwc.interruption_class, "protected_security_modal");
        assert_eq!(fwc.popup_subtype, "firewall_network_alert");
        assert!(fwc.requires_human_action);

        let mut dim = base();
        dim.class = "Shell_SystemDim";
        dim.title = "";
        dim.process_name = Some("PickerHost.exe");
        dim.style = WS_POPUP_MASK;
        dim.ex_style = WS_EX_TOPMOST_MASK;
        let dimc = classify_interruption(&dim);
        assert_eq!(dimc.interruption_class, "dismissible_os_dialog");
        assert_eq!(dimc.popup_subtype, "system_modal_dim_backdrop");
    }

    #[test]
    fn priority_orders_security_uipi_os_app_popup_ordinary() {
        assert!(
            interruption_priority("protected_security_modal")
                > interruption_priority("elevated_uipi_modal")
        );
        assert!(
            interruption_priority("elevated_uipi_modal")
                > interruption_priority("dismissible_os_dialog")
        );
        assert!(
            interruption_priority("dismissible_os_dialog")
                > interruption_priority("app_popup_overlay")
        );
        assert!(
            interruption_priority("app_popup_overlay")
                > interruption_priority("ordinary_app_interruption")
        );
    }
}
