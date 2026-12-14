//! Fail-closed, bounded, at-most-once Chromium/Electron/WebView2 and
//! LibreOffice VCL (`SALFRAME`) lazy UIA wake-up and post-wake adoption policy.
use super::{WalkOutcome, is_pruning_only_truncation};
use crate::uia_semantics::{is_chromium_uia_window_class, is_excluded_wechat_process};
use std::{collections::HashSet, sync::Mutex, time::Duration};

pub(crate) const MAX_WAKE_PROBES: usize = 256;
pub(crate) const CHROMIUM_WAKE_SETTLE_MS: u64 = 200;

/// Fail-closed LibreOffice / OpenOffice VCL top-level frame check (`BUG-C1-04`):
/// requires BOTH exact window class `"SALFRAME"` AND a known LibreOffice/OpenOffice
/// executable basename (case-insensitive) so unrelated processes are never probed.
pub(crate) fn is_libreoffice_vcl_wake_target(class_name: &str, process_identity: &str) -> bool {
    if class_name != "SALFRAME" {
        return false;
    }
    let basename = process_identity
        .trim()
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        basename.as_str(),
        "soffice.bin"
            | "soffice.exe"
            | "swriter.exe"
            | "scalc.exe"
            | "simpress.exe"
            | "sdraw.exe"
            | "smath.exe"
            | "sbase.exe"
    )
}

fn has_uia_document(elements: &[rwi_core::Element]) -> bool {
    elements
        .iter()
        .any(|element| element.role.as_deref() == Some("UIADocument"))
}

/// Returns `true` when an unscoped Chromium/Electron/WebView2 walk appears to have
/// seen only an empty surface or outer Views browser chrome without a materialized
/// web content `UIADocument` node.
pub(crate) fn needs_chromium_uia_wake(elements: &[rwi_core::Element]) -> bool {
    elements.len() <= 2 || !has_uia_document(elements)
}

fn is_budget_or_error_truncation(truncation: Option<&str>) -> bool {
    truncation.is_some() && !is_pruning_only_truncation(truncation)
}

/// Decides whether a post-wake retry walk should replace the initial walk.
/// Guards against transient UIA tree-rebuild frames and shared-budget timeout
/// truncations that return fewer elements or drop `UIADocument` /
/// `offscreen_rows_omitted` / `passive_text_nodes_omitted` coverage after `WM_GETOBJECT`.
pub(crate) fn should_adopt_wake_retry(
    initial_elements: &[rwi_core::Element],
    initial_outcome: &WalkOutcome,
    retry_elements: &[rwi_core::Element],
    retry_outcome: &WalkOutcome,
) -> bool {
    if retry_elements.is_empty() {
        return false;
    }
    if initial_elements.is_empty() {
        return true;
    }
    let initial_truncated = is_budget_or_error_truncation(initial_outcome.truncation.as_deref());
    let retry_truncated = is_budget_or_error_truncation(retry_outcome.truncation.as_deref());
    if !initial_truncated && retry_truncated && retry_elements.len() < initial_elements.len() {
        return false;
    }
    let initial_has_doc = has_uia_document(initial_elements);
    let retry_has_doc = has_uia_document(retry_elements);
    if retry_has_doc && !initial_has_doc {
        return true;
    }
    if initial_has_doc && !retry_has_doc {
        return false;
    }
    if retry_truncated && !initial_truncated {
        return false;
    }
    let initial_pruned = initial_outcome
        .offscreen_rows_omitted
        .saturating_add(initial_outcome.passive_text_nodes_omitted);
    let retry_pruned = retry_outcome
        .offscreen_rows_omitted
        .saturating_add(retry_outcome.passive_text_nodes_omitted);
    retry_elements.len() > initial_elements.len()
        || (retry_elements.len() == initial_elements.len() && retry_pruned >= initial_pruned)
}

/// Host callbacks for `run_chromium_uia_wake`.
pub(crate) trait ChromiumWakeHost {
    fn is_window(&self) -> bool;
    /// Read-only executable path or process name for the target PID.
    /// Returning `None` MUST fail closed and suppress any Win32 message.
    /// Implementations may retain a read-only kernel process handle across the wake call.
    fn process_identity(&mut self) -> Option<String>;
    fn window_class(&self) -> Option<String>;
    /// Read-only top-level window title for defense-in-depth WeChat exclusion
    /// before sending `WM_GETOBJECT`. `Some("")` denotes a genuinely untitled
    /// window; `None` denotes an unreadable/truncated title and MUST fail closed.
    fn window_title(&self) -> Option<String> {
        Some(String::new())
    }
    /// Read-only liveness check for cached wake entries when the 256-entry probe
    /// cache is full. Returning `false` reclaims entries whose HWND no longer
    /// exists or no longer belongs to `pid`; the default fails closed (`true`) so
    /// live entries are never arbitrarily evicted.
    fn is_entry_alive(&self, _hwnd_raw: usize, _pid: u32) -> bool {
        true
    }
    /// Sends `SendMessageTimeoutW(WM_GETOBJECT, 0, OBJID_CLIENT)` and returns
    /// `true` strictly when the Win32 call returned a non-zero status.
    fn send_wm_getobject(&mut self) -> bool;
    fn sleep(&mut self, duration: Duration);
}

/// Fail-closed, bounded, at-most-once Chromium/Electron/WebView2 & LibreOffice
/// VCL (`SALFRAME`) lazy UIA wake-up.
pub(crate) fn run_chromium_uia_wake(
    probes: &Mutex<HashSet<(usize, u32, String)>>,
    hwnd_raw: usize,
    pid: u32,
    epoch: &str,
    host: &mut impl ChromiumWakeHost,
) -> bool {
    if hwnd_raw == 0 || pid == 0 || !host.is_window() {
        return false;
    }
    // Fail closed BEFORE reading window class or sending any Win32 message:
    // unreadable/protected processes (`None`) or excluded WeChat/WeWork/WeCom
    // binaries are never sent `WM_GETOBJECT`.
    let Some(process_identity) = host.process_identity() else {
        return false;
    };
    if process_identity.trim().is_empty() || is_excluded_wechat_process(&process_identity) {
        return false;
    }
    let Some(class_name) = host.window_class() else {
        return false;
    };
    let Some(title) = host.window_title() else {
        return false;
    };
    if is_excluded_wechat_process(&class_name) || is_excluded_wechat_process(&title) {
        return false;
    }
    if !is_chromium_uia_window_class(&class_name)
        && !is_libreoffice_vcl_wake_target(&class_name, &process_identity)
    {
        return false;
    }
    let key = (hwnd_raw, pid, epoch.to_owned());
    let Ok(mut guard) = probes.lock() else {
        return false;
    };
    if guard.contains(&key) {
        return false;
    }
    if guard.len() >= MAX_WAKE_PROBES {
        // Reclaim only entries whose HWND has closed or changed PID; if all
        // `MAX_WAKE_PROBES` entries remain alive, fail closed without evicting
        // any live identity so no live window is ever re-probed in the same epoch.
        guard.retain(|&(cached_hwnd, cached_pid, _)| host.is_entry_alive(cached_hwnd, cached_pid));
        if guard.len() >= MAX_WAKE_PROBES {
            return false;
        }
    }
    guard.insert(key);
    drop(guard);
    if !host.send_wm_getobject() {
        return false;
    }
    host.sleep(Duration::from_millis(CHROMIUM_WAKE_SETTLE_MS));
    true
}
