//! Portable Windows integrity/UIPI and process-architecture classification.
//! Native Win32 token/WOW64 queries feed these pure rules; no hidden elevation.
use serde::Serialize;

pub const INTEGRITY_UNTRUSTED: u32 = 0x0000;
pub const INTEGRITY_LOW: u32 = 0x1000;
pub const INTEGRITY_MEDIUM: u32 = 0x2000;
pub const INTEGRITY_MEDIUM_PLUS: u32 = 0x2100;
pub const INTEGRITY_HIGH: u32 = 0x3000;
pub const INTEGRITY_SYSTEM: u32 = 0x4000;
pub const INTEGRITY_PROTECTED: u32 = 0x5000;

pub const IMAGE_MACHINE_UNKNOWN: u16 = 0x0000;
pub const IMAGE_MACHINE_I386: u16 = 0x014c;
pub const IMAGE_MACHINE_AMD64: u16 = 0x8664;
pub const IMAGE_MACHINE_ARM64: u16 = 0xaa64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TargetSecurityFacts {
    pub target_pid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process_name: Option<String>,
    pub agent_integrity_rid: Option<u32>,
    pub agent_integrity: Option<&'static str>,
    pub agent_ui_access: Option<bool>,
    pub target_integrity_rid: Option<u32>,
    pub target_integrity: Option<&'static str>,
    pub target_elevated: Option<bool>,
    pub uipi_blocked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uipi_inferred_from_access_denied: Option<bool>,
    pub process_arch: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probe_error: Option<String>,
}

pub fn integrity_label(rid: u32) -> &'static str {
    match rid {
        INTEGRITY_UNTRUSTED => "untrusted",
        r if r < INTEGRITY_LOW => "untrusted_custom",
        INTEGRITY_LOW => "low",
        r if r < INTEGRITY_MEDIUM => "low_custom",
        INTEGRITY_MEDIUM => "medium",
        INTEGRITY_MEDIUM_PLUS => "medium_plus",
        r if r < INTEGRITY_HIGH => "medium_custom",
        INTEGRITY_HIGH => "high",
        r if r < INTEGRITY_SYSTEM => "high_custom",
        INTEGRITY_SYSTEM => "system",
        r if r < INTEGRITY_PROTECTED => "system_custom",
        _ => "protected",
    }
}

/// Windows UIPI drops lower-IL SendInput/PostMessage directed at higher-IL
/// windows. `uiAccess` only bridges up to High IL (never System/Protected).
pub fn uipi_blocks(agent_rid: u32, agent_ui_access: bool, target_rid: u32) -> bool {
    if target_rid <= agent_rid {
        return false;
    }
    if agent_ui_access {
        target_rid >= INTEGRITY_SYSTEM
    } else {
        true
    }
}

/// Fail-closed UIPI inference when `OpenProcess` / `OpenProcessToken` returns
/// `E_ACCESSDENIED` (`0x80070005`) or `ERROR_ACCESS_DENIED` (`5`) while the
/// agent runs below `INTEGRITY_SYSTEM` (e.g. targeting `SYSTEM` / `Protected`
/// or cross-privilege admin processes like `csrss.exe` / elevated services).
pub fn infer_uipi_from_access_denied(agent_rid: Option<u32>, error_code: u32) -> Option<bool> {
    let is_access_denied = error_code == 0x8007_0005 || error_code == 5;
    if is_access_denied && agent_rid.is_some_and(|rid| rid < INTEGRITY_SYSTEM) {
        Some(true)
    } else {
        None
    }
}

/// Classify `IsWow64Process2` output (`process_machine == 0` means native host arch).
pub fn process_arch_label(process_machine: u16, native_machine: u16) -> &'static str {
    match (process_machine, native_machine) {
        (IMAGE_MACHINE_UNKNOWN, IMAGE_MACHINE_ARM64) => "arm64",
        (IMAGE_MACHINE_UNKNOWN, IMAGE_MACHINE_AMD64) => "x64",
        (IMAGE_MACHINE_UNKNOWN, IMAGE_MACHINE_I386) => "x86",
        (IMAGE_MACHINE_UNKNOWN, _) => "native_unknown",
        (IMAGE_MACHINE_AMD64, IMAGE_MACHINE_ARM64) => "x64_emulated_on_arm64",
        (IMAGE_MACHINE_I386, IMAGE_MACHINE_ARM64) => "x86_emulated_on_arm64",
        (IMAGE_MACHINE_I386, IMAGE_MACHINE_AMD64) => "x86_wow64",
        (IMAGE_MACHINE_ARM64, _) => "arm64",
        (IMAGE_MACHINE_AMD64, _) => "x64",
        (IMAGE_MACHINE_I386, _) => "x86",
        _ => "unknown",
    }
}

