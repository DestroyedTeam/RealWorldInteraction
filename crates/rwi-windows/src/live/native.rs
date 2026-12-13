//! Windows native Live capture source and non-activating Win32 preview panel.
use super::{
    CapturedPreview, NoopPresenter, PanelPresenter, PreviewDisplay, Result, Session, SourceCapture,
};
use crate::{
    WindowRecord, capture,
    desktop::{self, DpiScope, hwnd, window_id},
    input,
};
use rwi_core::{
    Identity, LiveOptions, VisualCapture, VisualFeedbackMode, VisualRect, fault,
    lifecycle::WindowIdentity,
    operation::{CleanupAudit, checkpoint},
};
use serde_json::{Value, json};
use std::{mem::size_of, sync::Arc, time::Instant};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{
            Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, HALFTONE, ReleaseDC,
                SRCCOPY, SetBrushOrgEx, SetStretchBltMode, StretchDIBits, ValidateRect,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
            DispatchMessageW, HWND_TOPMOST, MA_NOACTIVATE, MSG, PM_REMOVE, PeekMessageW,
            RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetWindowDisplayAffinity,
            SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, WDA_EXCLUDEFROMCAPTURE,
            WM_ERASEBKGND, WM_MOUSEACTIVATE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

const LIVE_PANEL_CLASS: PCWSTR = w!("RWI.LivePanel.v1");

pub(crate) fn enumerate_preview_displays() -> Result<Vec<PreviewDisplay>> {
    let _dpi = DpiScope::enter()?;
    let displays = desktop::displays()?;
    Ok(displays
        .into_iter()
        .map(|d| PreviewDisplay {
            id: d.id,
            device: d.device,
            primary: d.primary,
            built_in: d.built_in,
            uuid: None,
            bounds: [
                f64::from(d.physical_rect.x),
                f64::from(d.physical_rect.y),
                f64::from(d.physical_rect.width),
                f64::from(d.physical_rect.height),
            ],
        })
        .collect())
}

pub(crate) fn preview_display(options: &LiveOptions) -> Result<Option<PreviewDisplay>> {
    options.validate()?;
    if options.host_image_only {
        return Ok(None);
    }
    let d = if let Some(wanted) = options.display.as_ref() {
        let mut matches = enumerate_preview_displays()?
            .into_iter()
            .filter(|d| wanted.matches(d.built_in, d.id, d.uuid.as_deref()))
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            return Err(fault(
                "live_display_ambiguous",
                "Select one current preview display by built_in or 1-based id.",
            ));
        }
        matches.remove(0)
    } else if options.companion {
        let all = enumerate_preview_displays()?;
        let usable = |d: &&PreviewDisplay| d.bounds[2] >= 300.0 && d.bounds[3] >= 300.0;
        all.iter()
            .find(|d| usable(d) && d.primary)
            .or_else(|| all.iter().find(usable))
            .cloned()
            .ok_or_else(|| {
                fault(
                    "live_display_missing",
                    "No usable active display (>=300px) is available for companion Live.",
                )
            })?
    } else {
        return Err(fault(
            "live_display_missing",
            "Native previews need one explicit display.",
        ));
    };
    if d.bounds[2] < 300.0 || d.bounds[3] < 300.0 {
        return Err(fault(
            "live_display_too_small",
            "The allocated preview display must fit a 300-pixel panel.",
        ));
    }
    Ok(Some(d))
}

#[derive(Clone)]
pub(crate) struct WindowsLiveSource {
    pub identity: Identity,
    pub primary: WindowRecord,
    pub additional: Vec<WindowRecord>,
}

impl SourceCapture for WindowsLiveSource {
    fn pid(&self) -> u32 {
        self.primary.pid
    }
    fn window_id(&self) -> &str {
        &self.primary.window
    }

    fn check_display(&self, display: Option<&PreviewDisplay>) -> Result<()> {
        if let Some(wanted) = display {
            let current = enumerate_preview_displays()?;
            if !current.contains(wanted) {
                return Err(fault(
                    "live_display_changed",
                    "Preview display topology changed; restart with a fresh display selection.",
                ));
            }
        }
        Ok(())
    }

