//! Verified macOS system chrome filtering, active-display full-screen geometry guards,
//! and bounded read-only AX visible-subregion clipping for `NotificationCenter`
//! (`RWI-TICKET-20261209-009`, `RWI-TICKET-20261209-010`, `RWI-TICKET-20261209-011`).
//!
//! Never trusts spoofable `owner_name` alone and never uses `kCGWindowMemoryUsage`
//! (which reports a constant `2448 B` for IOSurface/Metal windows on macOS 27.3).
use super::*;
use std::collections::{HashMap, VecDeque};

pub(super) const MACOS_MENUBAR_AGENT_PATH: &str =
    "/System/Library/CoreServices/MenuBarAgent.app/Contents/MacOS/MenuBarAgent";
pub(super) const MACOS_DOCK_PATH: &str =
    "/System/Library/CoreServices/Dock.app/Contents/MacOS/Dock";
pub(super) const MACOS_NOTIFICATION_CENTER_PATH: &str =
    "/System/Library/CoreServices/NotificationCenter.app/Contents/MacOS/NotificationCenter";

const NC_AX_BUDGET_MS: u64 = 250;
const NC_AX_MAX_DEPTH: usize = 8;
const NC_AX_MAX_NODES: usize = 128;
const NC_AX_MAX_WINDOWS: usize = 16;
const NC_AX_MAX_CHILDREN: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ChromeResolution {
    /// Verified transparent click-through chrome shell with zero visible occluding regions.
    Ignore,
    /// Ordinary window or fail-closed probe: retain the full `OnScreenWindow.rect`.
    KeepOriginal,
    /// Verified `NotificationCenter` full-screen host shell carrying concrete visible
    /// AX alert/banner/drawer rectangles; only these regions participate in occlusion.
    SubRegions(Vec<Rect>),
}

pub(crate) trait ChromeEnv {
    fn executable_path(&mut self, pid: u32) -> Option<String>;
    fn active_displays(&self) -> &[Rect];
    fn notification_center_regions(
        &mut self,
        pid: u32,
        window_id: u32,
        window_rect: Rect,
    ) -> Option<Vec<Rect>>;
    fn is_same_uid(&mut self, _pid: u32) -> bool {
        false
    }
    fn app_identity(&mut self, _pid: u32) -> (Option<String>, Option<String>) {
        (None, None)
    }
}

pub(crate) struct LiveChromeEnv {
    pid_paths: HashMap<u32, Option<String>>,
    displays: Vec<Rect>,
    nc_regions: HashMap<(u32, u32), Option<Vec<Rect>>>,
    same_uid_cache: HashMap<u32, bool>,
    app_id_cache: HashMap<u32, (Option<String>, Option<String>)>,
}

impl LiveChromeEnv {
    pub(crate) fn new() -> Self {
        Self::with_displays(None)
    }
    pub(crate) fn with_displays(displays: Option<&[crate::native::Display]>) -> Self {
        let rects = match displays {
            Some(list) => list.iter().map(|d| d.rect).collect(),
            None => active_display_rects(),
        };
        Self {
            pid_paths: HashMap::new(),
            displays: rects,
            nc_regions: HashMap::new(),
            same_uid_cache: HashMap::new(),
            app_id_cache: HashMap::new(),
        }
    }
}

impl ChromeEnv for LiveChromeEnv {
    fn executable_path(&mut self, pid: u32) -> Option<String> {
        self.pid_paths
            .entry(pid)
            .or_insert_with(|| process_executable_path(pid))
            .clone()
    }

    fn active_displays(&self) -> &[Rect] {
        &self.displays
    }

    fn notification_center_regions(
        &mut self,
        pid: u32,
        window_id: u32,
        window_rect: Rect,
    ) -> Option<Vec<Rect>> {
        self.nc_regions
            .entry((pid, window_id))
            .or_insert_with(|| probe_notification_center_regions(pid, window_id, window_rect))
            .clone()
    }