/// Classify a Win32 popup/top-level window conservatively from native style and
/// class facts; never infer business intent from window titles.
pub fn win32_popup_kind(
    class: &str,
    is_owned: bool,
    is_active_popup: bool,
    is_menu_owner: bool,
    is_tool_window: bool,
    is_popup_style: bool,
) -> &'static str {
    if is_menu_owner || class == "#32768" {
        "menu"
    } else if class == "#32770" || class == "MsiDialogCloseClass" || is_active_popup {
        "dialog"
    } else if is_tool_window {
        "panel"
    } else if is_owned || is_popup_style {
        "popup"
    } else {
        "standard"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uipi_blocks_higher_integrity_targets_without_ui_access() {
        assert!(!uipi_blocks(INTEGRITY_MEDIUM, false, INTEGRITY_LOW));
        assert!(!uipi_blocks(INTEGRITY_MEDIUM, false, INTEGRITY_MEDIUM));
        assert!(uipi_blocks(INTEGRITY_MEDIUM, false, INTEGRITY_MEDIUM_PLUS));
        assert!(uipi_blocks(INTEGRITY_MEDIUM, false, INTEGRITY_HIGH));
        assert!(uipi_blocks(INTEGRITY_MEDIUM, false, INTEGRITY_SYSTEM));
        assert!(!uipi_blocks(INTEGRITY_HIGH, false, INTEGRITY_HIGH));
        assert!(uipi_blocks(INTEGRITY_HIGH, false, INTEGRITY_SYSTEM));
        assert!(!uipi_blocks(INTEGRITY_MEDIUM, true, INTEGRITY_HIGH));
        assert!(uipi_blocks(INTEGRITY_MEDIUM, true, INTEGRITY_SYSTEM));
    }

    #[test]
    fn integrity_and_arm64_wow64_labels_are_explicit() {
        assert_eq!(integrity_label(INTEGRITY_LOW), "low");
        assert_eq!(integrity_label(INTEGRITY_MEDIUM), "medium");
        assert_eq!(integrity_label(INTEGRITY_HIGH), "high");
        assert_eq!(integrity_label(INTEGRITY_SYSTEM), "system");
        assert_eq!(
            process_arch_label(IMAGE_MACHINE_UNKNOWN, IMAGE_MACHINE_ARM64),
            "arm64"
        );
        assert_eq!(
            process_arch_label(IMAGE_MACHINE_AMD64, IMAGE_MACHINE_ARM64),
            "x64_emulated_on_arm64"
        );
        assert_eq!(
            process_arch_label(IMAGE_MACHINE_I386, IMAGE_MACHINE_ARM64),
            "x86_emulated_on_arm64"
        );
        assert_eq!(
            process_arch_label(IMAGE_MACHINE_UNKNOWN, IMAGE_MACHINE_AMD64),
            "x64"
        );
    }

    #[test]
    fn win32_popup_kind_distinguishes_menus_dialogs_panels_and_standard_windows() {
        assert_eq!(
            win32_popup_kind("#32768", false, false, false, false, true),
            "menu"
        );
        assert_eq!(
            win32_popup_kind("AnyClass", false, false, true, false, false),
            "menu"
        );
        assert_eq!(
            win32_popup_kind("#32770", true, false, false, false, true),
            "dialog"
        );
        assert_eq!(
            win32_popup_kind("MsiDialogCloseClass", false, false, false, false, false),
            "dialog"
        );
        assert_eq!(
            win32_popup_kind("CustomModal", true, true, false, false, false),
            "dialog"
        );
        assert_eq!(
            win32_popup_kind("FloatingTool", true, false, false, true, true),
            "panel"
        );
        assert_eq!(
            win32_popup_kind("SunAwtFrame", false, false, false, false, false),
            "standard"
        );
    }

    #[test]
    fn target_security_facts_serialization_omits_absent_probe_error() {
        let facts = TargetSecurityFacts {
            target_pid: 4242,
            process_name: Some("Taskmgr.exe".into()),
            agent_integrity_rid: Some(INTEGRITY_MEDIUM),
            agent_integrity: Some(integrity_label(INTEGRITY_MEDIUM)),
            agent_ui_access: Some(false),
            target_integrity_rid: Some(INTEGRITY_HIGH),
            target_integrity: Some(integrity_label(INTEGRITY_HIGH)),
            target_elevated: Some(true),
            uipi_blocked: Some(uipi_blocks(INTEGRITY_MEDIUM, false, INTEGRITY_HIGH)),
            uipi_inferred_from_access_denied: None,
            process_arch: Some(process_arch_label(
                IMAGE_MACHINE_UNKNOWN,
                IMAGE_MACHINE_ARM64,
            )),
            probe_error: None,
        };
        let v = serde_json::to_value(&facts).unwrap();
        assert_eq!(v["uipi_blocked"], true);
        assert_eq!(v["process_name"], "Taskmgr.exe");
        assert_eq!(v["process_arch"], "arm64");
        assert!(v.get("probe_error").is_none());
        assert!(v.get("uipi_inferred_from_access_denied").is_none());
    }

    #[test]
    fn access_denied_probe_fails_closed_for_non_system_agent() {
        assert_eq!(
            infer_uipi_from_access_denied(Some(INTEGRITY_MEDIUM), 0x8007_0005),
            Some(true)
        );
        assert_eq!(
            infer_uipi_from_access_denied(Some(INTEGRITY_HIGH), 0x8007_0005),
            Some(true)
        );
        assert_eq!(
            infer_uipi_from_access_denied(Some(INTEGRITY_SYSTEM), 0x8007_0005),
            None
        );
        assert_eq!(
            infer_uipi_from_access_denied(Some(INTEGRITY_MEDIUM), 0x8007_0057),
            None
        );
    }
}