    fn capture(&self, max_edge: u32) -> Result<CapturedPreview> {
        checkpoint("windows_live_capture_begin")?;
        let cleanup = CleanupAudit::begin();
        let dpi = DpiScope::enter()?;
        if desktop::identity()? != self.identity {
            return Err(fault(
                "session_mismatch",
                "Live preview must stay in its allocated host/session/seat/desktop.",
            ));
        }
        let displays = desktop::displays()?;
        let before = verify_live_window(&self.primary)?;
        let raw_rect = crate::visual_policy::rectangle(&before)?;
        let target_hwnd = hwnd(&before.window)?;
        let before_maximized = desktop::is_window_maximized(target_hwnd);
        let display_rects: Vec<_> = displays.iter().map(|d| d.physical_rect).collect();
        let (_, rect) = crate::capture_policy::resolve_single_monitor_capture_rect(
            raw_rect,
            before_maximized,
            &display_rects,
        )
        .ok_or_else(|| {
            fault(
                "capture_spanning_or_offscreen_unavailable",
                "The selected visible rectangle must fit one physical monitor.",
            )
        })?;
        let occluding = capture::occluding_windows(target_hwnd, rect)?;
        let occluded = !occluding.is_empty();
        let raw = capture::capture_window_rgb(
            target_hwnd,
            before.rectangle,
            before.dwm_visible_frame,
            Some(rect),
            rect,
            occluded,
            VisualFeedbackMode::Exclude,
        )?;
        let mut extra_meta = Vec::new();
        for extra in &self.additional {
            let ex_before = verify_live_window(extra)?;
            let ex_rect = crate::visual_policy::rectangle(&ex_before)?;
            extra_meta.push(json!({
                "window": ex_before.window,
                "pid": ex_before.pid,
                "title": ex_before.title,
                "size": [ex_rect.width, ex_rect.height],
            }));
        }
        let captured_unix_ms = input::now_ms();
        checkpoint("windows_live_post_copy")?;
        let after = verify_live_window(&self.primary)?;
        let after_displays = desktop::displays()?;
        crate::visual_policy::unchanged(&before, &after)?;
        if before_maximized != desktop::is_window_maximized(target_hwnd) {
            return Err(fault(
                "visual_window_changed",
                "Window maximize state changed during Live capture; discard frame.",
            ));
        }
        if serde_json::to_value(&displays).ok() != serde_json::to_value(&after_displays).ok() {
            return Err(fault(
                "visual_display_changed",
                "Display geometry/mode changed during Live capture; discard frame.",
            ));
        }
        drop(dpi);
        if cleanup.uncertain() {
            return Err(fault(
                "native_resource_release_uncertain",
                "Native Live capture/DPI resources did not report clean release.",
            ));
        }
        let resize_start = Instant::now();
        let src_rect_f = [
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.width),
            f64::from(rect.height),
        ];
        let panel_edge = super::hud::panel_resize_edge(raw.raster.size);
        let panel_rgb =
            rwi_imaging::resize_visual_rgb(raw.raster.size, &raw.raster.rgb, panel_edge)?;
        let app_icon = crate::app_icon::app_icon_for_window(target_hwnd.0 as isize, before.pid);
        if let Some(ref icon) = app_icon {
            rwi_pointer::live_hud::register_app_icon(
                &before.window,
                before.pid,
                icon.badge.clone(),
            );
        }
        let (clean_visual_rgb, image_size) =
            rwi_imaging::resize_visual_rgb(raw.raster.size, &raw.raster.rgb, max_edge)?;
        let decorated_visual = super::hud::decorate_panel_rgb(
            &clean_visual_rgb,
            image_size,
            &before.window,
            before.pid,
            src_rect_f,
            None,
        );
        let (png, image_size) =
            rwi_imaging::encode_visual_rgb(image_size, &decorated_visual, max_edge)?;
        let sx = f64::from(rect.width) / f64::from(image_size[0]);
        let sy = f64::from(rect.height) / f64::from(image_size[1]);
        let process_created = before.process_created.ok_or_else(|| {
            fault(
                "visual_native_identity_unavailable",
                "Exact process birth time is unavailable.",
            )
        })?;
        let native_epoch = before.native_epoch.clone().ok_or_else(|| {
            fault(
                "visual_native_identity_unavailable",
                "Exact native window epoch is unavailable.",
            )
        })?;
        let visual = VisualCapture {
            identity: self.identity.clone(),
            window: WindowIdentity {
                window: before.window.clone(),
                pid: before.pid,
                process_created,
                native_epoch,
            },
            source_rect: VisualRect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            },
            source_pixel_size: [rect.width, rect.height],
            image_size,
            visual_to_desktop: [
                sx,
                0.0,
                0.0,
                sy,
                f64::from(rect.x) + (sx - 1.0) / 2.0,
                f64::from(rect.y) + (sy - 1.0) / 2.0,
            ],
            captured_unix_ms,
            assurance: "native-attested-live".into(),
            atomicity: "bounded pre/post identity and geometry checks; read-only Live capture"
                .into(),
            normalization:
                "top-down BGRA -> RGB -> optional area-weighted RGB8 downsample -> SDR RGB PNG"
                    .into(),
            feedback: raw.feedback,
            details: json!({
                "title": before.title,
                "window_occluded": occluded,
                "occluding_windows": occluding,
                "capture_backend": raw.backend,
                "print_window_fallback_reason": raw.print_window_fallback_reason,
                "capture_timing": raw.timing,
                "resize_and_encode_ms": resize_start.elapsed().as_secs_f64() * 1000.0,
                "additional_sources": extra_meta,
                "app_icon": app_icon.as_ref().map(|ic| ic.metadata_json()),
            }),
            png,
        };
        Ok(CapturedPreview {
            visual,
            panel_rgb: panel_rgb.0,
            panel_size: panel_rgb.1,
            clean_visual_rgb: Some(clean_visual_rgb),
        })
    }
}

