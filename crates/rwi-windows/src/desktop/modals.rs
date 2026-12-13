//! Unified Win32 Z-order occlusion and cross-monitor desktop system modal radar
//! (`RWI-PROP-20261213-006`).
//!
//! Reuses existing `EnumWindows` records (in `discover`) or a single front-to-back
//! `FindWindowExW` walk (in `observe`/`visual`/`live`) with per-PID process
//! security caching so there is zero extra window enumeration IPC.
use super::*;
use crate::{
    capture::window_display_affinity,
    capture_policy::occlusion_probe_points,
    desktop::integrity::inspect_target_process,
    integrity_policy::TargetSecurityFacts,
    popup_policy::{
        PopupStyleFacts, WS_EX_TOOLWINDOW_MASK, WS_EX_TOPMOST_MASK, WS_POPUP_MASK,
        classify_interruption, display_affinity_label, is_non_blocking_overlay,
    },
    system_modal_policy::{
        DesktopModalCandidate, DesktopSystemModal, classify_desktop_system_modal,
        finalize_desktop_system_modals, resolve_modal_display,
    },
    window_geometry_policy::is_application_frame_host_path,
};
use serde_json::{Value, json};
use std::collections::HashMap;

fn is_abort_fault(err: &rwi_core::Fault) -> bool {
    matches!(
        err.code.as_str(),
        "operation_cancelled"
            | "operation_deadline"
            | "operation_finishing"
            | "lease_expired_during_dispatch"
    )
}

/// Resolve process display name without resurrecting `ApplicationFrameHost.exe`
/// after `desktop::record` intentionally cleared an unresolved UWP host to `None`.
fn resolved_owner_name<'a>(rec: &'a WindowRecord, sec: &'a TargetSecurityFacts) -> Option<&'a str> {
    rec.owner_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !is_application_frame_host_path(s))
        .or_else(|| {
            sec.process_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !is_application_frame_host_path(s))
        })
}

fn display_tuples(displays: &[Display]) -> Vec<(u32, bool, Rect)> {
    displays
        .iter()
        .map(|d| (d.id, d.built_in, d.physical_rect))
        .collect()
}

fn build_occlusion_entry(
    cur: HWND,
    rec: &WindowRecord,
    owned_by_target: bool,
    style: u32,
    ex_style: u32,
    sec: &TargetSecurityFacts,
    bounds: Option<([i32; 4], [i64; 4], f64)>,
) -> Value {
    let affinity = window_display_affinity(cur);
    let process_name = resolved_owner_name(rec, sec);
    let classif = classify_interruption(&PopupStyleFacts {
        class: &rec.class,
        title: &rec.title,
        process_name,
        style,
        ex_style,
        display_affinity: affinity,
        uipi_blocked: sec.uipi_blocked,
        target_elevated: sec.target_elevated,
        owned_by_target,
    });
    let mut obj = json!({
        "window": rec.window,
        "pid": rec.pid,
        "process_name": process_name,
        "class": rec.class,
        "title": rec.title,
        "owned_by_target": owned_by_target,
        "topmost": (ex_style & WS_EX_TOPMOST_MASK) != 0,
        "tool_window": (ex_style & WS_EX_TOOLWINDOW_MASK) != 0,
        "popup_style": (style & WS_POPUP_MASK) != 0,
        "integrity_level": sec.target_integrity,
        "target_elevated": sec.target_elevated,
        "uipi_blocked": sec.uipi_blocked,
        "display_affinity": display_affinity_label(affinity),
        "capture_protected": classif.capture_protected,
        "system_modal_likely": classif.system_modal_likely,
        "interruption_class": classif.interruption_class,
        "popup_subtype": classif.popup_subtype,
        "requires_human_action": classif.requires_human_action,
        "recommended_action": classif.recommended_action,
    });
    if let Some((b, ob, ratio)) = bounds
        && let Some(map) = obj.as_object_mut()
    {
        map.insert("bounds".into(), json!(b));
        map.insert("overlap_bounds".into(), json!(ob));
        map.insert("overlap_ratio".into(), json!(ratio));
    }
    obj
}

