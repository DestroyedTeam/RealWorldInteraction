//! Visible desktop BitBlt plus PrintWindow(PW_RENDERFULLCONTENT) for occluded
//! background windows. Never restores, activates, resizes or injects OS input.
use crate::{
    capture_policy::{
        crop_bgra_window_to_rgb, is_dpi_virtualized_window, is_mostly_black_rgb,
        occlusion_probe_points,
    },
    desktop::{api, window_id},
    popup_policy::{
        PopupStyleFacts, WS_EX_TOOLWINDOW_MASK, WS_EX_TOPMOST_MASK, WS_POPUP_MASK,
        classify_interruption, display_affinity_label, is_non_blocking_overlay,
    },
};
use rwi_core::{
    Result, VisualFeedback, VisualFeedbackMode, fault,
    operation::{checkpoint, native_call, resource_release_uncertain},
};
use rwi_imaging::{Raster, Rect, bgra_to_rgb, encode_rgb};
use serde::Serialize;
use std::{ffi::c_void, mem::size_of, time::Instant};
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        Graphics::Gdi::*,
        Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
        UI::{
            HiDpi::{
                GetAwarenessFromDpiAwarenessContext, GetDpiForMonitor, GetDpiForWindow,
                GetWindowDpiAwarenessContext, MDT_EFFECTIVE_DPI,
            },
            WindowsAndMessaging::{
                FindWindowExW, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetWindow,
                GetWindowDisplayAffinity, GetWindowLongPtrW, WindowFromPoint,
            },
        },
    },
    core::PCWSTR,
};

const PW_RENDERFULLCONTENT_FLAG: u32 = 2;

struct Surface {
    desktop: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.0.is_null() {
                let restored = SelectObject(self.memory, self.previous);
                if restored.0.is_null() || restored.0 as isize == -1 {
                    resource_release_uncertain();
                }
            }
            if !self.bitmap.0.is_null() && !DeleteObject(HGDIOBJ(self.bitmap.0)).as_bool() {
                resource_release_uncertain();
            }
            if !self.memory.0.is_null() && !DeleteDC(self.memory).as_bool() {
                resource_release_uncertain();
            }
            if !self.desktop.0.is_null() && ReleaseDC(None, self.desktop) == 0 {
                resource_release_uncertain();
            }
        }
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Timing {
    pub feedback_suspend_ms: f64,
    pub capture_ms: f64,
    pub conversion_ms: f64,
    pub encoding_ms: f64,
    pub raw_bytes: usize,
    pub png_bytes: usize,
}
pub(crate) struct RawCapture {
    pub raster: Raster,
    pub timing: Timing,
    pub feedback: VisualFeedback,
    pub backend: &'static str,
    pub print_window_fallback_reason: Option<String>,
}

/// Read-only `GetWindowDisplayAffinity` probe (`WDA_NONE`, `WDA_MONITOR`, or
/// `WDA_EXCLUDEFROMCAPTURE`). Returns `0` (`WDA_NONE`) when unavailable.
pub(crate) fn window_display_affinity(w: HWND) -> u32 {
    let mut affinity = 0u32;
    if unsafe { GetWindowDisplayAffinity(w, &mut affinity) }.is_ok() {
        affinity
    } else {
        0
    }
}

