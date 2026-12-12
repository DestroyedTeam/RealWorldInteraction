//! Fail-closed unfocused `AXValue` guard for WebKit / Safari / `WKWebView` text fields
//! (`RWI-PROP-20261209-004`).
//!
//! macOS WebKit (`AXWebArea`) misroutes `AXUIElementSetAttributeValue(el, "AXValue", ...)`
//! on an unfocused `AXTextField`/`AXTextArea` into whichever sibling text field currently
//! holds focus, silently corrupting the wrong field while returning `kAXErrorSuccess (0)`.
//! Because `computer.set_text` must never implicitly write `AXFocused`, this guard runs
//! read-only before any setter invocation and fails closed with
//! `webkit_set_text_requires_focus` whenever the target is not confirmed focused and lies
//! inside a WebKit `AXWebArea`, while leaving AppKit/SwiftUI and Chromium/Electron/Firefox
//! background `set_text` untouched.
use super::super::*;
use std::path::Path;

const MAX_WEB_AREA_PARENT_HOPS: usize = 64;
const WEB_AREA_WALK_BUDGET_MS: u64 = 100;
pub(super) const WEB_AREA_NODE_TIMEOUT_CAP_SECS: f32 = 0.05;
const MAX_AX_ATTRIBUTE_NAMES: usize = 256;

