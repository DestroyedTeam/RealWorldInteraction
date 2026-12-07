//! One-time macOS Accessibility bridge activation for lazy Chromium, Electron, CEF, and Flutter apps.
//! Never toggles repeatedly, never touches native AppKit/SwiftUI/Qt/Java apps or WeChat, and never
//! elevates permissions or activates windows.
use super::super::{Cf, ffi};
use core_foundation::{base::TCFType, boolean::CFBoolean, string::CFString};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

const MAX_TRACKED_PROCESSES: usize = 256;
/// Chromium's `BrowserCrApplication` returns `kAXErrorNotImplemented` (`-25208`) from
/// `AXUIElementSetAttributeValue(..., "AXEnhancedUserInterface", true)` even when the
/// accessibility bridge activates normally.
const AX_ERROR_NOT_IMPLEMENTED: i32 = -25208;
const MAX_ACTIVATION_ATTEMPTS: u8 = 2;
const COLD_SETTLE_POLL_MS: u64 = 50;
const COLD_SETTLE_MIN_READBACK_MS: u64 = 150;
const COLD_SETTLE_MAX_MS: u64 = 1200;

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

pub(super) fn is_excluded_name(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    lower.contains("wechat")
        || lower.contains("weixin")
        || lower.contains("微信")
        || lower.contains("wxwork")
        || lower.contains("wework")
        || lower.contains("wecom")
        || lower.contains("企业微信")
        || lower.contains("企業微信")
}

/// Zero-AX-IPC pre-exclusion gate: requires a verified executable path and rejects
/// any WeChat/WeWork/WeCom match across executable path, bundle identifier, or
/// localized process name BEFORE any AX IPC (including `AXTitle`) is sent.
pub(super) fn precheck_process_allowed<'a>(
    exec_path: Option<&'a Path>,
    bundle_id: Option<&str>,
    localized_name: Option<&str>,
) -> Option<&'a Path> {
    let exec_path = exec_path?;
    let path_str = exec_path.to_string_lossy();
    if is_excluded_name(&path_str)
        || bundle_id.is_some_and(is_excluded_name)
        || localized_name.is_some_and(is_excluded_name)
    {
        return None;
    }
    Some(exec_path)
}

