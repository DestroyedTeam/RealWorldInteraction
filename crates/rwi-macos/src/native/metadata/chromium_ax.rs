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
/// Cold-launched Chromium/Electron/Gecko windows can expose only 3 AppKit traffic-light
/// buttons for ~1.5-2.4s before the content AX tree materializes (`RWI-TICKET-20261214-002`
/// BUG-A2-1). Exits immediately on the first poll once content children materialize.
const COLD_SETTLE_CONTENT_WAIT_MS: u64 = 2_500;
const COLD_SETTLE_MAX_MS: u64 = 2_800;
/// Chromium/Electron exposes readable AX trees within ~150ms of cold `AXManualAccessibility`
/// activation, but silently drops `AXUIElementPerformAction`/`AXValue` writes for the first
/// ~2.2s (`RWI-PROP-20261213-001`, hush#506/#508). Applied at most once per cold-activated PID.
const COLD_ACTION_READY_MS: u64 = 2_300;
const COLD_ACTION_POLL_MS: u64 = 50;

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
    /// Gecko / Firefox browsers (Firefox, Firefox Developer Edition/Nightly, LibreWolf,
    /// Waterfox, Zen Browser, Floorp): lazily materialize the Gecko AX tree when
    /// `AXEnhancedUserInterface` is enabled (`RWI-TICKET-20261214-002` BUG-A2-6).
    GeckoBrowser,
}

