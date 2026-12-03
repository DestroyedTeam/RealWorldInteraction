//! One-time macOS Accessibility bridge activation for lazy Chromium, Electron, CEF, and Flutter apps.
//! Never toggles repeatedly, never touches native AppKit/SwiftUI/Qt/Java apps or WeChat, and never
//! elevates permissions or activates windows.
use super::super::{Cf, ffi};
use core_foundation::{base::TCFType, boolean::CFBoolean, string::CFString};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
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
    /// Flutter Desktop macOS apps (`FlutterMacOS.framework` / `AXPlatformNodeCocoa`):
    /// lazily materialize the Dart Semantics AX tree when `AXEnhancedUserInterface` is enabled.
    FlutterApp,
}

fn is_excluded_name(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    lower.contains("wechat") || lower.contains("weixin") || lower.contains("微信")
}

/// Inspect `<Bundle>.app/Contents/Frameworks` from an executable path without spawning subprocesses.
pub(super) fn classify_executable_bundle_path(exec_path: &Path) -> Option<ChromiumAxMode> {
    let path_str = exec_path.to_string_lossy();
    if is_excluded_name(&path_str) {
        return None;
    }
    let contents = exec_path
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "Contents"))?;
    let frameworks = contents.join("Frameworks");
    if !frameworks.is_dir() {
        return None;
    }
    if frameworks.join("FlutterMacOS.framework").exists() {
        return Some(ChromiumAxMode::FlutterApp);
    }
    if frameworks.join("Electron Framework.framework").exists()
        || frameworks
            .join("Chromium Embedded Framework.framework")
            .exists()
    {
        return Some(ChromiumAxMode::ElectronApp);
    }
    None
}

fn process_executable_path(pid: u32) -> Option<PathBuf> {
    if pid == 0 || pid > i32::MAX as u32 {
        return None;
    }
    let mut buf = vec![0u8; 4096];
    let len = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if len <= 0 || (len as usize) > buf.len() {
        return None;
    }
    buf.truncate(len as usize);
    String::from_utf8(buf).ok().map(PathBuf::from)
}

pub(super) fn classify_chromium_electron_app(app_title: &str) -> Option<ChromiumAxMode> {
    let lower = app_title.trim().to_ascii_lowercase();
    if lower.is_empty() || is_excluded_name(&lower) {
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
        "opencode",
        "balenaetcher",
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

/// Enable Chromium/Electron/CEF/Flutter lazy accessibility at most once per `(pid, process)`.
pub(super) fn ensure_enabled_once(pid: u32, process: &str, application: &Cf) {
    let title = application
        .attr("AXTitle")
        .ok()
        .and_then(|v| v.string().ok())
        .unwrap_or_default();
    if is_excluded_name(&title) {
        return;
    }
    let mode = classify_chromium_electron_app(&title).or_else(|| {
        process_executable_path(pid).and_then(|path| classify_executable_bundle_path(&path))
    });
    let Some(mode) = mode else {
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
        if matches!(
            mode,
            ChromiumAxMode::ChromiumBrowser | ChromiumAxMode::ElectronApp
        ) && ffi::AXUIElementSetAttributeValue(
            application.0,
            manual.as_concrete_TypeRef().cast(),
            yes.as_concrete_TypeRef().cast(),
        ) == 0
        {
            enabled_any = true;
        }
        if matches!(
            mode,
            ChromiumAxMode::ChromiumBrowser
                | ChromiumAxMode::ElectronApp
                | ChromiumAxMode::FlutterApp
        ) && ffi::AXUIElementSetAttributeValue(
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
        // Give the Chromium/Electron/Flutter renderer one short settle beat on first activation
        // so the initial AX tree populates before the caller's first snapshot walk.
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

    #[test]
    fn bundle_framework_classifier_detects_flutter_electron_and_excludes_wechat() {
        let base = std::env::temp_dir().join(format!("rwi-bundle-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);

        let flutter_exec = base.join("DemoFlutter.app/Contents/MacOS/DemoFlutter");
        std::fs::create_dir_all(
            base.join("DemoFlutter.app/Contents/Frameworks/FlutterMacOS.framework"),
        )
        .unwrap();
        assert_eq!(
            classify_executable_bundle_path(&flutter_exec),
            Some(ChromiumAxMode::FlutterApp)
        );

        let electron_exec = base.join("CustomReact.app/Contents/MacOS/CustomReact");
        std::fs::create_dir_all(
            base.join("CustomReact.app/Contents/Frameworks/Electron Framework.framework"),
        )
        .unwrap();
        assert_eq!(
            classify_executable_bundle_path(&electron_exec),
            Some(ChromiumAxMode::ElectronApp)
        );

        let wechat_exec = base.join("WeChat.app/Contents/MacOS/WeChat");
        std::fs::create_dir_all(
            base.join("WeChat.app/Contents/Frameworks/Electron Framework.framework"),
        )
        .unwrap();
        assert_eq!(classify_executable_bundle_path(&wechat_exec), None);

        let native_exec = base.join("NativeSwift.app/Contents/MacOS/NativeSwift");
        std::fs::create_dir_all(base.join("NativeSwift.app/Contents/Frameworks")).unwrap();
        assert_eq!(classify_executable_bundle_path(&native_exec), None);

        let _ = std::fs::remove_dir_all(&base);
    }
}
