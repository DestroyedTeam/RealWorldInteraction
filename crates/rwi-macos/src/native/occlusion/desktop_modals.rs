//! Cross-display active high-priority OS modal radar (`RWI-PROP-20261213-006`).
//! Reuses already-enumerated on-screen windows and displays (when provided),
//! enforces zero-contact WeChat/WXWork/WeCom exclusion, same-UID verification,
//! and fail-closed unknown-owner redaction BEFORE classification (`AUDIT-20261213-024` P0-1),
//! and strictly omits output (0 B) when empty.
use super::chrome::{ChromeEnv, ChromeResolution, LiveChromeEnv, resolve_chrome};
use super::{
    InterruptionClass, OnScreenWindow, classify_interruption, title_indicates_security_auth,
};
use crate::geometry::Rect;
use crate::native::metadata::{is_excluded_name, precheck_process_allowed};
use crate::native::{Display, Window};
use serde::Serialize;
use std::path::Path;

pub(crate) const MAX_DESKTOP_SYSTEM_MODALS: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct DesktopSystemModalDisplay {
    pub id: u32,
    pub built_in: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct DesktopSystemModal {
    pub window: String,
    pub pid: u32,
    pub owner_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub interruption_class: InterruptionClass,
    pub requires_human_action: bool,
    pub recommended_action: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<DesktopSystemModalDisplay>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rectangle: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub semantic_only: bool,
}

fn bound_str(s: &str, max_chars: usize) -> String {
    s.trim().chars().take(max_chars).collect()
}

fn is_explicit_os_modal_owner(owner: Option<&str>) -> bool {
    matches!(
        owner,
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
                | "CoreServicesUIAgent"
                | "FollowUpUI"
                | "Problem Reporter"
        )
    )
}

/// Core Apple security daemons that legitimately execute under a non-console system UID
/// (e.g. `_securityagent` UID 92 / root) while presenting Touch ID, TCC, or auth sheets.
fn is_system_daemon_modal_owner(owner: Option<&str>) -> bool {
    matches!(
        owner,
        Some(
            "SecurityAgent"
                | "AuthorizationHost"
                | "CoreAuthUI"
                | "universalAccessAuthWarn"
                | "LocalAuthenticationRemoteUI"
                | "TCC"
        )
    )
}

fn is_apple_system_exec_path(path: &str) -> bool {
    path.starts_with("/System/") || path.starts_with("/Library/Apple/")
}

fn class_rank(cls: InterruptionClass) -> u8 {
    match cls {
        InterruptionClass::ProtectedSecurityModal => 3,
        InterruptionClass::DismissibleOsDialog => 2,
        InterruptionClass::OrdinaryAppInterruption => 0,
    }
}