    fn is_same_uid(&mut self, pid: u32) -> bool {
        *self
            .same_uid_cache
            .entry(pid)
            .or_insert_with(|| crate::native::process_epoch(pid).is_ok())
    }

    fn app_identity(&mut self, pid: u32) -> (Option<String>, Option<String>) {
        self.app_id_cache
            .entry(pid)
            .or_insert_with(|| crate::native::app_icon::process_identity_for_pid(pid))
            .clone()
    }
}

#[cfg(test)]
pub(super) struct FailClosedTestEnv;

#[cfg(test)]
impl ChromeEnv for FailClosedTestEnv {
    fn executable_path(&mut self, _pid: u32) -> Option<String> {
        None
    }
    fn active_displays(&self) -> &[Rect] {
        &[]
    }
    fn notification_center_regions(
        &mut self,
        _pid: u32,
        _window_id: u32,
        _window_rect: Rect,
    ) -> Option<Vec<Rect>> {
        None
    }
}

pub(super) fn process_executable_path(pid: u32) -> Option<String> {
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

fn active_display_rects() -> Vec<Rect> {
    CGDisplay::active_displays()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| {
            let b = CGDisplay::new(id).bounds();
            let rect = Rect {
                x: b.origin.x,
                y: b.origin.y,
                w: b.size.width,
                h: b.size.height,
            };
            rect.valid().then_some(rect)
        })
        .collect()
}

/// True only when `rect` matches the full-screen bounds of an active display
/// (small tolerance for notched menu-bar height variance, rejecting Dock bars
/// and localized menus/popups). Fails closed when `displays` is empty.
pub(super) fn matches_active_display_fullscreen(rect: Rect, displays: &[Rect]) -> bool {
    if !rect.valid() || displays.is_empty() {
        return false;
    }
    displays.iter().any(|d| {
        d.valid()
            && (rect.x - d.x).abs() <= 2.0
            && (rect.y - d.y).abs() <= 2.0
            && (rect.w - d.w).abs() <= 4.0
            && (rect.h - d.h).abs() <= 44.0
            && rect.h >= d.h * 0.90
    })
}

pub(super) fn resolve_chrome(
    row: &OnScreenWindow,
    self_pid: u32,
    env: &mut impl ChromeEnv,
) -> ChromeResolution {
    if !row.rect.valid() || row.alpha <= 0.01 || row.layer < 0 {
        return ChromeResolution::Ignore;
    }
    if row.owner_name.as_deref() == Some("Window Server") {
        return ChromeResolution::Ignore;
    }
    // Thin top-of-screen macOS menu bar & status items sit at layer 25.
    if row.layer == 25 && row.rect.h <= 44.0 && row.rect.y <= 2.0 {
        return ChromeResolution::Ignore;
    }
    // Exclude this agent's own floating visual-feedback/live overlay panels.
    if row.pid == self_pid && row.layer > 0 {
        return ChromeResolution::Ignore;
    }
    let blank_title = row.title.as_deref().is_none_or(|t| t.trim().is_empty());
    let owner = row.owner_name.as_deref();
    if row.layer == 26
        && blank_title
        && owner == Some("MenuBarAgent")
        && matches_active_display_fullscreen(row.rect, env.active_displays())
        && env.executable_path(row.pid).as_deref() == Some(MACOS_MENUBAR_AGENT_PATH)
    {
        return ChromeResolution::Ignore;
    }
    if row.layer == 20
        && blank_title
        && owner == Some("Dock")
        && matches_active_display_fullscreen(row.rect, env.active_displays())
        && env.executable_path(row.pid).as_deref() == Some(MACOS_DOCK_PATH)
    {
        return ChromeResolution::Ignore;
    }
    let nc_host_title = blank_title
        || matches!(
            row.title.as_deref().map(str::trim),
            Some("Notification Center" | "Notification Centre")
        );
    if row.layer == 23
        && nc_host_title
        && matches!(owner, Some("NotificationCenter" | "Notification Centre"))
        && matches_active_display_fullscreen(row.rect, env.active_displays())
        && env.executable_path(row.pid).as_deref() == Some(MACOS_NOTIFICATION_CENTER_PATH)
    {
        return match env.notification_center_regions(row.pid, row.id, row.rect) {
            Some(rects) if rects.is_empty() => ChromeResolution::Ignore,
            Some(rects) => ChromeResolution::SubRegions(rects),
            // Any AX error, timeout, missing trust, or unreadable structure fails closed.
            None => ChromeResolution::KeepOriginal,
        };
    }
    ChromeResolution::KeepOriginal
}