fn verify_live_window(expected: &WindowRecord) -> Result<WindowRecord> {
    let actual = desktop::record(hwnd(&expected.window)?, 0).map_err(|_| {
        fault(
            "window_missing",
            "Bound Live window is no longer present in the native session.",
        )
    })?;
    if expected.key().is_none()
        || expected.key() != actual.key()
        || expected.native_epoch.is_none()
        || expected.native_epoch != actual.native_epoch
    {
        return Err(fault(
            "window_epoch_changed",
            "Live capture requires the exact bound HWND/PID/process birth/epoch.",
        ));
    }
    if !actual.visible || actual.minimized || actual.cloaked != Some(false) {
        return Err(fault(
            "window_not_visible",
            "Bound Live window is hidden, minimized or cloaked.",
        ));
    }
    Ok(actual)
}

pub(crate) fn start_session(source: WindowsLiveSource, options: LiveOptions) -> Result<Session> {
    let display = preview_display(&options)?;
    let presenter: Box<dyn PanelPresenter> = if options.host_image_only {
        Box::new(NoopPresenter)
    } else {
        Box::new(Win32PanelPresenter::default())
    };
    Session::start_with(Arc::new(source), options, display, presenter)
}

#[derive(Default)]
struct Win32PanelPresenter {
    hwnd: Option<HWND>,
    class_registered: bool,
    last_size: Option<[u32; 2]>,
}
// HWND is exclusively created, pumped, painted and destroyed on the single `rwi-win-live-{id}` worker thread.
unsafe impl Send for Win32PanelPresenter {}

impl Drop for Win32PanelPresenter {
    fn drop(&mut self) {
        self.shutdown();
    }
}

unsafe extern "system" fn live_panel_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