pub(in crate::native) fn is_excluded_name(text: &str) -> bool {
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
pub(in crate::native) fn precheck_process_allowed<'a>(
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
    if contents.join("MacOS/XUL").exists() || contents.join("Frameworks/XUL.framework").exists() {
        return Some(ChromiumAxMode::GeckoBrowser);
    }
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
    if ["firefox", "librewolf", "waterfox", "zen browser", "floorp"]
        .iter()
        .any(|kw| lower.contains(kw))
        || matches!(lower.as_str(), "zen" | "nightly")
    {
        return Some(ChromiumAxMode::GeckoBrowser);
    }
    None
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ActivationEntry {
    verified: bool,
    attempts: u8,
    cold_activated_at: Option<Instant>,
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

fn record_activation_result(
    pid: u32,
    process: &str,
    verified: bool,
    cold_activated_at: Option<Instant>,
) {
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
    if entry.cold_activated_at.is_none() {
        entry.cold_activated_at = cold_activated_at;
    }
}

fn cold_activated_at_for(pid: u32, process: &str) -> Option<Instant> {
    let cache = ACTIVATED_PIDS.get_or_init(|| Mutex::new(HashMap::new()));
    cache.lock().ok().and_then(|guard| {
        guard
            .get(&(pid, process.to_owned()))
            .and_then(|e| e.cold_activated_at)
    })
}

fn clear_cold_activated_at(pid: u32, process: &str) {
    let cache = ACTIVATED_PIDS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = cache.lock()
        && let Some(entry) = guard.get_mut(&(pid, process.to_owned()))
    {
        entry.cold_activated_at = None;
    }
}

fn live_dispatch_budget() -> rwi_core::Result<Option<Duration>> {
    match rwi_core::operation::dispatch_budget() {
        Ok(remaining) => Ok(Some(remaining)),
        Err(err) if err.code == "dispatch_budget_unavailable" => {
            rwi_core::operation::checkpoint("macos_chromium_ax_action_ready")?;
            Ok(None)
        }
        Err(err) => Err(err),
    }
}

fn wait_until_cold_action_ready(
    ready_window: Duration,
    poll_step: Duration,
    mut elapsed_fn: impl FnMut() -> Duration,
    mut sleep_fn: impl FnMut(Duration),
    mut budget_fn: impl FnMut() -> rwi_core::Result<Option<Duration>>,
) -> rwi_core::Result<bool> {
    loop {
        let remaining = ready_window.saturating_sub(elapsed_fn());
        if remaining.is_zero() {
            budget_fn()?;
            return Ok(true);
        }
        let sleep_dur = match budget_fn()? {
            Some(budget) => remaining.min(poll_step).min(budget),
            None => remaining.min(poll_step),
        };
        sleep_fn(sleep_dur);
    }
}

/// Bounded once-per-process action-readiness gate for cold-activated Chromium/Electron apps
/// (`RWI-PROP-20261213-001`, `AUDIT-20261213-013` B1). Already-warm and native AppKit/SwiftUI/Qt
/// processes take 0ms; active cooperative lease deadlines (`dispatch_budget`) strictly clamp every
/// wait slice and fail closed without clearing `cold_activated_at` on expiry or cancellation.
pub(in crate::native) fn wait_for_cold_action_readiness(
    pid: u32,
    process: &str,
) -> rwi_core::Result<()> {
    let Some(activated_at) = cold_activated_at_for(pid, process) else {
        return Ok(());
    };
    wait_until_cold_action_ready(
        Duration::from_millis(COLD_ACTION_READY_MS),
        Duration::from_millis(COLD_ACTION_POLL_MS),
        || activated_at.elapsed(),
        std::thread::sleep,
        live_dispatch_budget,
    )?;
    clear_cold_activated_at(pid, process);
    Ok(())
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
        ChromiumAxMode::FlutterApp | ChromiumAxMode::GeckoBrowser => enhanced,
    }
}

#[derive(Debug, Clone, Copy)]
struct ColdSettleConfig {
    max_wait: Duration,
    content_wait: Duration,
    poll_step: Duration,
}

/// Pure bounded cold-activation settle loop (`RWI-TICKET-20261214-002` BUG-A2-1):
/// exits immediately on the first poll once both `verified` and `materialized` hold,
/// waits up to `content_wait` while `verified && !materialized`, and honors cancellation.
fn settle_cold_activation(
    cfg: ColdSettleConfig,
    mut elapsed_fn: impl FnMut() -> Duration,
    mut sleep_fn: impl FnMut(Duration),
    mut checkpoint_fn: impl FnMut() -> rwi_core::Result<()>,
    mut read_verified: impl FnMut() -> bool,
    mut read_materialized: impl FnMut() -> bool,
) -> (bool, bool) {
    let mut verified = read_verified();
    let mut materialized = false;
    while elapsed_fn() < cfg.max_wait {
        if checkpoint_fn().is_err() {
            break;
        }
        if verified {
            materialized = read_materialized();
            if materialized || elapsed_fn() >= cfg.content_wait {
                break;
            }
        }
        sleep_fn(cfg.poll_step);
        verified = read_verified();
    }
    (verified, materialized)
}

/// Return `true` iff the window's direct AX children represent materialized app/DOM
/// content rather than ONLY the 3 AppKit window chrome traffic-light buttons
/// (`AXCloseButton`, `AXMinimizeButton`, `AXFullScreenButton`/`AXZoomButton`).
/// (`RWI-TICKET-20261213-025`: prevents cold-launched Chromium/Vivaldi/Electron
/// from breaking out of `ensure_enabled_once` on iteration 0 with 3 controls.)
fn window_children_materialized(child_roles: &[Option<&str>]) -> bool {
    child_roles.len() > 3
        || child_roles.iter().any(|role| {
            matches!(
                role.as_deref(),
                Some(
                    "AXWebArea"
                        | "AXScrollArea"
                        | "AXGroup"
                        | "AXSplitGroup"
                        | "AXTabGroup"
                        | "AXToolbar"
                        | "AXOutline"
                        | "AXTable"
                        | "AXList"
                )
            )
        })
}

fn window_has_materialized_children(
    application: &Cf,
    target_window: u32,
    deadline: Instant,
) -> bool {
    if Instant::now() >= deadline {
        return false;
    }
    let Some(windows) = application
        .attr("AXWindows")
        .ok()
        .and_then(|v| unsafe { ffi::array(v.0, 16) }.ok())
    else {
        return false;
    };
    let check_window = |w: &Cf| -> bool {
        if Instant::now() >= deadline {
            return false;
        }
        w.children()
            .map(|children| {
                let mut roles = Vec::new();
                for child in children.iter().take(6) {
                    if Instant::now() >= deadline {
                        return false;
                    }
                    roles.push(child.attr("AXRole").ok().and_then(|r| r.string().ok()));
                }
                let role_refs: Vec<Option<&str>> = roles.iter().map(|r| r.as_deref()).collect();
                window_children_materialized(&role_refs)
            })
            .unwrap_or(false)
    };
    for w in &windows {
        if Instant::now() >= deadline {
            return false;
        }
        if ffi::window_number_for_ax_element(w) == Some(target_window) {
            return check_window(w);
        }
    }
    // Never short-circuit on an arbitrary unmatched window when target_window is absent or unreadable.
    false
}

/// Enable Chromium/Electron/CEF/Flutter lazy accessibility per `(pid, process)`.
/// Already-verified processes return immediately with 0ms wait; cold activations accept both
/// `kAXErrorSuccess (0)` and Chromium's `kAXErrorNotImplemented (-25208)`, verify via readback,
/// and poll boundedly before marking verified.
pub(super) fn ensure_enabled_once(pid: u32, process: &str, application: &Cf, target_window: u32) {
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
        record_activation_result(pid, process, true, None);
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
                | ChromiumAxMode::GeckoBrowser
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
        record_activation_result(pid, process, false, None);
        return;
    }
    let start = Instant::now();
    let settle_deadline = start + Duration::from_millis(COLD_SETTLE_MAX_MS);
    let (verified, materialized) = settle_cold_activation(
        ColdSettleConfig {
            max_wait: Duration::from_millis(COLD_SETTLE_MAX_MS),
            content_wait: Duration::from_millis(COLD_SETTLE_CONTENT_WAIT_MS),
            poll_step: Duration::from_millis(COLD_SETTLE_POLL_MS),
        },
        || start.elapsed(),
        std::thread::sleep,
        || rwi_core::operation::checkpoint("macos_chromium_ax_settle"),
        || readback_active(application, mode),
        || window_has_materialized_children(application, target_window, settle_deadline),
    );
    let cold_at = matches!(
        mode,
        ChromiumAxMode::ChromiumBrowser | ChromiumAxMode::ElectronApp
    )
    .then_some(start);
    record_activation_result(pid, process, verified && materialized, cold_at);
}

#[cfg(test)]
#[path = "chromium_ax_tests.rs"]
mod tests;