pub(crate) fn collect_desktop_system_modals_from_on_screen(
    rows: &[OnScreenWindow],
    displays: Option<&[Display]>,
    self_pid: u32,
    env: &mut impl ChromeEnv,
) -> Vec<DesktopSystemModal> {
    let mut found: Vec<(usize, DesktopSystemModal)> = Vec::new();
    for (z_idx, row) in rows.iter().enumerate() {
        if row.pid == self_pid || !row.rect.valid() || row.rect.w < 40.0 || row.rect.h < 20.0 {
            continue;
        }
        // P0-1 fast fail-closed WeChat/WXWork/WeCom guard on CG metadata BEFORE any classification.
        if row.owner_name.as_deref().is_some_and(is_excluded_name)
            || row.title.as_deref().is_some_and(is_excluded_name)
        {
            continue;
        }
        let explicit_owner = is_explicit_os_modal_owner(row.owner_name.as_deref());
        // Only inspect process identity for explicit allowlisted owners or elevated (`layer >= 8`) windows.
        if !explicit_owner && row.layer < 8 {
            continue;
        }
        // P0-1 & AUDIT-20261213-026 P1-4: run full 5-field WeChat/WXWork/WeCom exclusion BEFORE
        // `title_indicates_security_auth` classification so excluded apps are never classified.
        let exec_path = env.executable_path(row.pid);
        let (localized, bundle_id) = env.app_identity(row.pid);
        if exec_path.as_deref().is_some_and(is_excluded_name)
            || localized.as_deref().is_some_and(is_excluded_name)
            || bundle_id.as_deref().is_some_and(is_excluded_name)
        {
            continue;
        }
        let elevated_security_title =
            !explicit_owner && title_indicates_security_auth(row.title.as_deref());
        if !explicit_owner && !elevated_security_title {
            continue;
        }
        let same_uid = env.is_same_uid(row.pid);
        let (owner_name, allow_title) = if explicit_owner {
            let Some(raw_owner) = row
                .owner_name
                .as_deref()
                .map(|s| bound_str(s, 128))
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if same_uid {
                let verified_exec = precheck_process_allowed(
                    exec_path.as_deref().map(Path::new),
                    bundle_id.as_deref(),
                    localized.as_deref(),
                );
                if verified_exec.is_none() && !is_system_daemon_modal_owner(Some(&raw_owner)) {
                    continue;
                }
                (raw_owner, verified_exec.is_some())
            } else {
                // Non-console UID: ONLY allow core Apple system security daemons (proc_pidpath
                // legitimately returns EPERM for UID 92 SecurityAgent); if exec_path IS readable
                // it must be an Apple system path, and raw title is always redacted (`None`).
                if !is_system_daemon_modal_owner(Some(&raw_owner)) {
                    continue;
                }
                if let Some(path) = exec_path.as_deref()
                    && !is_apple_system_exec_path(path)
                {
                    continue;
                }
                (raw_owner, false)
            }
        } else {
            // `elevated_security_title` (non-allowlisted process): strictly require same UID,
            // verified executable path passing 3-way WeChat precheck, AND a non-empty CG
            // `row.owner_name` (never fall back to `localized` basename or `"unknown"`, and
            // never emit raw title when CG owner identity is missing; `AUDIT-20261213-026` P1-4).
            if !same_uid {
                continue;
            }
            if precheck_process_allowed(
                exec_path.as_deref().map(Path::new),
                bundle_id.as_deref(),
                localized.as_deref(),
            )
            .is_none()
            {
                continue;
            }
            let Some(raw_owner) = row
                .owner_name
                .as_deref()
                .map(|s| bound_str(s, 128))
                .filter(|s| !s.is_empty() && !is_excluded_name(s))
            else {
                continue;
            };
            (raw_owner, true)
        };
        let effective_rect = match resolve_chrome(row, self_pid, env) {
            ChromeResolution::Ignore => continue,
            ChromeResolution::KeepOriginal => row.rect,
            ChromeResolution::SubRegions(rects) => {
                let Some(first) = rects
                    .into_iter()
                    .find(|r| r.valid() && r.w >= 40.0 && r.h >= 20.0)
                else {
                    continue;
                };
                first
            }
        };
        let cls = classify_interruption(row, None, Some([effective_rect.w, effective_rect.h]));
        if cls == InterruptionClass::OrdinaryAppInterruption {
            continue;
        }
        let title = if allow_title {
            row.title
                .as_deref()
                .map(|s| bound_str(s, 120))
                .filter(|s| !s.is_empty())
        } else {
            None
        };
        let display = displays
            .and_then(|list| crate::native::metadata::display_for_window(list, effective_rect))
            .map(|d| DesktopSystemModalDisplay {
                id: d.id,
                built_in: d.built_in,
            });
        let semantic_only = matches!(
            row.owner_name.as_deref(),
            Some("CoreServicesUIAgent" | "UserNotificationCenter")
        );
        found.push((
            z_idx,
            DesktopSystemModal {
                window: format!("cgwindow:{}", row.id),
                pid: row.pid,
                owner_name,
                title,
                interruption_class: cls,
                requires_human_action: cls.requires_human_action(),
                recommended_action: cls.recommended_action(),
                display,
                rectangle: Some([
                    effective_rect.x,
                    effective_rect.y,
                    effective_rect.w,
                    effective_rect.h,
                ]),
                semantic_only,
            },
        ));
    }
    found.sort_by(|(za, a), (zb, b)| {
        b.requires_human_action
            .cmp(&a.requires_human_action)
            .then_with(|| class_rank(b.interruption_class).cmp(&class_rank(a.interruption_class)))
            .then_with(|| za.cmp(zb))
    });
    found
        .into_iter()
        .take(MAX_DESKTOP_SYSTEM_MODALS)
        .map(|(_, m)| m)
        .collect()
}

pub(crate) fn enrich_modal_displays(modals: &mut [DesktopSystemModal], displays: &[Display]) {
    for modal in modals.iter_mut() {
        if modal.display.is_none()
            && let Some([x, y, w, h]) = modal.rectangle
        {
            modal.display =
                crate::native::metadata::display_for_window(displays, Rect { x, y, w, h }).map(
                    |d| DesktopSystemModalDisplay {
                        id: d.id,
                        built_in: d.built_in,
                    },
                );
        }
    }
}