fn build_occlusion_entry(
    cur: HWND,
    rec: &crate::WindowRecord,
    owned_by_target: bool,
    style: u32,
    ex_style: u32,
    bounds: Option<([i32; 4], [i64; 4], f64)>,
) -> serde_json::Value {
    let sec = crate::desktop::integrity::inspect_target_process(rec.pid);
    let affinity = window_display_affinity(cur);
    let classif = classify_interruption(&PopupStyleFacts {
        class: &rec.class,
        title: &rec.title,
        process_name: sec.process_name.as_deref(),
        style,
        ex_style,
        display_affinity: affinity,
        uipi_blocked: sec.uipi_blocked,
        target_elevated: sec.target_elevated,
        owned_by_target,
    });
    let mut obj = serde_json::json!({
        "window": rec.window,
        "pid": rec.pid,
        "process_name": sec.process_name,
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
        map.insert("bounds".into(), serde_json::json!(b));
        map.insert("overlap_bounds".into(), serde_json::json!(ob));
        map.insert("overlap_ratio".into(), serde_json::json!(ratio));
    }
    obj
}

/// Return up to 5 unique higher-z windows overlapping `rect` in front-to-back
/// Win32 Z-order (`FindWindowExW` across all ZBID bands + `WindowFromPoint`
/// fallback), classifying OS dialogs, third-party ad/app popups, elevated UIPI
/// modals, and capture-protected surfaces while skipping click-through/IME HUDs.
pub(crate) fn occluding_windows(w: HWND, rect: Rect) -> Vec<serde_json::Value> {
    let target = window_id(w);
    let target_disabled = crate::desktop::record(w, 0).is_ok_and(|r| !r.enabled);
    let target_area = (f64::from(rect.width) * f64::from(rect.height)).max(1.0);
    let rx0 = i64::from(rect.x);
    let ry0 = i64::from(rect.y);
    let rx1 = rx0 + i64::from(rect.width);
    let ry1 = ry0 + i64::from(rect.height);
    let mut seen = Vec::new();
    let mut out = Vec::new();

    let mut cur =
        unsafe { FindWindowExW(None, None, PCWSTR::null(), PCWSTR::null()) }.unwrap_or_default();
    for z in 0..512 {
        if cur.0.is_null() || cur == w || out.len() >= 5 {
            break;
        }
        let next = unsafe { FindWindowExW(None, Some(cur), PCWSTR::null(), PCWSTR::null()) }
            .unwrap_or_default();
        let id = window_id(cur);
        if id != target
            && !seen.contains(&id)
            && let Ok(rec) = crate::desktop::record(cur, z)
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
                let owner = unsafe { GetWindow(cur, GW_OWNER) }.unwrap_or_default();
                let owned_by_target = owner == w;
                let blocking_owned_dialog = owned_by_target
                    && (target_disabled
                        || matches!(
                            rec.class.as_str(),
                            "#32770" | "TaskDialog" | "Xaml_WindowedPopupClass" | "NUIDialog"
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
                        let overlap_ratio = (((overlap_area / target_area) * 10_000.0).round()
                            / 10_000.0)
                            .clamp(0.0, 1.0);
                        out.push(build_occlusion_entry(
                            cur,
                            &rec,
                            owned_by_target,
                            style,
                            ex_style,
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
        cur = next;
    }

    for [x, y] in occlusion_probe_points(rect) {
        if out.len() >= 5 {
            break;
        }
        let hit = unsafe {
            WindowFromPoint(POINT {
                x: x.round() as i32,
                y: y.round() as i32,
            })
        };
        if hit.0.is_null() {
            if out.is_empty() {
                out.push(serde_json::json!({"window": null, "reason": "null_window_from_point"}));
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
        if let Ok(rec) = crate::desktop::record(root, 0) {
            let style = unsafe { GetWindowLongPtrW(root, GWL_STYLE) } as u32;
            let ex_style = unsafe { GetWindowLongPtrW(root, GWL_EXSTYLE) } as u32;
            if is_non_blocking_overlay(&rec.class, ex_style) {
                continue;
            }
            seen.push(id);
            out.push(build_occlusion_entry(
                root,
                &rec,
                owner == w,
                style,
                ex_style,
                None,
            ));
        } else {
            seen.push(id.clone());
            out.push(serde_json::json!({
                "window": id,
                "interruption_class": "ordinary_app_interruption",
                "popup_subtype": "standard_app_window",
                "requires_human_action": false,
                "recommended_action": "inspect_dismiss_or_reclaim_foreground",
            }));
        }
    }
    out
}

pub(crate) fn capture_window(
    w: HWND,
    window_rect: Option<Rect>,
    crop_rect: Rect,
    occluded: bool,
) -> Result<(Vec<u8>, Timing, &'static str, Option<String>)> {
    let RawCapture {
        raster,
        mut timing,
        backend,
        print_window_fallback_reason,
        ..
    } = capture_window_rgb(
        w,
        window_rect,
        crop_rect,
        occluded,
        VisualFeedbackMode::Exclude,
    )?;
    let encode = Instant::now();
    let png = encode_rgb(raster.size, &raster.rgb)?;
    timing.encoding_ms = encode.elapsed().as_secs_f64() * 1000.;
    timing.png_bytes = png.len();
    Ok((png, timing, backend, print_window_fallback_reason))
}

fn dpi_virtualized_window(w: HWND) -> bool {
    let awareness = unsafe { GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(w)) };
    let win_dpi = unsafe { GetDpiForWindow(w) };
    let mon = unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) };
    let (mut mx, mut my) = (0u32, 0u32);
    let mon_dpi = if unsafe { GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut mx, &mut my) }.is_ok() {
        mx
    } else {
        0
    };
    is_dpi_virtualized_window(awareness.0, win_dpi, mon_dpi)
}

pub(crate) fn capture_window_rgb(
    w: HWND,
    window_rect: Option<Rect>,
    crop_rect: Rect,
    occluded: bool,
    mode: VisualFeedbackMode,
) -> Result<RawCapture> {
    if occluded && let Some(win_rect) = window_rect {
        let pw_attempt = if dpi_virtualized_window(w) {
            Err("print_window_skipped_dpi_virtualized".to_owned())
        } else {
            print_window_rgb(w, win_rect, crop_rect, mode)
        };
        match pw_attempt {
            Ok(raw) => return Ok(raw),
            Err(pw_reason) => {
                match crate::capture_wgc::capture_hwnd_rgb(w, win_rect, crop_rect, mode, &pw_reason)
                {
                    Ok(wgc_raw) => return Ok(wgc_raw),
                    Err(combined_reason) => {
                        let mut fallback = capture_rgb(crop_rect, mode)?;
                        fallback.backend = "gdi_desktop_bitblt_occluded_fallback";
                        fallback.print_window_fallback_reason = Some(combined_reason);
                        return Ok(fallback);
                    }
                }
            }
        }
    }
    capture_rgb(crop_rect, mode)
}

fn print_window_rgb(
    w: HWND,
    win_rect: Rect,
    crop_rect: Rect,
    mode: VisualFeedbackMode,
) -> std::result::Result<RawCapture, String> {
    let win_rect = win_rect.checked().map_err(|e| e.code)?;
    let crop_rect = crop_rect.checked().map_err(|e| e.code)?;
    if !win_rect.contains(crop_rect) {
        return Err("print_window_crop_out_of_bounds".into());
    }
    let start = Instant::now();
    let before_copy = crate::pointer_feedback::capture_status();
    let _call = native_call("Win32_PrintWindow").map_err(|e| e.code)?;
    let mut surface = Surface {
        desktop: unsafe { GetDC(None) },
        memory: HDC::default(),
        bitmap: HBITMAP::default(),
        previous: HGDIOBJ::default(),
    };
    if surface.desktop.0.is_null() {
        return Err("capture_dc_unavailable".into());
    }
    surface.memory = unsafe { CreateCompatibleDC(Some(surface.desktop)) };
    if surface.memory.0.is_null() {
        return Err("capture_dc_unavailable".into());
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: win_rect.width as i32,
            biHeight: -(win_rect.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    surface.bitmap = unsafe {
        CreateDIBSection(
            Some(surface.desktop),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )
    }
    .map_err(|_| "print_window_dib_failed".to_owned())?;
    if bits.is_null() {
        return Err("print_window_dib_null".into());
    }
    surface.previous = unsafe { SelectObject(surface.memory, HGDIOBJ(surface.bitmap.0)) };
    if surface.previous.0.is_null() || surface.previous.0 as isize == -1 {
        surface.previous = HGDIOBJ::default();
        return Err("print_window_select_failed".into());
    }
    let ok = unsafe {
        PrintWindow(
            w,
            surface.memory,
            PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT_FLAG),
        )
    }
    .as_bool();
    if !ok || !unsafe { GdiFlush() }.as_bool() {
        return Err("print_window_returned_false".into());
    }
    let capture_ms = start.elapsed().as_secs_f64() * 1000.;
    drop(_call);
    checkpoint("print_window_returned").map_err(|e| e.code)?;
    let convert = Instant::now();
    let n = win_rect.width as usize * win_rect.height as usize * 4;
    let raw = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), n) };
    let rgb = crop_bgra_window_to_rgb(win_rect, crop_rect, raw).map_err(|e| e.code)?;
    drop(surface);
    if is_mostly_black_rgb([crop_rect.width, crop_rect.height], &rgb) {
        return Err("print_window_mostly_black_surface".into());
    }
    let conversion_ms = convert.elapsed().as_secs_f64() * 1000.;
    let after_copy = crate::pointer_feedback::capture_status();
    let feedback = VisualFeedback {
        requested: mode,
        suspension_ticket: None,
        exclusion: "window_surface_print_window_excludes_desktop_overlay".into(),
        before_copy,
        after_copy: after_copy.clone(),
        after_release: after_copy,
    };
    let timing = Timing {
        feedback_suspend_ms: 0.0,
        capture_ms,
        conversion_ms,
        encoding_ms: 0.0,
        raw_bytes: crop_rect.width as usize * crop_rect.height as usize * 4,
        png_bytes: 0,
    };
    Ok(RawCapture {
        raster: Raster {
            size: [crop_rect.width, crop_rect.height],
            rgb,
        },
        timing,
        feedback,
        backend: "win32_print_window_render_full_content",
        print_window_fallback_reason: None,
    })
}
pub(crate) fn capture_rgb(r: Rect, mode: VisualFeedbackMode) -> Result<RawCapture> {
    let r = r.checked()?;
    let start = Instant::now();
    let feedback_capture = match mode {
        VisualFeedbackMode::Exclude => Some(crate::pointer_feedback::suspend_capture()?),
        VisualFeedbackMode::Include => None,
    };
    let feedback_suspend_ms = start.elapsed().as_secs_f64() * 1000.;
    let before_copy = feedback_capture
        .as_ref()
        .map_or_else(crate::pointer_feedback::capture_status, |g| g.evidence());
    let ticket = feedback_capture.as_ref().map(|g| g.ticket);
    let _call = native_call("GDI_capture")?;
    let mut surface = Surface {
        desktop: unsafe { GetDC(None) },
        memory: HDC::default(),
        bitmap: HBITMAP::default(),
        previous: HGDIOBJ::default(),
    };
    if surface.desktop.0.is_null() {
        return Err(fault(
            "capture_dc_unavailable",
            "GetDC for the allocated interactive desktop failed.",
        ));
    }
    surface.memory = unsafe { CreateCompatibleDC(Some(surface.desktop)) };
    if surface.memory.0.is_null() {
        return Err(fault(
            "capture_dc_unavailable",
            "CreateCompatibleDC failed.",
        ));
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: r.width as i32,
            biHeight: -(r.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    surface.bitmap = api("capture_bitmap_failed", unsafe {
        CreateDIBSection(
            Some(surface.desktop),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )
    })?;
    if bits.is_null() {
        return Err(fault(
            "capture_bitmap_failed",
            "CreateDIBSection returned no raster memory.",
        ));
    }
    surface.previous = unsafe { SelectObject(surface.memory, HGDIOBJ(surface.bitmap.0)) };
    if surface.previous.0.is_null() || surface.previous.0 as isize == -1 {
        surface.previous = HGDIOBJ::default();
        return Err(fault(
            "capture_bitmap_selection_failed",
            "SelectObject failed; no image was captured.",
        ));
    }
    api("native_capture_failed", unsafe {
        BitBlt(
            surface.memory,
            0,
            0,
            r.width as i32,
            r.height as i32,
            Some(surface.desktop),
            r.x,
            r.y,
            SRCCOPY | CAPTUREBLT,
        )
    })?;
    if !unsafe { GdiFlush() }.as_bool() {
        return Err(fault(
            "capture_flush_failed",
            "GDI raster synchronization failed.",
        ));
    }
    if let Some(guard) = &feedback_capture {
        guard.ensure_hidden()?;
    }
    let after_copy = crate::pointer_feedback::capture_status();
    // The DIB has its own copy now. The real screen may resume the bounded hint,
    // but feedback pixels can never enter this grounding image/content hash.
    drop(feedback_capture);
    let feedback = VisualFeedback {
        requested: mode,
        suspension_ticket: ticket,
        exclusion: if mode == VisualFeedbackMode::Include {
            "not_requested; marker presence not guaranteed"
        } else if after_copy["presenter"] == "not_started" || after_copy["presenter"] == "stopped" {
            "presenter_not_running; startup remained suspended"
        } else {
            "acknowledged_hidden_for_this_ticket"
        }
        .into(),
        before_copy,
        after_copy,
        after_release: crate::pointer_feedback::capture_status(),
    };
    let capture_ms = start.elapsed().as_secs_f64() * 1000.;
    drop(_call);
    checkpoint("capture_returned")?;
    let convert = Instant::now();
    let n = r.width as usize * r.height as usize * 4;
    let raw = unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), n) };
    let rgb = bgra_to_rgb([r.width, r.height], r.width as usize * 4, raw)?;
    let conversion_ms = convert.elapsed().as_secs_f64() * 1000.;
    drop(surface);
    let timing = Timing {
        feedback_suspend_ms,
        capture_ms,
        conversion_ms,
        encoding_ms: 0.,
        raw_bytes: n,
        png_bytes: 0,
    };
    Ok(RawCapture {
        raster: Raster {
            size: [r.width, r.height],
            rgb,
        },
        timing,
        feedback,
        backend: "gdi_desktop_bitblt",
        print_window_fallback_reason: None,
    })
}
