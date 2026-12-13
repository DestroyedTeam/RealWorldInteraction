//! Portable Windows desktop-wide high-priority system modal radar
//! (`RWI-PROP-20261213-006`).
//!
//! Produces the cross-platform isomorphic `desktop_system_modals` projection
//! shared with macOS (omitted when empty, bounded to `MAX_DESKTOP_SYSTEM_MODALS`,
//! sorted by `requires_human_action` -> `interruption_class` priority -> Z-order).
use crate::{
    WindowRecord, catalog_page,
    popup_policy::{
        PopupStyleFacts, WS_EX_TOOLWINDOW_MASK, WS_EX_TOPMOST_MASK, WS_POPUP_MASK,
        classify_interruption, display_affinity_label, interruption_priority,
        is_non_blocking_overlay, is_os_dialog_class,
    },
    uia_semantics::is_excluded_wechat_process,
    window_geometry_policy::is_application_frame_host_path,
};
use rwi_core::Result;
use rwi_imaging::Rect;
use serde::Serialize;
use std::cmp::Reverse;

pub const MAX_DESKTOP_SYSTEM_MODALS: usize = 8;
pub const MAX_MODAL_OWNER_NAME_CHARS: usize = 128;
pub const MAX_MODAL_TITLE_CHARS: usize = 120;
pub const MIN_DESKTOP_MODAL_EDGE_PX: u32 = 32;
pub const CATALOG_METADATA_BUDGET_BYTES: usize = 12 * 1024;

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

fn is_exact_native_security_class(class: &str) -> bool {
    matches!(
        class,
        "ConsentUI" | "SecureDesktop" | "Credential Dialog Xaml Host" | "Shell_SystemDialog"
    )
}

fn is_known_os_security_process(proc_lower: &str) -> bool {
    matches!(
        proc_lower,
        "consent.exe"
            | "credentialuibroker.exe"
            | "smartscreen.exe"
            | "pickerhost.exe"
            | "csrss.exe"
            | "winlogon.exe"
            | "lsass.exe"
            | "securityhealthsystray.exe"
            | "useroobebroker.exe"
            | "sechealthui.exe"
            | "msascuil.exe"
            | "lockapp.exe"
            | "logonui.exe"
    )
}

