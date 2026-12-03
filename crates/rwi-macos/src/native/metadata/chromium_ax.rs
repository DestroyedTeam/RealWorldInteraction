//! One-time macOS Accessibility bridge activation for lazy Chromium/Electron apps.
//! Never toggles repeatedly, never touches native AppKit/SwiftUI apps, and never
//! elevates permissions or activates windows.
use super::super::{Cf, ffi};
use core_foundation::{base::TCFType, boolean::CFBoolean, string::CFString};
use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
    time::Duration,
};

const MAX_TRACKED_PROCESSES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChromiumAxMode {
    /// Chromium browsers (Chrome, Edge, Arc, Brave, Vivaldi, Opera, Chromium):
    /// require `AXEnhancedUserInterface` (plus `AXManualAccessibility`) to expose `AXWebArea` DOM nodes.
    ChromiumBrowser,
    /// Electron / CEF desktop apps (VS Code, Cursor, Slack, Discord, Notion, Obsidian, etc.):
    /// honor `AXManualAccessibility` cleanly without VoiceOver animation side effects.
    ElectronApp,
}

pub(super) fn classify_chromium_electron_app(app_title: &str) -> Option<ChromiumAxMode> {
    let lower = app_title.trim().to_ascii_lowercase();
    if lower.is_empty()
        || lower.contains("wechat")
        || lower.contains("weixin")
        || lower.contains("微信")
    {
        return None;
    }
    if [
        "google chrome",
        "chromium",
        "microsoft edge",
        "brave browser",
        "vivaldi",
        "opera",
        "360chrome",
        "quark",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
        || matches!(lower.as_str(), "chrome" | "edge" | "brave" | "arc")
    {
        return Some(ChromiumAxMode::ChromiumBrowser);
    }
    if [
        "electron",
        "visual studio code",
        "cursor",
        "zcode",
        "slack",
        "discord",
        "notion",
        "obsidian",
        "figma",
        "postman",
        "apifox",
        "linear",
        "t3 code",
        "workbuddy",
        "kiro",
        "trae",
        "antigravity",
        "podman desktop",
        "docker desktop",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
        || matches!(lower.as_str(), "code" | "claude" | "chatgpt")
    {
        return Some(ChromiumAxMode::ElectronApp);
    }
    None
}

static ACTIVATED_PIDS: OnceLock<Mutex<HashSet<(u32, String)>>> = OnceLock::new();

fn mark_once(pid: u32, process: &str) -> bool {
    let cache = ACTIVATED_PIDS.get_or_init(|| Mutex::new(HashSet::new()));
    let Ok(mut guard) = cache.lock() else {
        return false;
    };
    let key = (pid, process.to_owned());
    if guard.contains(&key) {
        return false;
    }
    if guard.len() >= MAX_TRACKED_PROCESSES {
        guard.clear();
    }
    guard.insert(key);
    true
}

/// Enable Chromium/Electron lazy renderer accessibility at most once per `(pid, process)`.
pub(super) fn ensure_enabled_once(pid: u32, process: &str, application: &Cf) {
    let Ok(title) = application.attr("AXTitle").and_then(|v| v.string()) else {
        return;
    };
    let Some(mode) = classify_chromium_electron_app(&title) else {
        return;
    };
    if !mark_once(pid, process) {
        return;
    }
    let yes = CFBoolean::true_value();
    let manual = CFString::new("AXManualAccessibility");
    let enhanced = CFString::new("AXEnhancedUserInterface");
    let mut enabled_any = false;
    unsafe {
        ffi::AXUIElementSetMessagingTimeout(application.0, 0.25);
        if ffi::AXUIElementSetAttributeValue(
            application.0,
            manual.as_concrete_TypeRef().cast(),
            yes.as_concrete_TypeRef().cast(),
        ) == 0
        {
            enabled_any = true;
        }
        if matches!(mode, ChromiumAxMode::ChromiumBrowser)
            && ffi::AXUIElementSetAttributeValue(
                application.0,
                enhanced.as_concrete_TypeRef().cast(),
                yes.as_concrete_TypeRef().cast(),
            ) == 0
        {
            enabled_any = true;
        }
        ffi::AXUIElementSetMessagingTimeout(application.0, 0.05);
    }
    if enabled_any {
        // Give the Chromium/Electron renderer one short settle beat on first activation
        // so the initial AXWebArea tree populates before the caller's first snapshot walk.
        std::thread::sleep(Duration::from_millis(120));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_chromium_browsers_electron_apps_and_excludes_native_and_wechat() {
        assert_eq!(
            classify_chromium_electron_app("Google Chrome"),
            Some(ChromiumAxMode::ChromiumBrowser)
        );
        assert_eq!(
            classify_chromium_electron_app("Chrome"),
            Some(ChromiumAxMode::ChromiumBrowser)
        );
        assert_eq!(
            classify_chromium_electron_app("Edge"),
            Some(ChromiumAxMode::ChromiumBrowser)
        );
        assert_eq!(
            classify_chromium_electron_app("Microsoft Edge"),
            Some(ChromiumAxMode::ChromiumBrowser)
        );
        assert_eq!(
            classify_chromium_electron_app("Arc"),
            Some(ChromiumAxMode::ChromiumBrowser)
        );
        assert_eq!(
            classify_chromium_electron_app("Visual Studio Code"),
            Some(ChromiumAxMode::ElectronApp)
        );
        assert_eq!(
            classify_chromium_electron_app("Code"),
            Some(ChromiumAxMode::ElectronApp)
        );
        assert_eq!(
            classify_chromium_electron_app("Cursor"),
            Some(ChromiumAxMode::ElectronApp)
        );
        assert_eq!(
            classify_chromium_electron_app("Obsidian"),
            Some(ChromiumAxMode::ElectronApp)
        );
        for excluded in [
            "",
            "Finder",
            "Safari",
            "TextEdit",
            "Krita",
            "Clock",
            "Calculator",
            "Preview",
            "Dictionary",
            "Microsoft Excel",
            "Zed",
            "WeChat",
            "微信",
            "Weixin",
        ] {
            assert_eq!(
                classify_chromium_electron_app(excluded),
                None,
                "must not classify {excluded} as Chromium/Electron"
            );
        }
    }

    #[test]
    fn mark_once_deduplicates_same_pid_epoch_and_allows_new_epoch() {
        assert!(mark_once(999_001, "999001:100:1"));
        assert!(!mark_once(999_001, "999001:100:1"));
        assert!(mark_once(999_001, "999001:200:2"));
    }
}