/// Classify a single AX node inside `NotificationCenter`'s full-screen `AXWindow`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NcNodeDecision {
    /// Visible alert/banner/card or interactive/leaf region: emit rect and do not descend.
    EmitRegion,
    /// Transparent wrapper (`AXHostingView`, `AXScrollArea`, plain `AXGroup` container): descend.
    Descend,
    /// Zero-sized/invisible empty shell (e.g. collapsed `widgets-overlay-view`): skip.
    Skip,
    /// Explicit alert/dialog node with unreadable/absent geometry and no children: fail closed.
    FailClosed,
}

pub(super) fn classify_nc_ax_node(
    role: Option<&str>,
    subrole: Option<&str>,
    rect: Option<Rect>,
    has_children: bool,
) -> NcNodeDecision {
    let visible_rect = rect.is_some_and(|r| r.valid() && r.w >= 4.0 && r.h >= 4.0);
    if let Some(sr) = subrole
        && (sr.starts_with("AXNotificationCenter")
            || matches!(
                sr,
                "AXDialog" | "AXSheet" | "AXPopover" | "AXSystemFloatingWindow"
            ))
    {
        let finite_collapsed_shell = rect.is_some_and(|r| {
            r.x.is_finite()
                && r.y.is_finite()
                && r.w.is_finite()
                && r.h.is_finite()
                && r.w >= 0.0
                && r.h >= 0.0
        });
        return if visible_rect {
            NcNodeDecision::EmitRegion
        } else if has_children {
            NcNodeDecision::Descend
        } else if finite_collapsed_shell {
            NcNodeDecision::Skip
        } else {
            NcNodeDecision::FailClosed
        };
    }
    if subrole == Some("AXHostingView") || role == Some("AXScrollArea") {
        return if has_children {
            NcNodeDecision::Descend
        } else {
            NcNodeDecision::Skip
        };
    }
    if role == Some("AXGroup") && subrole.is_none() {
        return if has_children {
            NcNodeDecision::Descend
        } else {
            NcNodeDecision::Skip
        };
    }
    if visible_rect {
        NcNodeDecision::EmitRegion
    } else if has_children {
        NcNodeDecision::Descend
    } else {
        NcNodeDecision::Skip
    }
}

/// Clamp an AX per-node messaging timeout to the remaining probe budget (`>= 1ms`,
/// never `0.0` which macOS interprets as resetting to the 6s default).
pub(super) fn remaining_ax_timeout(now: Instant, deadline: Instant, cap_secs: f32) -> Option<f32> {
    let remaining = deadline.checked_duration_since(now)?;
    if remaining.is_zero() {
        return None;
    }
    Some(remaining.as_secs_f32().min(cap_secs).max(0.001))
}

