//! Visible desktop BitBlt plus PrintWindow(PW_RENDERFULLCONTENT) for occluded
//! background windows. Never restores, activates, resizes or injects OS input.
use crate::{
    capture_policy::{crop_bgra_window_to_rgb, is_dpi_virtualized_window, is_mostly_black_rgb},
    desktop::api,
};
use rwi_core::{
    Result, VisualFeedback, VisualFeedbackMode, fault,
    operation::{checkpoint, native_call, resource_release_uncertain},
};
use rwi_imaging::{Raster, Rect, bgra_to_rgb, encode_rgb};
use serde::Serialize;
use std::{ffi::c_void, mem::size_of, time::Instant};
use windows::Win32::{
    Foundation::{GetLastError, HWND, LPARAM, SetLastError, WIN32_ERROR, WPARAM},
    Graphics::Gdi::*,
    Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
    UI::{
        HiDpi::{
            GetAwarenessFromDpiAwarenessContext, GetDpiForMonitor, GetDpiForWindow,
            GetWindowDpiAwarenessContext, MDT_EFFECTIVE_DPI,
        },
        WindowsAndMessaging::{
            GetWindowDisplayAffinity, IsHungAppWindow, SMTO_ABORTIFHUNG, SMTO_BLOCK,
            SendMessageTimeoutW, WM_NULL,
        },
    },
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

/// Return up to 5 unique higher-z windows overlapping `rect` in front-to-back
/// Win32 Z-order (`FindWindowExW` across all ZBID bands + `WindowFromPoint`
/// fallback). Delegates to `desktop::modals` so `observe` can collect both
/// occlusion and cross-monitor `desktop_system_modals` in one walk.
pub(crate) fn occluding_windows(w: HWND, rect: Rect) -> Result<Vec<serde_json::Value>> {
    Ok(crate::desktop::modals::collect_occlusion_and_modals(w, rect, &[])?.0)
}

pub(crate) fn capture_window(
    w: HWND,
    window_rect: Option<Rect>,
    dwm_rect: Option<Rect>,
    clamped_window_rect: Option<Rect>,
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
        dwm_rect,
        clamped_window_rect,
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

fn print_window_skip_reason(w: HWND) -> Result<Option<&'static str>> {
    use crate::window_ready_policy::{
        WIN32_ERROR_ACCESS_DENIED, WIN32_ERROR_INVALID_WINDOW_HANDLE, WIN32_ERROR_TIMEOUT,
        WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS,
    };

    checkpoint("print_window_responsive_probe")?;
    let cap_ms = match rwi_core::operation::dispatch_budget() {
        Ok(rem) => {
            let ms = rem
                .as_millis()
                .min(u128::from(WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS)) as u32;
            if ms == 0 {
                return Err(fault(
                    "lease_expired_during_dispatch",
                    "Dispatch budget expired before PrintWindow responsiveness probe.",
                ));
            }
            ms
        }
        Err(err) if err.code == "dispatch_budget_unavailable" => WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS,
        Err(err) => return Err(err),
    };
    if unsafe { IsHungAppWindow(w) }.as_bool() {
        return Ok(Some("print_window_skipped_window_unresponsive"));
    }
    let mut result = 0usize;
    let (acked, win32_error) = {
        let _call = native_call("print_window_wm_null_probe")?;
        unsafe {
            SetLastError(WIN32_ERROR(0));
        }
        let ack = unsafe {
            SendMessageTimeoutW(
                w,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                cap_ms,
                Some(&mut result),
            )
        };
        let ok = ack.0 != 0;
        let err = (!ok).then(|| unsafe { GetLastError().0 });
        (ok, err)
    };
    checkpoint("print_window_responsive_probe_done")?;
    if acked {
        return Ok(None);
    }
    let reason = match win32_error {
        Some(WIN32_ERROR_ACCESS_DENIED) => "print_window_skipped_uipi_access_denied",
        Some(WIN32_ERROR_INVALID_WINDOW_HANDLE) => "print_window_skipped_invalid_window",
        None | Some(0) | Some(WIN32_ERROR_TIMEOUT) => "print_window_skipped_window_unresponsive",
        Some(_) => "print_window_skipped_probe_failed",
    };
    Ok(Some(reason))
}

pub(crate) fn capture_window_rgb(
    w: HWND,
    window_rect: Option<Rect>,
    dwm_rect: Option<Rect>,
    clamped_window_rect: Option<Rect>,
    crop_rect: Rect,
    occluded: bool,
    mode: VisualFeedbackMode,
) -> Result<RawCapture> {
    if occluded && let Some(win_rect) = window_rect {
        let dpi_virtualized = dpi_virtualized_window(w);
        let pw_attempt = if dpi_virtualized {
            Err("print_window_skipped_dpi_virtualized".to_owned())
        } else if let Some(skip_reason) = print_window_skip_reason(w)? {
            Err(skip_reason.to_owned())
        } else {
            print_window_rgb(w, win_rect, crop_rect, mode)
        };
        match pw_attempt {
            Ok(raw) => return Ok(raw),
            Err(pw_reason) => {
                match crate::capture_wgc::capture_hwnd_rgb(
                    w,
                    win_rect,
                    dwm_rect,
                    clamped_window_rect,
                    crop_rect,
                    dpi_virtualized,
                    mode,
                    &pw_reason,
                ) {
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
