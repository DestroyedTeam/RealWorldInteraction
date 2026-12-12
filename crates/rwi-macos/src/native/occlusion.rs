//! Read-only CoreGraphics z-order occlusion and system-modal diagnostics.
//! Never captures foreign pixels, activates windows, or creates input authority.
use super::*;
use serde::Serialize;
use serde_json::{Value, json};

mod chrome;
pub(crate) use chrome::LiveChromeEnv;
use chrome::{ChromeEnv, ChromeResolution, resolve_chrome};

const MAX_OCCLUDING_WINDOWS: usize = 5;
const MAX_TOP_WINDOWS: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OnScreenWindow {
    pub id: u32,
    pub pid: u32,
    pub owner_name: Option<String>,
    pub title: Option<String>,
    pub layer: i64,
    pub alpha: f64,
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
    // High-level native chrome remains fail-closed when only a thin strip overlaps the target;
    // use the source window's size for Dock/menu-bar surfaces rather than misclassifying a
    // non-fullscreen system bar as an ordinary app window.
    let substantial_source = row.rect.w >= 120.0 && row.rect.h >= 60.0;
    if foreign
        && row.layer >= 8
        && (w >= 120.0 && h >= 60.0 || row.layer >= 20 && substantial_source)
    {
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
    let mut env = chrome::FailClosedTestEnv;
    analyze_occlusion_with_env(target_id, target_pid, target_rect, rows, self_pid, &mut env)
}

pub(crate) fn analyze_occlusion_with_env(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
    rows: &[OnScreenWindow],
    self_pid: u32,
    env: &mut impl ChromeEnv,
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
        let effective_rects: Vec<Rect> = match resolve_chrome(row, self_pid, env) {
            ChromeResolution::Ignore => continue,
            ChromeResolution::KeepOriginal => vec![row.rect],
            ChromeResolution::SubRegions(rects) => rects,
        };
        for effective_rect in effective_rects {
            let overlap = target_rect
                .intersect(effective_rect)
                .filter(|o| o.w >= 1.0 && o.h >= 1.0);
            if row.pid == target_pid
                && row.id != target_id
                && effective_rect.w >= 80.0
                && effective_rect.h >= 40.0
                && owned_popups.len() < MAX_OCCLUDING_WINDOWS
            {
                owned_popups.push(OwnedPopup {
                    window: format!("cgwindow:{}", row.id),
                    pid: row.pid,
                    owner_name: row.owner_name.clone(),
                    title: row.title.clone(),
                    layer: row.layer,
                    bounds: [
                        effective_rect.x,
                        effective_rect.y,
                        effective_rect.w,
                        effective_rect.h,
                    ],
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
                bounds: [
                    effective_rect.x,
                    effective_rect.y,
                    effective_rect.w,
                    effective_rect.h,
                ],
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
    let mut env = chrome::FailClosedTestEnv;
    analyze_top_windows_with_env(rows, self_pid, &mut env)
}

pub(crate) fn analyze_top_windows_with_env(
    rows: &[OnScreenWindow],
    self_pid: u32,
    env: &mut impl ChromeEnv,
) -> Vec<Value> {
    let mut out = Vec::new();
    for row in rows {
        if out.len() >= MAX_TOP_WINDOWS {
            break;
        }
        let rects = match resolve_chrome(row, self_pid, env) {
            ChromeResolution::Ignore => continue,
            ChromeResolution::KeepOriginal => vec![row.rect],
            ChromeResolution::SubRegions(rects) => rects,
        };
        for rect in rects {
            if out.len() >= MAX_TOP_WINDOWS {
                break;
            }
            if rect.w < 40.0 || rect.h < 24.0 {
                continue;
            }
            let class = classify_interruption(row, None, Some([rect.w, rect.h]));
            let modal = !matches!(class, InterruptionClass::OrdinaryAppInterruption);
            out.push(json!({
                "window": format!("cgwindow:{}", row.id),
                "pid": row.pid,
                "owner_name": row.owner_name,
                "title": row.title,
                "layer": row.layer,
                "bounds": [rect.x, rect.y, rect.w, rect.h],
                "system_modal_likely": modal,
                "interruption_class": class,
                "requires_human_action": class.requires_human_action(),
                "recommended_action": class.recommended_action(),
            }));
        }
    }
    out
}

pub(crate) fn inspect_window(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
) -> Option<OcclusionSummary> {
    let mut env = LiveChromeEnv::new();
    inspect_window_with_env(target_id, target_pid, target_rect, &mut env)
}

pub(crate) fn inspect_window_with_env(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
    env: &mut LiveChromeEnv,
) -> Option<OcclusionSummary> {
    let rows = on_screen_windows().ok()?;
    analyze_occlusion_with_env(
        target_id,
        target_pid,
        target_rect,
        &rows,
        std::process::id(),
        env,
    )
}

pub(crate) fn foreground_failure_diagnostics(error: &Fault) -> Value {
    let top_windows = on_screen_windows()
        .map(|rows| {
            let mut env = LiveChromeEnv::new();
            analyze_top_windows_with_env(&rows, std::process::id(), &mut env)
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

/// Attach read-only modal evidence when an on-screen OS/external modal explains
/// a foreground change, then classify the fault. No-op if no modal is present.
pub(crate) fn with_foreground_modal_diagnostic(mut error: Fault) -> Fault {
    let diag = foreground_failure_diagnostics(&error);
    if let Some(class) = rwi_core::fault_class::class_from_modal_evidence(&diag) {
        error.diagnostic = Some(Box::new(json!({ "foreground_diagnostics": diag })));
        rwi_core::fault_class::annotate(&mut error, class, None);
    }
    error
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod chrome_tests;

#[cfg(test)]
#[path = "occlusion_comprehensive_tests.rs"]
mod occlusion_comprehensive_tests;
