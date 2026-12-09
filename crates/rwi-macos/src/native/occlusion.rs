//! Read-only CoreGraphics z-order occlusion and system-modal diagnostics.
//! Never captures foreign pixels, activates windows, or creates input authority.
use super::*;
use serde::Serialize;
use serde_json::{Value, json};

const MAX_OCCLUDING_WINDOWS: usize = 5;
const MAX_TOP_WINDOWS: usize = 5;
const MACOS_MENUBAR_AGENT_PATH: &str =
    "/System/Library/CoreServices/MenuBarAgent.app/Contents/MacOS/MenuBarAgent";
const MACOS_DOCK_PATH: &str = "/System/Library/CoreServices/Dock.app/Contents/MacOS/Dock";
const MACOS_NOTIFICATION_CENTER_PATH: &str =
    "/System/Library/CoreServices/NotificationCenter.app/Contents/MacOS/NotificationCenter";
const MAX_UNBACKED_CHROME_MEMORY_BYTES: u64 = 8192;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OnScreenWindow {
    pub id: u32,
    pub pid: u32,
    pub owner_name: Option<String>,
    pub title: Option<String>,
    pub layer: i64,
    pub alpha: f64,
    pub memory_bytes: Option<u64>,
    pub rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InterruptionClass {
    OrdinaryAppInterruption,
    DismissibleOsDialog,
    ProtectedSecurityModal,
}

impl InterruptionClass {
    pub(crate) fn requires_human_action(self) -> bool {
        matches!(self, Self::ProtectedSecurityModal)
    }
    pub(crate) fn recommended_action(self) -> &'static str {
        match self {
            Self::ProtectedSecurityModal => "escalate_to_human_and_wait",
            Self::DismissibleOsDialog => "inspect_or_dismiss_dialog",
            Self::OrdinaryAppInterruption => "inspect_dismiss_or_reclaim_foreground",
        }
    }
    fn rank(self) -> u8 {
        match self {
            Self::OrdinaryAppInterruption => 1,
            Self::DismissibleOsDialog => 2,
            Self::ProtectedSecurityModal => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct OccludingWindow {
    pub window: String,
    pub pid: u32,
    pub owner_name: Option<String>,
    pub title: Option<String>,
    pub layer: i64,
    pub same_pid: bool,
    pub bounds: [f64; 4],
    pub overlap_bounds: [f64; 4],
    pub overlap_ratio: f64,
    pub system_modal_likely: bool,
    pub interruption_class: InterruptionClass,
    pub requires_human_action: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct OwnedPopup {
    pub window: String,
    pub pid: u32,
    pub owner_name: Option<String>,
    pub title: Option<String>,
    pub layer: i64,
    pub bounds: [f64; 4],
    pub overlaps_target: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OcclusionSummary {
    pub window_occluded: bool,
    pub occluding_windows: Vec<OccludingWindow>,
    pub total_occluding_windows: usize,
    pub system_modal_present: bool,
    pub primary_interruption: Option<InterruptionClass>,
    pub primary_interrupter: Option<OccludingWindow>,
    pub owned_popups: Vec<OwnedPopup>,
}

impl OcclusionSummary {
    pub(crate) fn apply_to(&self, target: &mut Value) {
        let Some(object) = target.as_object_mut() else {
            return;
        };
        object.insert("window_occluded".into(), json!(self.window_occluded));
        object.insert("occluding_windows".into(), json!(self.occluding_windows));
        if !self.owned_popups.is_empty() {
            object.insert("owned_popups".into(), json!(self.owned_popups));
        }
        if self.window_occluded {
            object.insert(
                "occluding_windows_total".into(),
                json!(self.total_occluding_windows),
            );
            object.insert(
                "system_modal_present".into(),
                json!(self.system_modal_present),
            );
            if let Some(primary) = self.primary_interruption {
                let top = self
                    .primary_interrupter
                    .as_ref()
                    .or_else(|| {
                        self.occluding_windows
                            .iter()
                            .find(|w| w.interruption_class == primary)
                    })
                    .or_else(|| self.occluding_windows.first());
                object.insert(
                    "interruption".into(),
                    json!({
                        "primary_class": primary,
                        "requires_human_action": primary.requires_human_action(),
                        "recommended_action": primary.recommended_action(),
                        "top_interrupter": top,
                    }),
                );
            }
        }
    }
}

pub(crate) fn on_screen_windows() -> Result<Vec<OnScreenWindow>> {
    let _call = operation::native_call("macos_window_z_order_inventory")?;
    unsafe {
        // kCGWindowListOptionOnScreenOnly (1) | kCGWindowListExcludeDesktopElements (16)
        // CoreGraphics returns windows in front-to-back compositor order.
        let array = Cf::owned(ffi::CGWindowListCopyWindowInfo(1 | 16, 0))?;
        let rows = ffi::array(array.0, 2048)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let number = ffi::number(ffi::field(row.0, "kCGWindowNumber"));
            let pid = ffi::number(ffi::field(row.0, "kCGWindowOwnerPID"));
            let mut rect = CGRect::new(
                &CGPoint::new(0.0, 0.0),
                &core_graphics::geometry::CGSize::new(0.0, 0.0),
            );
            let bounds = ffi::field(row.0, "kCGWindowBounds");
            if bounds.is_null()
                || ffi::CGRectMakeWithDictionaryRepresentation(bounds, &mut rect) == 0
            {
                continue;
            }
            if let (Some(id), Some(pid)) = (number, pid)
                && (1..=i64::from(u32::MAX)).contains(&id)
                && (1..=i64::from(i32::MAX)).contains(&pid)
            {
                out.push(OnScreenWindow {
                    id: id as u32,
                    pid: pid as u32,
                    owner_name: ffi::string(ffi::field(row.0, "kCGWindowOwnerName")).ok(),
                    title: ffi::string(ffi::field(row.0, "kCGWindowName")).ok(),
                    layer: ffi::number(ffi::field(row.0, "kCGWindowLayer")).unwrap_or(0),
                    alpha: ffi::real(ffi::field(row.0, "kCGWindowAlpha")).unwrap_or(1.0),
                    memory_bytes: ffi::number(ffi::field(row.0, "kCGWindowMemoryUsage"))
                        .and_then(|n| u64::try_from(n).ok()),
                    rect: Rect {
                        x: rect.origin.x,
                        y: rect.origin.y,
                        w: rect.size.width,
                        h: rect.size.height,
                    },
                });
            }
        }
        Ok(out)
    }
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

fn is_ignored_chrome(
    row: &OnScreenWindow,
    self_pid: u32,
    resolve_path: &impl Fn(u32) -> Option<String>,
) -> bool {
    if !row.rect.valid() || row.alpha <= 0.01 || row.layer < 0 {
        return true;
    }
    if row.owner_name.as_deref() == Some("Window Server") {
        return true;
    }
    // Thin top-of-screen macOS menu bar & status items sit at layer 25.
    if row.layer == 25 && row.rect.h <= 44.0 && row.rect.y <= 2.0 {
        return true;
    }
    // Exclude this agent's own floating visual-feedback/live overlay panels.
    if row.pid == self_pid && row.layer > 0 {
        return true;
    }
    // macOS 27.2.1+ notched/built-in displays expose transparent click-through chrome shells:
    // untitled `MenuBarAgent` (layer 26), untitled `Dock` (layer 20), and unbacked (`<= 8 KiB`)
    // `NotificationCenter` host canvas (layer 23). Always verify kernel `proc_pidpath` (never
    // spoofable `owner_name`) and fail closed on unreadable paths, real rendered surfaces, or
    // unexpected titles/layers (`RWI-TICKET-20261209-009`).
    let blank_title = row.title.as_deref().is_none_or(|t| t.trim().is_empty());
    let nc_host_title = blank_title
        || matches!(
            row.title.as_deref().map(str::trim),
            Some("Notification Center" | "Notification Centre")
        );
    let chrome_candidate = (matches!(row.layer, 20 | 26) && blank_title)
        || (row.layer == 23
            && nc_host_title
            && row
                .memory_bytes
                .is_some_and(|b| b <= MAX_UNBACKED_CHROME_MEMORY_BYTES));
    if chrome_candidate
        && let Some(path) = resolve_path(row.pid)
        && ((row.layer == 26 && path == MACOS_MENUBAR_AGENT_PATH)
            || (row.layer == 20 && path == MACOS_DOCK_PATH)
            || (row.layer == 23 && path == MACOS_NOTIFICATION_CENTER_PATH))
    {
        return true;
    }
    false
}

fn title_indicates_security_auth(title: Option<&str>) -> bool {
    let Some(raw) = title else {
        return false;
    };
    let lower = raw.to_ascii_lowercase();
    [
        "apple id",
        "apple account",
        "icloud",
        "sign in",
        "two-factor",
        "verification code",
        "keychain",
        "password",
        "authenticate",
        "permission",
        "privacy",
        "accessibility",
        "screen recording",
        "touch id",
        "passkey",
        "钥匙串",
        "双重认证",
        "验证码",
        "登录",
        "权限",
        "授权",
        "密码",
        "辅助功能",
        "录屏",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn title_indicates_dismissible_sheet(title: Option<&str>) -> bool {
    let Some(raw) = title else {
        return false;
    };
    let trimmed = raw.trim().to_ascii_lowercase();
    if matches!(
        trimmed.as_str(),
        "save"
            | "save as"
            | "open"
            | "export"
            | "print"
            | "page setup"
            | "png image"
            | "jpeg image"
            | "tiff image"
            | "warning"
            | "alert"
            | "confirm"
            | "replace"
            | "overwrite"
            | "存储"
            | "保存"
            | "打开"
            | "导出"
            | "打印"
            | "替换"
            | "警告"
            | "确认"
    ) {
        return true;
    }
    [
        "save changes",
        "do you want to save",
        "already exists",
        "unsaved changes",
        "replace existing",
        "是否保存",
        "是否要存储",
        "已存在",
        "替换现有",
        "未保存",
    ]
    .iter()
    .any(|kw| trimmed.contains(kw))
}

fn owner_indicates_dismissible_os_dialog(owner: Option<&str>) -> bool {
    let Some(raw) = owner else {
        return false;
    };
    if matches!(
        raw,
        "CoreServicesUIAgent"
            | "NotificationCenter"
            | "Notification Centre"
            | "FollowUpUI"
            | "Problem Reporter"
            | "Open and Save Panel Service"
            | "SystemUIServer"
            | "osascript"
    ) {
        return true;
    }
    let lower = raw.to_ascii_lowercase();
    lower.contains("open and save panel") || lower.contains("openandsavepanel")
}

pub(crate) fn classify_interruption(
    row: &OnScreenWindow,
    target_pid: Option<u32>,
    overlap_size: Option<[f64; 2]>,
) -> InterruptionClass {
    if matches!(
        row.owner_name.as_deref(),
        Some(
            "SecurityAgent"
                | "universalAccessAuthWarn"
                | "AuthorizationHost"
                | "TCC"
                | "CoreAuthUI"
                | "Keychain Circle Notification"
                | "UserNotificationCenter"
                | "AKAppSSOExtension"
                | "AuthKit"
                | "AppleIDAuthAgent"
                | "AccountProfileRemoteViewService"
                | "PasswordReset"
                | "LocalAuthenticationRemoteUI"
        )
    ) {
        return InterruptionClass::ProtectedSecurityModal;
    }
    if owner_indicates_dismissible_os_dialog(row.owner_name.as_deref()) {
        if title_indicates_security_auth(row.title.as_deref()) {
            return InterruptionClass::ProtectedSecurityModal;
        }
        return InterruptionClass::DismissibleOsDialog;
    }
    let same_pid = target_pid.is_some_and(|pid| row.pid == pid);
    if same_pid {
        if title_indicates_security_auth(row.title.as_deref()) {
            return InterruptionClass::ProtectedSecurityModal;
        }
        if title_indicates_dismissible_sheet(row.title.as_deref()) {
            return InterruptionClass::DismissibleOsDialog;
        }
    }
    let foreign = target_pid.is_none_or(|pid| row.pid != pid);
    let [w, h] = overlap_size.unwrap_or([row.rect.w, row.rect.h]);
    if foreign && row.layer >= 8 && w >= 120.0 && h >= 60.0 {
        if title_indicates_security_auth(row.title.as_deref()) {
            return InterruptionClass::ProtectedSecurityModal;
        }
        return InterruptionClass::DismissibleOsDialog;
    }
    InterruptionClass::OrdinaryAppInterruption
}

#[cfg(test)]
pub(crate) fn analyze_occlusion(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
    rows: &[OnScreenWindow],
    self_pid: u32,
) -> Option<OcclusionSummary> {
    analyze_occlusion_with_resolver(target_id, target_pid, target_rect, rows, self_pid, &|_| {
        None
    })
}

pub(crate) fn analyze_occlusion_with_resolver(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
    rows: &[OnScreenWindow],
    self_pid: u32,
    resolve_path: &impl Fn(u32) -> Option<String>,
) -> Option<OcclusionSummary> {
    if !target_rect.valid() {
        return None;
    }
    let target_index = rows
        .iter()
        .position(|row| row.id == target_id && row.pid == target_pid)?;
    let target_area = target_rect.w * target_rect.h;
    if !target_area.is_finite() || target_area <= 0.0 {
        return None;
    }
    let mut occluding_windows = Vec::new();
    let mut owned_popups = Vec::new();
    let mut total_occluding_windows = 0usize;
    let mut system_modal_present = false;
    let mut primary_interruption: Option<InterruptionClass> = None;
    let mut primary_interrupter: Option<OccludingWindow> = None;
    for row in &rows[..target_index] {
        if is_ignored_chrome(row, self_pid, resolve_path) {
            continue;
        }
        let overlap = target_rect
            .intersect(row.rect)
            .filter(|o| o.w >= 1.0 && o.h >= 1.0);
        if row.pid == target_pid
            && row.id != target_id
            && row.rect.w >= 80.0
            && row.rect.h >= 40.0
            && owned_popups.len() < MAX_OCCLUDING_WINDOWS
        {
            owned_popups.push(OwnedPopup {
                window: format!("cgwindow:{}", row.id),
                pid: row.pid,
                owner_name: row.owner_name.clone(),
                title: row.title.clone(),
                layer: row.layer,
                bounds: [row.rect.x, row.rect.y, row.rect.w, row.rect.h],
                overlaps_target: overlap.is_some(),
            });
        }
        let Some(overlap) = overlap else {
            continue;
        };
        let ratio = ((overlap.w * overlap.h) / target_area).clamp(0.0, 1.0);
        let interruption_class =
            classify_interruption(row, Some(target_pid), Some([overlap.w, overlap.h]));
        // Ignore negligible (<2% area) corner floating widgets classified as ordinary app
        // windows (e.g. tray/proxy mini-pills) so they do not spam occlusion alerts; security
        // and OS/app dialogs remain reported at any size.
        if matches!(
            interruption_class,
            InterruptionClass::OrdinaryAppInterruption
        ) && ratio < 0.02
        {
            continue;
        }
        total_occluding_windows += 1;
        let system_modal_likely = !matches!(
            interruption_class,
            InterruptionClass::OrdinaryAppInterruption
        );
        system_modal_present |= system_modal_likely;
        let overlap_ratio = (ratio * 10_000.0).round() / 10_000.0;
        let occluding = OccludingWindow {
            window: format!("cgwindow:{}", row.id),
            pid: row.pid,
            owner_name: row.owner_name.clone(),
            title: row.title.clone(),
            layer: row.layer,
            same_pid: row.pid == target_pid,
            bounds: [row.rect.x, row.rect.y, row.rect.w, row.rect.h],
            overlap_bounds: [overlap.x, overlap.y, overlap.w, overlap.h],
            overlap_ratio,
            system_modal_likely,
            interruption_class,
            requires_human_action: interruption_class.requires_human_action(),
        };
        if primary_interruption.is_none_or(|cur| interruption_class.rank() > cur.rank()) {
            primary_interruption = Some(interruption_class);
            primary_interrupter = Some(occluding.clone());
        }
        if occluding_windows.len() < MAX_OCCLUDING_WINDOWS {
            occluding_windows.push(occluding);
        } else if let Some((min_idx, min_entry)) = occluding_windows
            .iter()
            .enumerate()
            .min_by_key(|(_, w)| w.interruption_class.rank())
            && occluding.interruption_class.rank() > min_entry.interruption_class.rank()
        {
            occluding_windows[min_idx] = occluding;
        }
    }
    Some(OcclusionSummary {
        window_occluded: total_occluding_windows > 0,
        occluding_windows,
        total_occluding_windows,
        system_modal_present,
        primary_interruption,
        primary_interrupter,
        owned_popups,
    })
}

#[cfg(test)]
pub(crate) fn analyze_top_windows(rows: &[OnScreenWindow], self_pid: u32) -> Vec<Value> {
    analyze_top_windows_with_resolver(rows, self_pid, &|_| None)
}

pub(crate) fn analyze_top_windows_with_resolver(
    rows: &[OnScreenWindow],
    self_pid: u32,
    resolve_path: &impl Fn(u32) -> Option<String>,
) -> Vec<Value> {
    rows.iter()
        .filter(|row| {
            !is_ignored_chrome(row, self_pid, resolve_path)
                && row.rect.w >= 40.0
                && row.rect.h >= 24.0
        })
        .take(MAX_TOP_WINDOWS)
        .map(|row| {
            let class = classify_interruption(row, None, None);
            let modal = !matches!(class, InterruptionClass::OrdinaryAppInterruption);
            json!({
                "window": format!("cgwindow:{}", row.id),
                "pid": row.pid,
                "owner_name": row.owner_name,
                "title": row.title,
                "layer": row.layer,
                "bounds": [row.rect.x, row.rect.y, row.rect.w, row.rect.h],
                "system_modal_likely": modal,
                "interruption_class": class,
                "requires_human_action": class.requires_human_action(),
                "recommended_action": class.recommended_action(),
            })
        })
        .collect()
}

pub(crate) fn inspect_window(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
) -> Option<OcclusionSummary> {
    let rows = on_screen_windows().ok()?;
    analyze_occlusion_with_resolver(
        target_id,
        target_pid,
        target_rect,
        &rows,
        std::process::id(),
        &process_executable_path,
    )
}

pub(crate) fn foreground_failure_diagnostics(error: &Fault) -> Value {
    let top_windows = on_screen_windows()
        .map(|rows| {
            analyze_top_windows_with_resolver(&rows, std::process::id(), &process_executable_path)
        })
        .unwrap_or_default();
    let system_modal_present = top_windows
        .iter()
        .any(|row| row["system_modal_likely"] == true);
    json!({
        "error_code": error.code,
        "message": error.next_step,
        "system_modal_present": system_modal_present,
        "top_on_screen_windows": top_windows,
        "read_only": true,
        "input_authority_granted": false,
    })
}

#[cfg(test)]
mod tests;