/// Verified live on macOS 27.3 (`WKWebView` vs Chromium/Electron `AXWebArea`):
/// Chromium exposes `ChromeAXNodeId`; WebKit exposes these `WebAccessibilityObjectWrapperMac`
/// attributes and never exposes `ChromeAXNodeId`.
const CHROMIUM_MARKER_ATTR: &str = "ChromeAXNodeId";
const WEBKIT_WEB_AREA_ATTRS: &[&str] = &[
    "AXPreventKeyboardDOMEventDispatch",
    "AXCaretBrowsingEnabled",
    "AXLayoutCount",
    "AXPerformsOwnTextStitching",
    "AXPostsOwnLiveRegionAnnouncements",
    "AXChildrenInNavigationOrder",
    "AXLinkUIElements",
];
const WEBKIT_ELEMENT_ATTRS: &[&str] = &[
    "AXPerformsOwnTextStitching",
    "AXPostsOwnLiveRegionAnnouncements",
    "AXChildrenInNavigationOrder",
    "AXTextInputMarkedTextMarkerRange",
];
const WEB_DOM_COMMON_ATTRS: &[&str] = &["AXDOMIdentifier", "AXDOMClassList"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WebAreaEngine {
    /// Native AppKit / SwiftUI / Qt control outside any `AXWebArea`.
    NotWebArea,
    /// Chromium / Blink / Electron / CEF web area (`ChromeAXNodeId` or known Chromium host).
    ChromiumBlink,
    /// Other verified non-WebKit web engine (e.g., Firefox / Gecko).
    NonWebKitWebArea,
    /// Safari / `WKWebView` / WebKit (or unclassified `AXWebArea` failing closed).
    WebKit(&'static str),
}

impl WebAreaEngine {
    pub(super) fn webkit_reason(self) -> Option<&'static str> {
        match self {
            Self::WebKit(reason) => Some(reason),
            _ => None,
        }
    }
}

fn has_attr(attrs: Option<&[String]>, expected: &str) -> bool {
    attrs.is_some_and(|list| list.iter().any(|name| name == expected))
}

fn has_any_attr(attrs: Option<&[String]>, candidates: &[&str]) -> bool {
    attrs.is_some_and(|list| list.iter().any(|name| candidates.contains(&name.as_str())))
}

pub(super) fn is_safari_or_webkit_executable(exec_path: &str) -> bool {
    let lower = exec_path.to_ascii_lowercase();
    lower.contains("/safari.app/")
        || lower.contains("/safari technology preview.app/")
        || lower.contains("/webkit.framework/")
        || lower.contains("/com.apple.webkit.")
        || lower.ends_with("/safari")
}

pub(super) fn is_known_non_webkit_browser_executable(exec_path: &str) -> bool {
    let lower = exec_path.to_ascii_lowercase();
    if [
        "/google chrome.app/",
        "/google chrome canary.app/",
        "/google chrome beta.app/",
        "/chromium.app/",
        "/microsoft edge.app/",
        "/brave browser.app/",
        "/arc.app/",
        "/vivaldi.app/",
        "/opera.app/",
        "/firefox.app/",
        "/firefox nightly.app/",
        "/firefox developer edition.app/",
        "/librewolf.app/",
        "/waterfox.app/",
        "/zen.app/",
        "/zen browser.app/",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return true;
    }
    let path = Path::new(exec_path);
    path.ancestors()
        .filter(|p| p.file_name().is_some_and(|n| n == "Contents"))
        .any(|contents| {
            let frameworks = contents.join("Frameworks");
            frameworks.join("Electron Framework.framework").exists()
                || frameworks
                    .join("Chromium Embedded Framework.framework")
                    .exists()
        })
}

/// Classify a confirmed `AXWebArea` ancestor into WebKit vs Chromium/non-WebKit.
pub(super) fn classify_web_area_engine(
    web_area_attrs: Option<&[String]>,
    element_attrs: Option<&[String]>,
    exec_path: Option<&str>,
) -> WebAreaEngine {
    if has_attr(web_area_attrs, CHROMIUM_MARKER_ATTR)
        || has_attr(element_attrs, CHROMIUM_MARKER_ATTR)
    {
        return WebAreaEngine::ChromiumBlink;
    }
    if has_any_attr(web_area_attrs, WEBKIT_WEB_AREA_ATTRS) {
        return WebAreaEngine::WebKit("webkit_web_area_attributes");
    }
    if has_any_attr(element_attrs, WEBKIT_ELEMENT_ATTRS) {
        return WebAreaEngine::WebKit("webkit_element_attributes");
    }
    if exec_path.is_some_and(is_safari_or_webkit_executable) {
        return WebAreaEngine::WebKit("safari_or_webkit_executable");
    }
    if exec_path.is_some_and(is_known_non_webkit_browser_executable) {
        return WebAreaEngine::NonWebKitWebArea;
    }
    // Fail closed when an `AXWebArea` ancestor is confirmed but neither Chromium nor
    // Firefox/Gecko can be attested (covers future WebKit builds and custom WKWebView hosts).
    WebAreaEngine::WebKit("unclassified_ax_web_area_fail_closed")
}

/// Classify a target when the bounded `AXParent` walk stopped before reaching the
/// pinned window or an `AXWindow`/`AXApplication` boundary (`AXParent` absent,
/// deep DOM > 64 hops, walk timeout, cross-PID hop, or transient IPC error).
pub(super) fn classify_incomplete_parent_walk(
    element_attrs: Option<&[String]>,
    exec_path: Option<&str>,
) -> WebAreaEngine {
    if has_attr(element_attrs, CHROMIUM_MARKER_ATTR) {
        return WebAreaEngine::ChromiumBlink;
    }
    if has_any_attr(element_attrs, WEBKIT_ELEMENT_ATTRS) {
        return WebAreaEngine::WebKit("incomplete_walk_webkit_element_attributes");
    }
    if exec_path.is_some_and(is_safari_or_webkit_executable) {
        return WebAreaEngine::WebKit("incomplete_walk_safari_executable");
    }
    let known_non_webkit = exec_path.is_some_and(is_known_non_webkit_browser_executable);
    if element_attrs.is_none() {
        return if known_non_webkit {
            WebAreaEngine::NonWebKitWebArea
        } else {
            WebAreaEngine::WebKit("incomplete_walk_unclassified_fail_closed")
        };
    }
    if has_any_attr(element_attrs, WEB_DOM_COMMON_ATTRS) {
        return if known_non_webkit {
            WebAreaEngine::NonWebKitWebArea
        } else {
            WebAreaEngine::WebKit("incomplete_walk_web_dom_fail_closed")
        };
    }
    WebAreaEngine::NotWebArea
}

/// Pure policy decision combining `AXFocused` readback with the detected web engine.
/// Never writes `AXFocused` or suggests replay.
pub(super) fn check_unfocused_webkit_policy(
    focused: FocusBooleanRead,
    detect_engine: impl FnOnce() -> WebAreaEngine,
) -> Result<()> {
    if focused.native_status == 0 && focused.value == Some(true) {
        return Ok(());
    }
    let engine = detect_engine();
    if let Some(reason) = engine.webkit_reason() {
        let mut error = fault(
            "webkit_set_text_requires_focus",
            "Target is an unfocused text control inside a WebKit/Safari AXWebArea; calling AXValue directly can misroute into another focused sibling field. Call computer.focus_element on this element first, then retry computer.set_text with a new request_id. No native setter attempted.",
        );
        error.diagnostic = Some(Box::new(serde_json::json!({
            "version": 1,
            "api": "AXUIElementSetAttributeValue",
            "attribute": "AXValue",
            "operation_kind": "set_text",
            "guard": "webkit_unfocused_set_text_guard",
            "native_setter_attempted": false,
            "native_setter_attempts": 0,
            "replay_allowed": false,
            "ax_focused_status": focused.native_status,
            "ax_focused_value": focused.value,
            "webkit_evidence": reason,
            "recommended_action": "call computer.focus_element on this element first, then retry computer.set_text with a new request_id",
        })));
        return Err(error);
    }
    Ok(())
}

fn remaining_walk_timeout(now: Instant, deadline: Instant) -> Option<f32> {
    let remaining = deadline.checked_duration_since(now)?;
    if remaining.is_zero() {
        return None;
    }
    Some(
        remaining
            .as_secs_f32()
            .clamp(0.001, WEB_AREA_NODE_TIMEOUT_CAP_SECS),
    )
}

fn copy_attribute_names_strict(element: &Cf) -> Option<Vec<String>> {
    let mut raw = std::ptr::null();
    let status = unsafe { ffi::AXUIElementCopyAttributeNames(element.0, &mut raw) };
    if status != 0 {
        if !raw.is_null() {
            let _ = unsafe { Cf::owned(raw) };
        }
        return None;
    }
    let array = unsafe { Cf::owned(raw).ok()? };
    let items = unsafe { ffi::array(array.0, MAX_AX_ATTRIBUTE_NAMES).ok()? };
    items.into_iter().map(|item| item.string().ok()).collect()
}

fn process_executable_path(pid: u32) -> Option<String> {
    if pid == 0 || pid > i32::MAX as u32 {
        return None;
    }
    let mut buf = vec![0u8; 4096];
    let len = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if len <= 0 || (len as usize) >= buf.len() {
        return None;
    }
    buf.truncate(len as usize);
    String::from_utf8(buf).ok()
}

/// RAII guard restoring the shared target `AXUIElement`'s messaging timeout on every
/// exit path (normal return, early return, timeout, or error) so subsequent setters
/// never inherit a shrunk per-hop timeout (`RWI-TICKET-20261209-013`).
pub(super) struct RestoreElementTimeout<F: FnMut(f32)> {
    restore: F,
    restore_secs: f32,
}

impl<F: FnMut(f32)> RestoreElementTimeout<F> {
    pub(super) fn new(restore_secs: f32, restore: F) -> Self {
        Self {
            restore,
            restore_secs,
        }
    }
}

impl<F: FnMut(f32)> Drop for RestoreElementTimeout<F> {
    fn drop(&mut self) {
        (self.restore)(self.restore_secs);
    }
}

fn is_window_or_app_boundary_role(role: Option<&str>) -> bool {
    matches!(role, Some("AXWindow" | "AXApplication"))
}

pub(super) trait ParentWalkOps<N> {
    fn now(&mut self) -> Instant;
    fn set_node_timeout(&mut self, node: &N, secs: f32);
    fn set_element_timeout(&mut self, secs: f32);
    fn next_same_pid_parent(&mut self, node: &N) -> Option<N>;
    fn is_pinned_window(&self, node: &N) -> bool;
    fn read_role(&mut self, node: &N) -> Option<String>;
    fn read_attr_names(&mut self, node: &N) -> Option<Vec<String>>;
    fn read_element_attr_names(&mut self) -> Option<Vec<String>>;
    fn exec_path(&mut self) -> Option<String>;
}

pub(super) fn detect_webkit_web_area_with_ops<N, O: ParentWalkOps<N>>(
    start: N,
    ops: &mut O,
) -> WebAreaEngine {
    // Capture a raw-free RAII guard that runs on every return path after `ops` is done.
    let result = detect_webkit_web_area_walk(start, ops);
    ops.set_element_timeout(WEB_AREA_NODE_TIMEOUT_CAP_SECS);
    result
}

fn detect_webkit_web_area_walk<N, O: ParentWalkOps<N>>(
    mut current: N,
    ops: &mut O,
) -> WebAreaEngine {
    let deadline = ops.now() + Duration::from_millis(WEB_AREA_WALK_BUDGET_MS);
    for _ in 0..MAX_WEB_AREA_PARENT_HOPS {
        let Some(node_timeout) = remaining_walk_timeout(ops.now(), deadline) else {
            break;
        };
        ops.set_node_timeout(&current, node_timeout);
        // Missing `AXParent` (-25205/-25212), cross-PID hop, non-AX type, or IPC error
        // all break into the incomplete-walk fallback; never short-circuit to NotWebArea.
        let Some(parent) = ops.next_same_pid_parent(&current) else {
            break;
        };
        if ops.is_pinned_window(&parent) {
            return WebAreaEngine::NotWebArea;
        }
        let Some(parent_timeout) = remaining_walk_timeout(ops.now(), deadline) else {
            break;
        };
        ops.set_node_timeout(&parent, parent_timeout);
        let role = ops.read_role(&parent);
        if role.as_deref() == Some("AXWebArea") {
            let web_area_attrs = ops.read_attr_names(&parent);
            let element_attrs = if web_area_attrs.is_none() {
                // Independent short timeout so an exhausted walk budget never forces
                // `element_attrs` to `None` before classification.
                ops.set_element_timeout(WEB_AREA_NODE_TIMEOUT_CAP_SECS);
                ops.read_element_attr_names()
            } else {
                None
            };
            let exec_path = ops.exec_path();
            return classify_web_area_engine(
                web_area_attrs.as_deref(),
                element_attrs.as_deref(),
                exec_path.as_deref(),
            );
        }
        if is_window_or_app_boundary_role(role.as_deref()) {
            return WebAreaEngine::NotWebArea;
        }
        current = parent;
    }
    // Independent short timeout for fallback classification even when the parent walk
    // timed out or truncated; caller's RAII guard always restores 0.05s on exit.
    ops.set_element_timeout(WEB_AREA_NODE_TIMEOUT_CAP_SECS);
    let element_attrs = ops.read_element_attr_names();
    let exec_path = ops.exec_path();
    classify_incomplete_parent_walk(element_attrs.as_deref(), exec_path.as_deref())
}

struct NativeParentWalkOps<'a> {
    element: &'a Cf,
    window: &'a Cf,
    owner_pid: u32,
}