/// Fail-closed classification requiring a verified executable path and checking
/// executable path, bundle identifier, localized name, and title against the
/// WeChat/WeWork/WeCom exclusion list before returning a Chromium/Electron/Flutter mode.
pub(super) fn classify_process_for_ax(
    exec_path: Option<&Path>,
    bundle_id: Option<&str>,
    localized_name: Option<&str>,
    app_title: &str,
) -> Option<ChromiumAxMode> {
    let exec_path = precheck_process_allowed(exec_path, bundle_id, localized_name)?;
    if is_excluded_name(app_title) {
        return None;
    }
    localized_name
        .and_then(classify_chromium_electron_app)
        .or_else(|| classify_chromium_electron_app(app_title))
        .or_else(|| classify_executable_bundle_path(exec_path))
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

pub(super) fn process_executable_path(pid: u32) -> Option<PathBuf> {
    if pid == 0 || pid > i32::MAX as u32 {
        return None;
    }
    let mut buf = vec![0u8; 4096];
    let len = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if len <= 0 || (len as usize) >= buf.len() {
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ActivationEntry {
    verified: bool,
    attempts: u8,
}

static ACTIVATED_PIDS: OnceLock<Mutex<HashMap<(u32, String), ActivationEntry>>> = OnceLock::new();

pub(super) fn ax_set_accepted(status: i32) -> bool {
    status == 0 || status == AX_ERROR_NOT_IMPLEMENTED
}

fn should_attempt_activation(pid: u32, process: &str) -> bool {
    let cache = ACTIVATED_PIDS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(guard) = cache.lock() else {
        return false;
    };
    match guard.get(&(pid, process.to_owned())) {
        Some(entry) => !entry.verified && entry.attempts < MAX_ACTIVATION_ATTEMPTS,
        None => true,
    }
}

fn record_activation_result(pid: u32, process: &str, verified: bool) {
    let cache = ACTIVATED_PIDS.get_or_init(|| Mutex::new(HashMap::new()));
    let Ok(mut guard) = cache.lock() else {
        return;
    };
    let key = (pid, process.to_owned());
    if !guard.contains_key(&key) && guard.len() >= MAX_TRACKED_PROCESSES {
        guard.clear();
    }
    let entry = guard.entry(key).or_default();
    entry.attempts = entry.attempts.saturating_add(1);
    if verified {
        entry.verified = true;
    }
}

fn read_ax_bool(application: &Cf, attr: &str) -> Option<bool> {
    application
        .attr(attr)
        .ok()
        .and_then(|v| unsafe { ffi::boolean(v.0) })
}

fn readback_active(application: &Cf, mode: ChromiumAxMode) -> bool {
    let enhanced = read_ax_bool(application, "AXEnhancedUserInterface") == Some(true);
    let manual = read_ax_bool(application, "AXManualAccessibility") == Some(true);
    match mode {
        ChromiumAxMode::ChromiumBrowser => enhanced || manual,
        ChromiumAxMode::ElectronApp => manual || enhanced,
        ChromiumAxMode::FlutterApp => enhanced,
    }
}

fn window_has_materialized_children(application: &Cf) -> bool {
    application
        .attr("AXWindows")
        .ok()
        .and_then(|v| unsafe { ffi::array(v.0, 16) }.ok())
        .is_some_and(|windows| {
            windows
                .into_iter()
                .take(4)
                .any(|w| w.children().map(|c| c.len() > 1).unwrap_or(false))
        })
}

/// Enable Chromium/Electron/CEF/Flutter lazy accessibility per `(pid, process)`.
/// Already-verified processes return immediately with 0ms wait; cold activations accept both
/// `kAXErrorSuccess (0)` and Chromium's `kAXErrorNotImplemented (-25208)`, verify via readback,
/// and poll boundedly before marking verified.
pub(super) fn ensure_enabled_once(pid: u32, process: &str, application: &Cf) {
    // Gate 1 (zero IPC): skip already-verified or attempt-capped processes immediately.
    if !should_attempt_activation(pid, process) {
        return;
    }
    // Gate 2 (zero AX IPC): verify executable path + NSRunningApplication/NSBundle
    // identity FIRST and fail closed on unreadable PIDs or any WeChat/WeWork/WeCom match
    // BEFORE sending even a single `AXTitle` IPC to the target process.
    let exec_path = process_executable_path(pid);
    let (localized_name, bundle_id) = crate::native::app_icon::process_identity_for_pid(pid);
    let Some(verified_exec) = precheck_process_allowed(
        exec_path.as_deref(),
        bundle_id.as_deref(),
        localized_name.as_deref(),
    ) else {
        return;
    };
    let mode = localized_name
        .as_deref()
        .and_then(classify_chromium_electron_app)
        .or_else(|| classify_executable_bundle_path(verified_exec))
        .or_else(|| {
            let title = application
                .attr("AXTitle")
                .ok()
                .and_then(|v| v.string().ok())
                .unwrap_or_default();
            classify_process_for_ax(
                Some(verified_exec),
                bundle_id.as_deref(),
                localized_name.as_deref(),
                &title,
            )
        });
    let Some(mode) = mode else {
        return;
    };
    // Fast path: if accessibility is already active on this process, record verified with 0ms wait.
    if readback_active(application, mode) {
        record_activation_result(pid, process, true);
        return;
    }
    let yes = CFBoolean::true_value();
    let manual = CFString::new("AXManualAccessibility");
    let enhanced = CFString::new("AXEnhancedUserInterface");
    let mut accepted_any = false;
    unsafe {
        ffi::AXUIElementSetMessagingTimeout(application.0, 0.25);
        if matches!(
            mode,
            ChromiumAxMode::ChromiumBrowser | ChromiumAxMode::ElectronApp
        ) {
            let status = ffi::AXUIElementSetAttributeValue(
                application.0,
                manual.as_concrete_TypeRef().cast(),
                yes.as_concrete_TypeRef().cast(),
            );
            if ax_set_accepted(status) {
                accepted_any = true;
            }
        }
        if matches!(
            mode,
            ChromiumAxMode::ChromiumBrowser
                | ChromiumAxMode::ElectronApp
                | ChromiumAxMode::FlutterApp
        ) {
            let status = ffi::AXUIElementSetAttributeValue(
                application.0,
                enhanced.as_concrete_TypeRef().cast(),
                yes.as_concrete_TypeRef().cast(),
            );
            if ax_set_accepted(status) {
                accepted_any = true;
            }
        }
        ffi::AXUIElementSetMessagingTimeout(application.0, 0.05);
    }
    if !accepted_any {
        record_activation_result(pid, process, false);
        return;
    }
    let start = Instant::now();
    let mut verified = readback_active(application, mode);
    while start.elapsed() < Duration::from_millis(COLD_SETTLE_MAX_MS) {
        if rwi_core::operation::checkpoint("macos_chromium_ax_settle").is_err() {
            break;
        }
        if verified
            && (window_has_materialized_children(application)
                || start.elapsed() >= Duration::from_millis(COLD_SETTLE_MIN_READBACK_MS))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(COLD_SETTLE_POLL_MS));
        verified = readback_active(application, mode);
    }
    record_activation_result(pid, process, verified);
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
            "WXWork",
            "WeWork",
            "WeWorkMac",
            "WeCom",
            "企业微信",
            "企業微信",
        ] {
            assert_eq!(
                classify_chromium_electron_app(excluded),
                None,
                "must not classify {excluded} as Chromium/Electron"
            );
        }
    }

    #[test]
    fn ax_set_accepted_handles_success_and_not_implemented_only() {
        assert!(ax_set_accepted(0));
        assert!(ax_set_accepted(AX_ERROR_NOT_IMPLEMENTED));
        assert!(!ax_set_accepted(-25204));
        assert!(!ax_set_accepted(-25211));
    }

    #[test]
    fn activation_state_retries_unverified_until_bound_and_stops_when_verified() {
        assert!(should_attempt_activation(999_001, "999001:100:1"));
        record_activation_result(999_001, "999001:100:1", false);
        assert!(should_attempt_activation(999_001, "999001:100:1"));
        record_activation_result(999_001, "999001:100:1", true);
        assert!(!should_attempt_activation(999_001, "999001:100:1"));
        // New process epoch starts fresh.
        assert!(should_attempt_activation(999_001, "999001:200:2"));
        // Permanently unverified stops after MAX_ACTIVATION_ATTEMPTS.
        for _ in 0..MAX_ACTIVATION_ATTEMPTS {
            record_activation_result(999_002, "999002:300:1", false);
        }
        assert!(!should_attempt_activation(999_002, "999002:300:1"));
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

    #[test]
    fn classify_process_for_ax_is_fail_closed_and_checks_exec_path_and_bundle_id_before_title() {
        // Missing executable path (proc_pidpath failed) MUST fail closed even for Chrome title.
        assert_eq!(
            classify_process_for_ax(
                None,
                Some("com.google.Chrome"),
                Some("Google Chrome"),
                "Google Chrome"
            ),
            None
        );
        assert!(
            precheck_process_allowed(None, Some("com.google.Chrome"), Some("Google Chrome"))
                .is_none()
        );
        // Spoofed Chrome/Electron titles on WeChat, WeWork, or WeCom executables/bundle IDs MUST be excluded.
        assert_eq!(
            classify_process_for_ax(
                Some(Path::new("/Applications/WeChat.app/Contents/MacOS/WeChat")),
                Some("com.tencent.xinWeChat"),
                Some("WeChat"),
                "Google Chrome"
            ),
            None
        );
        assert_eq!(
            classify_process_for_ax(
                Some(Path::new("/Applications/WeCom.app/Contents/MacOS/WeCom")),
                Some("com.tencent.WeWorkMac"),
                Some("WeCom"),
                "Google Chrome"
            ),
            None
        );
        // Bundle ID exclusion alone must block even with an opaque executable path and Chrome title.
        assert!(
            precheck_process_allowed(
                Some(Path::new("/tmp/custom-helper")),
                Some("com.tencent.WeWorkMac"),
                Some("Helper"),
            )
            .is_none()
        );
        assert_eq!(
            classify_process_for_ax(
                Some(Path::new("/tmp/custom-helper")),
                Some("com.tencent.xinWeChat"),
                Some("Helper"),
                "Google Chrome"
            ),
            None
        );
        assert_eq!(
            classify_process_for_ax(
                Some(Path::new(
                    "/Applications/企業微信.app/Contents/MacOS/WXWork"
                )),
                None,
                Some("企業微信"),
                "Visual Studio Code"
            ),
            None
        );
        // Legitimate Chromium executable path + bundle ID + title classifies normally.
        assert_eq!(
            classify_process_for_ax(
                Some(Path::new(
                    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
                )),
                Some("com.google.Chrome"),
                Some("Google Chrome"),
                "Google Chrome"
            ),
            Some(ChromiumAxMode::ChromiumBrowser)
        );
    }
}
