//! Cross-display active high-priority OS modal radar (`RWI-PROP-20261213-006`).
//! Reuses already-enumerated on-screen windows (zero extra CGWindowList IPC),
//! strictly omits output (0 B) when empty, and emits an isomorphic JSON schema
//! matching Windows `desktop_system_modals`.
use super::chrome::{ChromeEnv, ChromeResolution, LiveChromeEnv, resolve_chrome};
use super::{
    InterruptionClass, OnScreenWindow, classify_interruption, title_indicates_security_auth,
};
use crate::geometry::Rect;
use crate::native::{Display, Window};
use serde::Serialize;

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
        let explicit_owner = is_explicit_os_modal_owner(row.owner_name.as_deref());
        let elevated_security_title =
            row.layer >= 8 && title_indicates_security_auth(row.title.as_deref());
        if !explicit_owner && !elevated_security_title {
            continue;
        }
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
        let owner_name = row
            .owner_name
            .as_deref()
            .map(|s| bound_str(s, 128))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into());
        let title = row
            .title
            .as_deref()
            .map(|s| bound_str(s, 120))
            .filter(|s| !s.is_empty());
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
    let mut env = LiveChromeEnv::new();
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
mod tests {
    use super::*;
    use crate::native::occlusion::chrome::ChromeEnv;

    struct StubEnv {
        displays: Vec<Rect>,
        nc_regions: Option<Vec<Rect>>,
    }
    impl ChromeEnv for StubEnv {
        fn executable_path(&mut self, pid: u32) -> Option<String> {
            (pid == 900).then(|| {
                "/System/Library/CoreServices/NotificationCenter.app/Contents/MacOS/NotificationCenter"
                    .into()
            })
        }
        fn active_displays(&self) -> &[Rect] {
            &self.displays
        }
        fn notification_center_regions(
            &mut self,
            _pid: u32,
            _window_id: u32,
            _window_rect: Rect,
        ) -> Option<Vec<Rect>> {
            self.nc_regions.clone()
        }
    }

    #[test]
    fn collects_and_sorts_cross_display_os_modals_while_ignoring_empty_nc_and_ordinary_apps() {
        let displays = vec![
            Display {
                id: 1,
                uuid: None,
                built_in: true,
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1800.0,
                    h: 1169.0,
                },
                pixels: [3600, 2338],
                rotation: 0.0,
            },
            Display {
                id: 2,
                uuid: None,
                built_in: false,
                rect: Rect {
                    x: 1800.0,
                    y: 0.0,
                    w: 1920.0,
                    h: 1080.0,
                },
                pixels: [1920, 1080],
                rotation: 0.0,
            },
        ];
        let windows = vec![
            Window {
                id: 10,
                pid: 900,
                layer: 23,
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1800.0,
                    h: 1169.0,
                },
                alpha: 1.0,
                title: None,
                owner_name: Some("NotificationCenter".into()),
            },
            Window {
                id: 20,
                pid: 500,
                layer: 8,
                rect: Rect {
                    x: 2000.0,
                    y: 300.0,
                    w: 420.0,
                    h: 220.0,
                },
                alpha: 1.0,
                title: Some("Blender".into()),
                owner_name: Some("CoreServicesUIAgent".into()),
            },
            Window {
                id: 30,
                pid: 600,
                layer: 1000,
                rect: Rect {
                    x: 600.0,
                    y: 300.0,
                    w: 440.0,
                    h: 240.0,
                },
                alpha: 1.0,
                title: Some("Touch ID".into()),
                owner_name: Some("SecurityAgent".into()),
            },
            Window {
                id: 40,
                pid: 700,
                layer: 0,
                rect: Rect {
                    x: 100.0,
                    y: 100.0,
                    w: 800.0,
                    h: 600.0,
                },
                alpha: 1.0,
                title: Some("Krita".into()),
                owner_name: Some("Krita".into()),
            },
        ];
        let mut env = StubEnv {
            displays: displays.iter().map(|d| d.rect).collect(),
            nc_regions: Some(vec![]), // empty NotificationCenter -> ignored
        };
        let modals =
            collect_desktop_system_modals_from_windows(&windows, Some(&displays), 1, &mut env);
        assert_eq!(modals.len(), 2);
        // ProtectedSecurityModal (requires_human_action=true) sorts before DismissibleOsDialog.
        assert_eq!(modals[0].owner_name, "SecurityAgent");
        assert!(modals[0].requires_human_action);
        assert_eq!(modals[0].display.as_ref().unwrap().id, 1);
        assert_eq!(modals[1].owner_name, "CoreServicesUIAgent");
        assert!(!modals[1].requires_human_action);
        assert!(modals[1].semantic_only);
        assert_eq!(modals[1].display.as_ref().unwrap().id, 2);
        assert!(!modals[1].display.as_ref().unwrap().built_in);
    }
}