/// Extract desktop-wide high-priority system modals from an already-enumerated
/// `desktop::windows()` slice (used by `discover` BEFORE caller filters so
/// filtered queries like `owner_contains="Blender"` still surface UAC/SmartScreen/
/// Credential/Firewall/WER modals on any monitor with zero extra `EnumWindows`).
pub(crate) fn collect_from_records(
    windows: &[WindowRecord],
    displays: &[Display],
) -> Result<Vec<DesktopSystemModal>> {
    let display_rects = display_tuples(displays);
    let mut sec_cache: HashMap<u32, TargetSecurityFacts> = HashMap::new();
    let mut found = Vec::new();

    for rec in windows {
        checkpoint("windows_modal_scan")?;
        if !rec.visible || rec.minimized || rec.cloaked != Some(false) {
            continue;
        }
        let Some(crect) = rec.dwm_visible_frame.or(rec.rectangle) else {
            continue;
        };
        if crect.width == 0 || crect.height == 0 {
            continue;
        }
        let Ok(cur) = hwnd(&rec.window) else {
            continue;
        };
        let style = unsafe { GetWindowLongPtrW(cur, GWL_STYLE) } as u32;
        let ex_style = unsafe { GetWindowLongPtrW(cur, GWL_EXSTYLE) } as u32;
        if is_non_blocking_overlay(&rec.class, ex_style) {
            continue;
        }
        let sec = sec_cache
            .entry(rec.pid)
            .or_insert_with(|| inspect_target_process(rec.pid));
        let owner_name = resolved_owner_name(rec, sec);
        let affinity = window_display_affinity(cur);
        let display = resolve_modal_display(crect, &display_rects);
        if let Some(modal) = classify_desktop_system_modal(&DesktopModalCandidate {
            window: &rec.window,
            pid: rec.pid,
            owner_name,
            class: &rec.class,
            title: &rec.title,
            style,
            ex_style,
            display_affinity: affinity,
            uipi_blocked: sec.uipi_blocked,
            target_elevated: sec.target_elevated,
            rectangle: Some(crect),
            display,
        }) {
            found.push((rec.z_index, modal));
        }
    }
    Ok(finalize_desktop_system_modals(found))
}