pub(crate) fn collect_desktop_system_modals_from_windows(
    windows: &[Window],
    displays: Option<&[Display]>,
    self_pid: u32,
    env: &mut impl ChromeEnv,
) -> Vec<DesktopSystemModal> {
    let rows: Vec<OnScreenWindow> = windows
        .iter()
        .filter(|w| w.alpha.is_finite() && w.alpha > 0.0)
        .map(|w| OnScreenWindow {
            id: w.id,
            pid: w.pid,
            layer: w.layer,
            alpha: w.alpha,
            rect: w.rect,
            owner_name: w.owner_name.clone(),
            title: w.title.clone(),
        })
        .collect();
    collect_desktop_system_modals_from_on_screen(&rows, displays, self_pid, env)
}

pub(crate) fn collect_desktop_system_modals_live(
    windows: &[Window],
    displays: Option<&[Display]>,
) -> Vec<DesktopSystemModal> {
    let mut env = LiveChromeEnv::with_displays(displays);
    collect_desktop_system_modals_from_windows(windows, displays, std::process::id(), &mut env)
}

pub(crate) fn attach_desktop_system_modals_to_caps(
    caps: &mut serde_json::Value,
    last_observation: Option<&serde_json::Value>,
) {
    if let Some(modals) = last_observation
        .and_then(|obs| obs.get("desktop_system_modals"))
        .filter(|v| v.as_array().is_some_and(|rows| !rows.is_empty()))
    {
        caps["desktop_system_modals"] = modals.clone();
        return;
    }
    if last_observation.is_none()
        && let Ok(inventory) = crate::native::window_inventory()
    {
        let mut modals = collect_desktop_system_modals_live(&inventory.windows, None);
        if !modals.is_empty() {
            if let Ok(displays) = crate::native::displays() {
                enrich_modal_displays(&mut modals, &displays);
            }
            caps["desktop_system_modals"] = serde_json::json!(modals);
        }
    }
}

#[cfg(test)]
pub(crate) fn analyze_top_windows(
    rows: &[OnScreenWindow],
    self_pid: u32,
) -> Vec<serde_json::Value> {
    let mut env = super::chrome::FailClosedTestEnv;
    analyze_top_windows_with_env(rows, self_pid, &mut env)
}

pub(crate) fn analyze_top_windows_with_env(
    rows: &[OnScreenWindow],
    self_pid: u32,
    env: &mut impl ChromeEnv,
) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for row in rows {
        if out.len() >= super::MAX_TOP_WINDOWS {
            break;
        }
        let rects = match resolve_chrome(row, self_pid, env) {
            ChromeResolution::Ignore => continue,
            ChromeResolution::KeepOriginal => vec![row.rect],
            ChromeResolution::SubRegions(rects) => rects,
        };
        for rect in rects {
            if out.len() >= super::MAX_TOP_WINDOWS {
                break;
            }
            if rect.w < 40.0 || rect.h < 24.0 {
                continue;
            }
            let class = classify_interruption(row, None, Some([rect.w, rect.h]));
            let modal = !matches!(class, InterruptionClass::OrdinaryAppInterruption);
            out.push(serde_json::json!({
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

pub(crate) fn foreground_failure_diagnostics(error: &rwi_core::Fault) -> serde_json::Value {
    let top_windows = super::on_screen_windows()
        .map(|rows| {
            let mut env = LiveChromeEnv::new();
            analyze_top_windows_with_env(&rows, std::process::id(), &mut env)
        })
        .unwrap_or_default();
    let system_modal_present = top_windows
        .iter()
        .any(|row| row["system_modal_likely"] == true);
    serde_json::json!({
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
pub(crate) fn with_foreground_modal_diagnostic(mut error: rwi_core::Fault) -> rwi_core::Fault {
    let diag = foreground_failure_diagnostics(&error);
    if let Some(class) = rwi_core::fault_class::class_from_modal_evidence(&diag) {
        error.diagnostic = Some(Box::new(
            serde_json::json!({ "foreground_diagnostics": diag }),
        ));
        rwi_core::fault_class::annotate(&mut error, class, None);
    }
    error
}

#[cfg(test)]
#[path = "desktop_modals_tests.rs"]
mod tests;