impl Win32PanelPresenter {
    fn pump_messages() {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn ensure_window(
        &mut self,
        display: &PreviewDisplay,
        size: [u32; 2],
        label: &str,
    ) -> std::result::Result<HWND, Value> {
        let _dpi =
            DpiScope::enter().map_err(|e| json!({"code": e.code, "message": e.next_step}))?;
        let [panel_w, panel_h] = super::hud::panel_window_size(size);
        let x = (display.bounds[0] + display.bounds[2] - f64::from(panel_w) - 24.0).round() as i32;
        let y = (display.bounds[1] + 24.0).round() as i32;

        if let Some(h) = self.hwnd {
            let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let _ = SetWindowTextW(h, PCWSTR(wide.as_ptr()));
                let _ = SetWindowPos(
                    h,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    panel_w,
                    panel_h,
                    SWP_NOACTIVATE,
                );
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            }
            return Ok(h);
        }

        let module = unsafe { GetModuleHandleW(None) }
            .map_err(|e| json!({"code": "live_module_unavailable", "os": e.code().0}))?;
        if !self.class_registered {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(live_panel_wndproc),
                hInstance: module.into(),
                lpszClassName: LIVE_PANEL_CLASS,
                ..Default::default()
            };
            let _ = unsafe { RegisterClassW(&wc) };
            self.class_registered = true;
        }
        let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
        let h = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                LIVE_PANEL_CLASS,
                PCWSTR(wide.as_ptr()),
                WS_POPUP,
                x,
                y,
                panel_w,
                panel_h,
                None,
                None,
                Some(module.into()),
                None,
            )
        }
        .map_err(|e| json!({"code": "live_panel_create_failed", "os": e.code().0}))?;
        unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                h,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                std::ptr::from_ref(&corner).cast(),
                size_of_val(&corner) as u32,
            );
            let _ = SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        self.hwnd = Some(h);
        Ok(h)
    }

    fn blit_rgb(hwnd: HWND, rgb: &[u8], size: [u32; 2]) {
        let [w, h] = size;
        let pixel_count = (w * h) as usize;
        if rgb.len() < pixel_count * 3 {
            return;
        }
        let mut bgrx = vec![0u8; pixel_count * 4];
        for i in 0..pixel_count {
            bgrx[i * 4] = rgb[i * 3 + 2];
            bgrx[i * 4 + 1] = rgb[i * 3 + 1];
            bgrx[i * 4 + 2] = rgb[i * 3];
            bgrx[i * 4 + 3] = 255;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let [dst_w, dst_h] = super::hud::panel_window_size(size);
        unsafe {
            let dc = GetDC(Some(hwnd));
            if !dc.0.is_null() {
                let _ = SetStretchBltMode(dc, HALFTONE);
                let _ = SetBrushOrgEx(dc, 0, 0, None);
                let _ = StretchDIBits(
                    dc,
                    0,
                    0,
                    dst_w,
                    dst_h,
                    0,
                    0,
                    w as i32,
                    h as i32,
                    Some(bgrx.as_ptr().cast()),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                let _ = ReleaseDC(Some(hwnd), dc);
                let _ = ValidateRect(Some(hwnd), None);
            }
        }
    }
}

impl PanelPresenter for Win32PanelPresenter {
    fn sync(
        &mut self,
        want_window: bool,
        frame: Option<(&[u8], [u32; 2])>,
        label: &str,
        display: Option<&PreviewDisplay>,
    ) -> std::result::Result<(bool, bool, Option<String>), Value> {
        Self::pump_messages();
        if !want_window {
            if let Some(h) = self.hwnd {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                }
            }
            Self::pump_messages();
            return Ok((false, false, self.hwnd.map(window_id)));
        }
        let Some(disp) = display else {
            return Err(json!({"code": "live_display_missing"}));
        };
        let target_size = frame
            .map(|(_, s)| s)
            .or(self.last_size)
            .unwrap_or([280, 180]);
        let h = self.ensure_window(disp, target_size, label)?;
        let has_img = if let Some((rgb, sz)) = frame {
            self.last_size = Some(sz);
            Self::blit_rgb(h, rgb, sz);
            true
        } else {
            false
        };
        Self::pump_messages();
        Ok((true, has_img, Some(window_id(h))))
    }

    fn shutdown(&mut self) {
        self.last_size = None;
        if let Some(h) = self.hwnd.take() {
            unsafe {
                let _ = ShowWindow(h, SW_HIDE);
                let _ = DestroyWindow(h);
            }
            Self::pump_messages();
        }
    }
}
