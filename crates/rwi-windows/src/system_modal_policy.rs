//! Portable Windows desktop-wide high-priority system modal radar
//! (`RWI-PROP-20261213-006`).
//!
//! Produces the cross-platform isomorphic `desktop_system_modals` projection
//! shared with macOS (omitted when empty, bounded to `MAX_DESKTOP_SYSTEM_MODALS`,
//! sorted by `requires_human_action` -> `interruption_class` priority -> Z-order).
use crate::{
    popup_policy::{
        PopupStyleFacts, WS_EX_TOOLWINDOW_MASK, WS_EX_TOPMOST_MASK, WS_POPUP_MASK,
        classify_interruption, interruption_priority, is_non_blocking_overlay, is_os_dialog_class,
    },
    uia_semantics::is_excluded_wechat_process,
};
use rwi_imaging::Rect;
use serde::Serialize;
use std::cmp::Reverse;

pub const MAX_DESKTOP_SYSTEM_MODALS: usize = 8;
pub const MAX_MODAL_OWNER_NAME_CHARS: usize = 128;
pub const MAX_MODAL_TITLE_CHARS: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModalDisplayRef {
    pub id: u32,
    pub built_in: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DesktopSystemModal {
    pub window: String,
    pub pid: u32,
    pub owner_name: String,
    pub interruption_class: &'static str,
    pub requires_human_action: bool,
    pub recommended_action: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<ModalDisplayRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rectangle: Option<[i32; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semantic_only: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct DesktopModalCandidate<'a> {
    pub window: &'a str,
    pub pid: u32,
    pub owner_name: Option<&'a str>,
    pub class: &'a str,
    pub title: &'a str,
    pub style: u32,
    pub ex_style: u32,
    pub display_affinity: u32,
    pub uipi_blocked: Option<bool>,
    pub target_elevated: Option<bool>,
    pub rectangle: Option<Rect>,
    pub display: Option<ModalDisplayRef>,
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Resolve the display hosting a desktop modal using exact containment first,
/// then largest positive intersection area across monitors.
pub fn resolve_modal_display(
    rect: Rect,
    displays: &[(u32, bool, Rect)],
) -> Option<ModalDisplayRef> {
    if let Some(&(id, built_in, _)) = displays.iter().find(|(_, _, d)| d.contains(rect)) {
        return Some(ModalDisplayRef { id, built_in });
    }
    let rx0 = i64::from(rect.x);
    let ry0 = i64::from(rect.y);
    let rx1 = rx0 + i64::from(rect.width);
    let ry1 = ry0 + i64::from(rect.height);
    displays
        .iter()
        .filter_map(|&(id, built_in, d)| {
            let dx0 = i64::from(d.x);
            let dy0 = i64::from(d.y);
            let dx1 = dx0 + i64::from(d.width);
            let dy1 = dy0 + i64::from(d.height);
            let ix = (rx1.min(dx1) - rx0.max(dx0)).max(0);
            let iy = (ry1.min(dy1) - ry0.max(dy0)).max(0);
            let area = ix.saturating_mul(iy);
            (area > 0).then_some((area, id, built_in))
        })
        .max_by_key(|&(area, _, _)| area)
        .map(|(_, id, built_in)| ModalDisplayRef { id, built_in })
}

/// Classify a visible, non-minimized, non-cloaked top-level window as a
/// high-priority desktop-wide system modal (`None` for ordinary user windows,
/// app popups, non-blocking overlays, idle shell flyouts, or excluded apps).
pub fn classify_desktop_system_modal(
    candidate: &DesktopModalCandidate<'_>,
) -> Option<DesktopSystemModal> {
    if is_non_blocking_overlay(candidate.class, candidate.ex_style) {
        return None;
    }
    if candidate.owner_name.is_some_and(is_excluded_wechat_process)
        || is_excluded_wechat_process(candidate.class)
        || is_excluded_wechat_process(candidate.title)
    {
        return None;
    }
    let proc_lower = candidate
        .owner_name
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let uipi_blocked = candidate.uipi_blocked == Some(true);
    let os_dialog = is_os_dialog_class(candidate.class);
    let uipi_dialog = uipi_blocked
        && (os_dialog
            || (candidate.style & WS_POPUP_MASK) != 0
            || (candidate.ex_style & WS_EX_TOOLWINDOW_MASK) != 0);
    let classif = classify_interruption(&PopupStyleFacts {
        class: candidate.class,
        title: candidate.title,
        process_name: candidate.owner_name,
        style: candidate.style,
        ex_style: candidate.ex_style,
        display_affinity: candidate.display_affinity,
        uipi_blocked: candidate.uipi_blocked,
        target_elevated: candidate.target_elevated,
        owned_by_target: false,
    });
    let include = match classif.interruption_class {
        "protected_security_modal" => match classif.popup_subtype {
            "uac_consent" => {
                matches!(candidate.class, "ConsentUI" | "SecureDesktop")
                    || proc_lower == "consent.exe"
                    || uipi_dialog
            }
            "firewall_network_alert" => {
                candidate.class == "Shell_SystemDialog"
                    || matches!(
                        proc_lower.as_str(),
                        "pickerhost.exe" | "rundll32.exe" | "consent.exe"
                    )
                    || os_dialog
                    || uipi_dialog
            }
            "credential_or_hello_prompt" => {
                matches!(
                    candidate.class,
                    "Credential Dialog Xaml Host" | "Shell_SystemDialog"
                ) || proc_lower == "credentialuibroker.exe"
                    || os_dialog
                    || uipi_dialog
            }
            "smartscreen_filter" => {
                proc_lower == "smartscreen.exe"
                    || candidate.class == "Shell_SystemDialog"
                    || os_dialog
                    || uipi_dialog
            }
            "system_security_modal" => true,
            "capture_protected_modal" => {
                (candidate.ex_style & WS_EX_TOPMOST_MASK) != 0
                    || os_dialog
                    || (candidate.style & WS_POPUP_MASK) != 0
            }
            _ => false,
        },
        "elevated_uipi_modal" => classif.popup_subtype == "elevated_uipi_dialog",
        "dismissible_os_dialog" => match classif.popup_subtype {
            "os_app_crash_wer"
            | "os_windows_update_prompt"
            | "os_privacy_consent_dialog"
            | "os_open_with_dialog"
            | "os_installer_dialog" => true,
            "os_file_or_confirm_dialog" => matches!(
                candidate.class,
                "Shell_SystemDialog" | "Shell_Dialog" | "OperationStatusWindow" | "TaskDialog"
            ),
            _ => false,
        },
        _ => false,
    };
    if !include {
        return None;
    }
    let owner_raw = candidate
        .owner_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let cls = candidate.class.trim();
            (!cls.is_empty()).then_some(cls)
        })
        .unwrap_or("unknown");
    let title_trimmed = candidate.title.trim();
    let title =
        (!title_trimmed.is_empty()).then(|| truncate_chars(title_trimmed, MAX_MODAL_TITLE_CHARS));
    let rectangle = candidate.rectangle.and_then(|r| {
        Some([
            r.x,
            r.y,
            i32::try_from(r.width).ok()?,
            i32::try_from(r.height).ok()?,
        ])
    });
    Some(DesktopSystemModal {
        window: candidate.window.to_owned(),
        pid: candidate.pid,
        owner_name: truncate_chars(owner_raw, MAX_MODAL_OWNER_NAME_CHARS),
        interruption_class: classif.interruption_class,
        requires_human_action: classif.requires_human_action,
        recommended_action: classif.recommended_action,
        title,
        display: candidate.display.clone(),
        rectangle,
        semantic_only: None,
    })
}

/// Deduplicate by window handle, sort by `requires_human_action: true` first ->
/// `interruption_class` priority desc -> front-to-back `z_index` asc, and cap
/// to `MAX_DESKTOP_SYSTEM_MODALS`.
pub fn finalize_desktop_system_modals(
    mut entries: Vec<(usize, DesktopSystemModal)>,
) -> Vec<DesktopSystemModal> {
    entries.sort_by_key(|(z, m)| {
        (
            !m.requires_human_action,
            Reverse(interruption_priority(m.interruption_class)),
            *z,
        )
    });
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for (_, modal) in entries {
        if seen.contains(&modal.window) {
            continue;
        }
        seen.push(modal.window.clone());
        out.push(modal);
        if out.len() >= MAX_DESKTOP_SYSTEM_MODALS {
            break;
        }
    }
    out
}

/// Keep the highest-priority prefix of `modals` whose compact JSON array fits
/// within `max_bytes` so `discover` never exceeds the 12 KiB `catalog_page`
/// metadata budget even with long UTF-8 titles or multi-display headers.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn fit_modals_to_byte_budget(
    modals: &[DesktopSystemModal],
    max_bytes: usize,
) -> Vec<DesktopSystemModal> {
    if modals.is_empty() || max_bytes < 2 {
        return Vec::new();
    }
    let mut kept = Vec::new();
    for modal in modals {
        kept.push(modal.clone());
        if !serde_json::to_vec(&kept).is_ok_and(|bytes| bytes.len() <= max_bytes) {
            kept.pop();
            break;
        }
    }
    kept
}

#[cfg(test)]
mod tests;