/// Single front-to-back Win32 Z-order pass (`FindWindowExW` across all ZBID
/// bands + `WindowFromPoint` fallback for target occlusion) returning:
/// 1. Up to 5 unique higher-z windows overlapping `rect` (`occluding_windows`).
/// 2. Up to 8 cross-monitor high-priority desktop system modals (when
///    `displays` is non-empty).
pub(crate) fn collect_occlusion_and_modals(
    w: HWND,
    rect: Rect,
    displays: &[Display],
) -> Result<(Vec<Value>, Vec<DesktopSystemModal>)> {
    let collect_modals = !displays.is_empty();
    let display_rects = display_tuples(displays);
    let target = window_id(w);
    let target_disabled = match record(w, 0) {
        Ok(r) => !r.enabled,
        Err(err) if is_abort_fault(&err) => return Err(err),
        Err(_) => false,
    };
    let target_area = (f64::from(rect.width) * f64::from(rect.height)).max(1.0);
    let rx0 = i64::from(rect.x);
    let ry0 = i64::from(rect.y);
    let rx1 = rx0 + i64::from(rect.width);
    let ry1 = ry0 + i64::from(rect.height);

    let mut seen = Vec::new();
    let mut occluding = Vec::new();
    let mut modals = Vec::new();
    let mut sec_cache: HashMap<u32, TargetSecurityFacts> = HashMap::new();
    let mut before_target = true;

    let mut cur =
        unsafe { FindWindowExW(None, None, PCWSTR::null(), PCWSTR::null()) }.unwrap_or_default();
    for z in 0..1024 {
        checkpoint("windows_modal_scan")?;
        if cur.0.is_null() {
            break;
        }
        let is_target = cur == w;
        if is_target && !collect_modals {
            break;
        }
        if !collect_modals && occluding.len() >= 5 {
            break;
        }
        let next = unsafe { FindWindowExW(None, Some(cur), PCWSTR::null(), PCWSTR::null()) }
            .unwrap_or_default();
        // Fast Win32 pre-filter skips invisible/minimized handles before DWM/OpenProcess work.
        if unsafe { IsWindowVisible(cur) }.as_bool() && !unsafe { IsIconic(cur) }.as_bool() {
            let id = window_id(cur);
            let rec = match record(cur, z) {
                Ok(rec) => Some(rec),
                Err(err) if is_abort_fault(&err) => return Err(err),
                Err(_) => None,
            };
            if let Some(rec) = rec
                && rec.visible
                && !rec.minimized
                && rec.cloaked == Some(false)
                && let Some(crect) = rec.dwm_visible_frame.or(rec.rectangle)
                && crect.width > 0
                && crect.height > 0
            {
                let style = unsafe { GetWindowLongPtrW(cur, GWL_STYLE) } as u32;
                let ex_style = unsafe { GetWindowLongPtrW(cur, GWL_EXSTYLE) } as u32;
                if !is_non_blocking_overlay(&rec.class, ex_style) {
                    if collect_modals {
                        let sec = sec_cache
                            .entry(rec.pid)
                            .or_insert_with(|| inspect_target_process(rec.pid));
                        let owner_name = resolved_owner_name(&rec, sec);
                        let affinity = window_display_affinity(cur);
                        let display = resolve_modal_display(crect, &display_rects);
                        if let Some(modal) = classify_desktop_system_modal(&DesktopModalCandidate {
                            window: &rec.window,
                            pid: rec.pid,
                            owner_name,
                            class: &rec.class,
                            title: &rec.title,
                            style,
                            ex_style,
                            display_affinity: affinity,
                            uipi_blocked: sec.uipi_blocked,
                            target_elevated: sec.target_elevated,
                            rectangle: Some(crect),
                            display,
                        }) {
                            modals.push((z, modal));
                        }
                    }
                    if !is_target
                        && id != target
                        && before_target
                        && occluding.len() < 5
                        && !seen.contains(&id)
                    {
                        let owner = unsafe { GetWindow(cur, GW_OWNER) }.unwrap_or_default();
                        let owned_by_target = owner == w;
                        let blocking_owned_dialog = owned_by_target
                            && (target_disabled
                                || matches!(
                                    rec.class.as_str(),
                                    "#32770"
                                        | "TaskDialog"
                                        | "Xaml_WindowedPopupClass"
                                        | "NUIDialog"
                                ));
                        if !owned_by_target || blocking_owned_dialog {
                            let cx0 = i64::from(crect.x);
                            let cy0 = i64::from(crect.y);
                            let cx1 = cx0 + i64::from(crect.width);
                            let cy1 = cy0 + i64::from(crect.height);
                            let ix0 = rx0.max(cx0);
                            let iy0 = ry0.max(cy0);
                            let ix1 = rx1.min(cx1);
                            let iy1 = ry1.min(cy1);
                            if ix1 > ix0 && iy1 > iy0 {
                                seen.push(id);
                                let overlap_area = ((ix1 - ix0) * (iy1 - iy0)) as f64;
                                let overlap_ratio =
                                    (((overlap_area / target_area) * 10_000.0).round() / 10_000.0)
                                        .clamp(0.0, 1.0);
                                let sec = sec_cache
                                    .entry(rec.pid)
                                    .or_insert_with(|| inspect_target_process(rec.pid));
                                occluding.push(build_occlusion_entry(
                                    cur,
                                    &rec,
                                    owned_by_target,
                                    style,
                                    ex_style,
                                    sec,
                                    Some((
                                        [crect.x, crect.y, crect.width as i32, crect.height as i32],
                                        [ix0, iy0, ix1 - ix0, iy1 - iy0],
                                        overlap_ratio,
                                    )),
                                ));
                            }
                        }
                    }
                }
            }
        }
        if is_target {
            before_target = false;
        }
        cur = next;
    }

    for [x, y] in occlusion_probe_points(rect) {
        checkpoint("windows_modal_scan")?;
        if occluding.len() >= 5 {
            break;
        }
        let hit = unsafe {
            WindowFromPoint(POINT {
                x: x.round() as i32,
                y: y.round() as i32,
            })
        };
        if hit.0.is_null() {
            if occluding.is_empty() {
                occluding.push(json!({"window": null, "reason": "null_window_from_point"}));
            }
            continue;
        }
        let root = unsafe { GetAncestor(hit, GA_ROOT) };
        let id = window_id(root);
        if root == w || id == target || seen.contains(&id) {
            continue;
        }
        let owner = unsafe { GetWindow(root, GW_OWNER) }.unwrap_or_default();
        if owner == w && !target_disabled {
            continue;
        }
        let rec = match record(root, 0) {
            Ok(rec) => Some(rec),
            Err(err) if is_abort_fault(&err) => return Err(err),
            Err(_) => None,
        };
        if let Some(rec) = rec {
            let style = unsafe { GetWindowLongPtrW(root, GWL_STYLE) } as u32;
            let ex_style = unsafe { GetWindowLongPtrW(root, GWL_EXSTYLE) } as u32;
            if is_non_blocking_overlay(&rec.class, ex_style) {
                continue;
            }
            seen.push(id);
            let sec = sec_cache
                .entry(rec.pid)
                .or_insert_with(|| inspect_target_process(rec.pid));
            occluding.push(build_occlusion_entry(
                root,
                &rec,
                owner == w,
                style,
                ex_style,
                sec,
                None,
            ));
        } else {
            seen.push(id.clone());
            occluding.push(json!({
                "window": id,
                "interruption_class": "ordinary_app_interruption",
                "popup_subtype": "standard_app_window",
                "requires_human_action": false,
                "recommended_action": "inspect_dismiss_or_reclaim_foreground",
            }));
        }
    }

    Ok((occluding, finalize_desktop_system_modals(modals)))
}