/// Bounded read-only AX probe (`<= 250ms`) extracting visible notification/panel
/// rectangles from the exact `NotificationCenter` `CGWindowID`. Fails closed (`None`)
/// on missing AX trust, timeout, unmatched window ID, real AX IPC errors, or cap overflow.
fn probe_notification_center_regions(
    pid: u32,
    window_id: u32,
    window_rect: Rect,
) -> Option<Vec<Rect>> {
    if pid == 0 || pid > i32::MAX as u32 || unsafe { ffi::AXIsProcessTrusted() } == 0 {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(NC_AX_BUDGET_MS);
    let app = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(pid as i32)).ok()? };
    let app_timeout = remaining_ax_timeout(Instant::now(), deadline, 0.15)?;
    unsafe { ffi::AXUIElementSetMessagingTimeout(app.0, app_timeout) };
    let windows_val = app.attr("AXWindows").ok()?;
    let windows = unsafe { ffi::array(windows_val.0, NC_AX_MAX_WINDOWS).ok()? };
    let mut matched = None;
    for win in windows {
        let win_timeout = remaining_ax_timeout(Instant::now(), deadline, 0.10)?;
        unsafe { ffi::AXUIElementSetMessagingTimeout(win.0, win_timeout) };
        if ffi::window_number_for_ax_element(&win) == Some(window_id) {
            matched = Some(win);
            break;
        }
    }
    let ax_window = matched?;
    let root_timeout = remaining_ax_timeout(Instant::now(), deadline, 0.10)?;
    unsafe { ffi::AXUIElementSetMessagingTimeout(ax_window.0, root_timeout) };
    let root_children = read_ax_children_checked(&ax_window)?;
    let mut queue = VecDeque::new();
    for child in root_children {
        queue.push_back((child, 1usize));
    }
    let mut regions = Vec::new();
    let mut visited = 0usize;
    while let Some((node, depth)) = queue.pop_front() {
        if visited >= NC_AX_MAX_NODES || depth > NC_AX_MAX_DEPTH {
            return None;
        }
        let node_timeout = remaining_ax_timeout(Instant::now(), deadline, 0.10)?;
        visited += 1;
        unsafe { ffi::AXUIElementSetMessagingTimeout(node.0, node_timeout) };
        let role = read_optional_ax_string(&node, "AXRole")?;
        let subrole = read_optional_ax_string(&node, "AXSubrole")?;
        let rect = read_optional_ax_rect(&node)?;
        let children = read_ax_children_checked(&node)?;
        match classify_nc_ax_node(
            role.as_deref(),
            subrole.as_deref(),
            rect,
            !children.is_empty(),
        ) {
            NcNodeDecision::EmitRegion => {
                if let Some(r) = rect
                    && let Some(clipped) = r.intersect(window_rect)
                    && clipped.w >= 4.0
                    && clipped.h >= 4.0
                {
                    regions.push(clipped);
                }
            }
            NcNodeDecision::Descend => {
                for child in children {
                    queue.push_back((child, depth + 1));
                }
            }
            NcNodeDecision::Skip => {}
            NcNodeDecision::FailClosed => return None,
        }
    }
    if Instant::now() >= deadline {
        return None;
    }
    Some(regions)
}

fn read_optional_ax_string(node: &Cf, attr: &str) -> Option<Option<String>> {
    match node.attr(attr) {
        Ok(val) => val.string().ok().map(Some),
        Err(err) if ffi::attribute_is_absent(&err, attr) => Some(None),
        Err(_) => None,
    }
}

fn read_optional_ax_rect(node: &Cf) -> Option<Option<Rect>> {
    let pos = match node.attr("AXPosition") {
        Ok(val) => Some(val.point().ok()?),
        Err(err) if ffi::attribute_is_absent(&err, "AXPosition") => None,
        Err(_) => return None,
    };
    let size = match node.attr("AXSize") {
        Ok(val) => Some(val.size().ok()?),
        Err(err) if ffi::attribute_is_absent(&err, "AXSize") => None,
        Err(_) => return None,
    };
    Some(match (pos, size) {
        (Some(p), Some(s)) => Some(Rect {
            x: p.x,
            y: p.y,
            w: s.width,
            h: s.height,
        }),
        _ => None,
    })
}

fn read_ax_children_checked(node: &Cf) -> Option<Vec<Cf>> {
    match node.attr("AXChildren") {
        Ok(val) => {
            let children = unsafe { ffi::array(val.0, NC_AX_MAX_CHILDREN).ok()? };
            Some(children)
        }
        Err(err) if ffi::attribute_is_absent(&err, "AXChildren") => Some(Vec::new()),
        Err(_) => None,
    }
}