/// Classify a visible, non-minimized, non-cloaked top-level window as a
/// high-priority desktop-wide system modal (`None` for ordinary user windows,
/// app popups, non-blocking overlays, off-screen/tiny proxies, unresolved UWP
/// hosts, idle shell flyouts, or excluded apps).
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
    let rect = candidate.rectangle?;
    if rect.width < MIN_DESKTOP_MODAL_EDGE_PX || rect.height < MIN_DESKTOP_MODAL_EDGE_PX {
        return None;
    }
    let display = candidate.display.clone()?;
    // Unresolved UWP ApplicationFrameHost or unreadable process identity fails
    // closed unless the window carries an exact native OS security class.
    let resolved_owner = candidate
        .owner_name
        .map(str::trim)
        .filter(|s| !s.is_empty() && !is_application_frame_host_path(s));
    let exact_native_security_class = is_exact_native_security_class(candidate.class);
    if resolved_owner.is_none() && !exact_native_security_class {
        return None;
    }
    let proc_lower = resolved_owner
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let effective_title = if resolved_owner.is_some() {
        candidate.title
    } else {
        ""
    };
    let uipi_blocked = candidate.uipi_blocked == Some(true);
    let os_dialog = is_os_dialog_class(candidate.class);
    let uipi_dialog = uipi_blocked
        && (os_dialog
            || (candidate.style & WS_POPUP_MASK) != 0
            || (candidate.ex_style & WS_EX_TOOLWINDOW_MASK) != 0);
    let classif = classify_interruption(&PopupStyleFacts {
        class: candidate.class,
        title: effective_title,
        process_name: resolved_owner,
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
                exact_native_security_class
                    || is_known_os_security_process(&proc_lower)
                    || matches!(
                        candidate.class,
                        "Shell_Dialog" | "Shell_SystemDialog" | "TaskDialog"
                    )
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
    let owner_raw = resolved_owner.unwrap_or_else(|| candidate.class.trim());
    let title = resolved_owner.and_then(|_| {
        let title_trimmed = candidate.title.trim();
        (!title_trimmed.is_empty()).then(|| truncate_chars(title_trimmed, MAX_MODAL_TITLE_CHARS))
    });
    let rectangle = Some([
        rect.x,
        rect.y,
        i32::try_from(rect.width).ok()?,
        i32::try_from(rect.height).ok()?,
    ]);
    Some(DesktopSystemModal {
        window: candidate.window.to_owned(),
        pid: candidate.pid,
        owner_name: truncate_chars(owner_raw, MAX_MODAL_OWNER_NAME_CHARS),
        interruption_class: classif.interruption_class,
        requires_human_action: classif.requires_human_action,
        recommended_action: classif.recommended_action,
        title,
        display: Some(display),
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

/// Build Page 0 of a discovery catalog while dynamically fitting advisory
/// `desktop_system_modals` into the exact remaining byte headroom after
/// accounting for the actual serialized header + first window row (`rows[..1]`).
/// Guarantees that advisory modals can never push a valid `discover` response
/// over `catalog_page`'s 12 KiB `discovery_metadata_budget`.
pub fn catalog_page_with_optional_modals(
    base_header: serde_json::Value,
    modals: &[DesktopSystemModal],
    rows: &[WindowRecord],
    catalog_id: &str,
    native_complete: bool,
) -> Result<serde_json::Value> {
    if modals.is_empty() {
        return catalog_page(base_header, rows, catalog_id, 0, native_complete);
    }
    let probe_rows = &rows[..rows.len().min(1)];
    let probe_page = catalog_page(
        base_header.clone(),
        probe_rows,
        catalog_id,
        0,
        native_complete,
    )?;
    let cursor_reserve = if rows.len() > 1 {
        catalog_id.len() + 24
    } else {
        0
    };
    let base_len =
        serde_json::to_vec(&probe_page).map_or(CATALOG_METADATA_BUDGET_BYTES, |b| b.len());
    let available = CATALOG_METADATA_BUDGET_BYTES
        .saturating_sub(base_len)
        .saturating_sub(cursor_reserve)
        .saturating_sub(48);
    let fitted = fit_modals_to_byte_budget(modals, available);
    if !fitted.is_empty() {
        let mut header_with_modals = base_header.clone();
        if let Some(map) = header_with_modals.as_object_mut() {
            map.insert("desktop_system_modals".into(), serde_json::json!(fitted));
        }
        match catalog_page(header_with_modals, rows, catalog_id, 0, native_complete) {
            Ok(page) => return Ok(page),
            Err(err) if err.code == "discovery_metadata_budget" => {}
            Err(err) => return Err(err),
        }
    }
    catalog_page(base_header, rows, catalog_id, 0, native_complete)
}

/// Resolve a process display name from `rec_owner_name` / `sec_process_name`
/// without ever resurrecting `ApplicationFrameHost.exe` after `desktop::record`
/// intentionally cleared an unresolved UWP host to `None`.
pub fn resolve_non_host_owner<'a>(
    rec_owner_name: Option<&'a str>,
    sec_process_name: Option<&'a str>,
) -> Option<&'a str> {
    rec_owner_name
        .map(str::trim)
        .filter(|s| !s.is_empty() && !is_application_frame_host_path(s))
        .or_else(|| {
            sec_process_name
                .map(str::trim)
                .filter(|s| !s.is_empty() && !is_application_frame_host_path(s))
        })
}

/// Portable input for building a privacy-redacted `occluding_windows` entry
/// (`AUDIT-20261213-023` P1-2), sharing the exact 0-WeChat and unreadable-owner
/// title-suppression policy used by `desktop_system_modals`.
#[derive(Debug, Clone)]
pub struct OcclusionEntryInput<'a> {
    pub window: &'a str,
    pub pid: u32,
    pub rec_owner_name: Option<&'a str>,
    pub sec_process_name: Option<&'a str>,
    pub class: &'a str,
    pub title: &'a str,
    pub owned_by_target: bool,
    pub style: u32,
    pub ex_style: u32,
    pub display_affinity: u32,
    pub target_integrity: Option<&'a str>,
    pub target_elevated: Option<bool>,
    pub uipi_blocked: Option<bool>,
    pub bounds: Option<([i32; 4], [i64; 4], f64)>,
}

/// Build an `occluding_windows` JSON entry with Pillar-3 redaction:
/// - Any excluded WeChat/WeWork/WeCom match emits an anonymous redacted entry
///   (`window`/`pid`/`process_name`/`class`/`title` all `null`,
///   `redacted_excluded_app: true`) while preserving `window_occluded: true`.
/// - Any unreadable/protected process or unresolved UWP host
///   (`resolve_non_host_owner == None`) suppresses the unverified `title`
///   (`null`) and disables title-based heuristics.
pub fn build_redacted_occlusion_entry(input: &OcclusionEntryInput<'_>) -> serde_json::Value {
    if input.rec_owner_name.is_some_and(is_excluded_wechat_process)
        || input
            .sec_process_name
            .is_some_and(is_excluded_wechat_process)
        || is_excluded_wechat_process(input.class)
        || is_excluded_wechat_process(input.title)
    {
        let mut obj = serde_json::json!({
            "window": serde_json::Value::Null,
            "pid": serde_json::Value::Null,
            "process_name": serde_json::Value::Null,
            "class": serde_json::Value::Null,
            "title": serde_json::Value::Null,
            "redacted_excluded_app": true,
            "owned_by_target": false,
            "interruption_class": "ordinary_app_interruption",
            "popup_subtype": "excluded_app_window",
            "requires_human_action": true,
            "recommended_action": "escalate_to_human_and_wait",
        });
        if let Some((_, _, ratio)) = input.bounds
            && let Some(map) = obj.as_object_mut()
        {
            map.insert("overlap_ratio".into(), serde_json::json!(ratio));
        }
        return obj;
    }

    let process_name = resolve_non_host_owner(input.rec_owner_name, input.sec_process_name);
    let effective_title = if process_name.is_some() {
        input.title
    } else {
        ""
    };
    let title_value = if process_name.is_some() {
        serde_json::json!(input.title)
    } else {
        serde_json::Value::Null
    };
    let classif = classify_interruption(&PopupStyleFacts {
        class: input.class,
        title: effective_title,
        process_name,
        style: input.style,
        ex_style: input.ex_style,
        display_affinity: input.display_affinity,
        uipi_blocked: input.uipi_blocked,
        target_elevated: input.target_elevated,
        owned_by_target: input.owned_by_target,
    });
    let mut obj = serde_json::json!({
        "window": input.window,
        "pid": input.pid,
        "process_name": process_name,
        "class": input.class,
        "title": title_value,
        "owned_by_target": input.owned_by_target,
        "topmost": (input.ex_style & WS_EX_TOPMOST_MASK) != 0,
        "tool_window": (input.ex_style & WS_EX_TOOLWINDOW_MASK) != 0,
        "popup_style": (input.style & WS_POPUP_MASK) != 0,
        "integrity_level": input.target_integrity,
        "target_elevated": input.target_elevated,
        "uipi_blocked": input.uipi_blocked,
        "display_affinity": display_affinity_label(input.display_affinity),
        "capture_protected": classif.capture_protected,
        "system_modal_likely": classif.system_modal_likely,
        "interruption_class": classif.interruption_class,
        "popup_subtype": classif.popup_subtype,
        "requires_human_action": classif.requires_human_action,
        "recommended_action": classif.recommended_action,
    });
    if let Some((b, ob, ratio)) = input.bounds
        && let Some(map) = obj.as_object_mut()
    {
        map.insert("bounds".into(), serde_json::json!(b));
        map.insert("overlap_bounds".into(), serde_json::json!(ob));
        map.insert("overlap_ratio".into(), serde_json::json!(ratio));
    }
    obj
}

#[cfg(test)]
mod occlusion_tests;
#[cfg(test)]
mod tests;