impl ParentWalkOps<Cf> for NativeParentWalkOps<'_> {
    fn now(&mut self) -> Instant {
        Instant::now()
    }
    fn set_node_timeout(&mut self, node: &Cf, secs: f32) {
        unsafe { ffi::AXUIElementSetMessagingTimeout(node.0, secs) };
    }
    fn set_element_timeout(&mut self, secs: f32) {
        unsafe { ffi::AXUIElementSetMessagingTimeout(self.element.0, secs) };
    }
    fn next_same_pid_parent(&mut self, node: &Cf) -> Option<Cf> {
        let parent = node.attr("AXParent").ok()?;
        if unsafe { ffi::CFGetTypeID(parent.0) != ffi::AXUIElementGetTypeID() }
            || parent.pid().ok() != Some(self.owner_pid)
        {
            return None;
        }
        Some(parent)
    }
    fn is_pinned_window(&self, node: &Cf) -> bool {
        unsafe { ffi::CFEqual(node.0, self.window.0) != 0 }
    }
    fn read_role(&mut self, node: &Cf) -> Option<String> {
        node.attr("AXRole").ok()?.string().ok()
    }
    fn read_attr_names(&mut self, node: &Cf) -> Option<Vec<String>> {
        copy_attribute_names_strict(node)
    }
    fn read_element_attr_names(&mut self) -> Option<Vec<String>> {
        copy_attribute_names_strict(self.element)
    }
    fn exec_path(&mut self) -> Option<String> {
        process_executable_path(self.owner_pid)
    }
}

fn detect_webkit_web_area_native(element: &Cf, window: &Cf, owner_pid: u32) -> WebAreaEngine {
    let _restore = RestoreElementTimeout::new(WEB_AREA_NODE_TIMEOUT_CAP_SECS, |secs| {
        unsafe { ffi::AXUIElementSetMessagingTimeout(element.0, secs) };
    });
    let mut ops = NativeParentWalkOps {
        element,
        window,
        owner_pid,
    };
    detect_webkit_web_area_with_ops(element.retained(), &mut ops)
}

pub(super) fn require_webkit_focus_guard(
    element: &Cf,
    window: &Cf,
    owner_pid: u32,
    focused: FocusBooleanRead,
) -> Result<()> {
    check_unfocused_webkit_policy(focused, || {
        detect_webkit_web_area_native(element, window, owner_pid)
    })
}

#[cfg(test)]
#[path = "webkit_guard_comprehensive_tests.rs"]
mod webkit_guard_comprehensive_tests;
