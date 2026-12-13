//! Windows.Graphics.Capture (WGC) D3D11 window-surface fallback for occluded
//! DirectComposition / WinUI / UWP / swapchain windows where PrintWindow fails
//! or returns an unrendered black surface. Read-only; never activates or moves.
use crate::{
    capture::{RawCapture, Timing},
    capture_policy::crop_bgra_window_to_rgb,
};
use rwi_core::{
    VisualFeedback, VisualFeedbackMode,
    operation::{checkpoint, native_call},
};
use rwi_imaging::{Raster, Rect, bgra_to_rgb};
use std::time::{Duration, Instant};
use windows::{
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct3D::{
                D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
                D3D_FEATURE_LEVEL_11_0,
            },
            Direct3D11::{
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
                ID3D11Texture2D,
            },
            Dxgi::IDXGIDevice,
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
        UI::WindowsAndMessaging::IsIconic,
    },
    core::Interface,
};

const RPC_E_CHANGED_MODE_HR: i32 = -2_147_417_850; // 0x80010106

struct WinRtScope {
    uninit: bool,
}
impl WinRtScope {
    fn enter() -> std::result::Result<Self, String> {
        match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Ok(()) => Ok(Self { uninit: true }),
            Err(e) if e.code().0 == RPC_E_CHANGED_MODE_HR => Ok(Self { uninit: false }),
            Err(_) => Err("wgc_winrt_init_failed".into()),
        }
    }
}
impl Drop for WinRtScope {
    fn drop(&mut self) {
        if self.uninit {
            unsafe {
                RoUninitialize();
            }
        }
    }
}

struct SessionGuard {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
}
impl Drop for SessionGuard {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

pub(crate) fn capture_hwnd_rgb(
    w: HWND,
    win_rect: Rect,
    dwm_rect: Option<Rect>,
    crop_rect: Rect,
    mode: VisualFeedbackMode,
    prior_reason: &str,
) -> std::result::Result<RawCapture, String> {
    let win_rect = win_rect.checked().map_err(|e| e.code)?;
    let dwm_rect = dwm_rect.and_then(|r| r.checked().ok());
    let crop_rect = crop_rect.checked().map_err(|e| e.code)?;
    if !win_rect.contains(crop_rect) && !dwm_rect.is_some_and(|d| d.contains(crop_rect)) {
        return Err(format!("{prior_reason}; wgc_crop_out_of_bounds"));
    }
    if unsafe { IsIconic(w) }.as_bool() {
        return Err(format!("{prior_reason}; wgc_minimized_window"));
    }
    match capture_with_driver(
        w,
        win_rect,
        dwm_rect,
        crop_rect,
        mode,
        D3D_DRIVER_TYPE_HARDWARE,
        "windows_graphics_capture_d3d11",
        prior_reason,
    ) {
        Ok(mut raw) => {
            raw.print_window_fallback_reason = Some(prior_reason.to_owned());
            Ok(raw)
        }
        Err(hw_err) => {
            let mut raw = capture_with_driver(
                w,
                win_rect,
                dwm_rect,
                crop_rect,
                mode,
                D3D_DRIVER_TYPE_WARP,
                "windows_graphics_capture_warp",
                &hw_err,
            )?;
            raw.print_window_fallback_reason = Some(hw_err);
            Ok(raw)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn capture_with_driver(
    w: HWND,
    win_rect: Rect,
    dwm_rect: Option<Rect>,
    crop_rect: Rect,
    mode: VisualFeedbackMode,
    driver_type: D3D_DRIVER_TYPE,
    backend_name: &'static str,
    prior_reason: &str,
) -> std::result::Result<RawCapture, String> {
    let start = Instant::now();
    let before_copy = crate::pointer_feedback::capture_status();
    let _winrt = WinRtScope::enter().map_err(|e| format!("{prior_reason}; {e}"))?;
    let call = native_call("WinRT_WindowsGraphicsCapture").map_err(|e| e.code)?;

    let (bgra, tex_w, tex_h) =
        unsafe { read_wgc_bgra(w, driver_type) }.map_err(|e| format!("{prior_reason}; {e}"))?;
    let capture_ms = start.elapsed().as_secs_f64() * 1000.;
    drop(call);
    checkpoint("wgc_frame_copied").map_err(|e| e.code)?;

    if bgra.iter().all(|&b| b == 0) {
        return Err(format!("{prior_reason}; wgc_empty_zero_surface"));
    }

    let convert = Instant::now();
    let rgb = convert_or_crop_wgc_bgra(win_rect, dwm_rect, crop_rect, tex_w, tex_h, &bgra)?;
    let conversion_ms = convert.elapsed().as_secs_f64() * 1000.;
    let after_copy = crate::pointer_feedback::capture_status();

    Ok(RawCapture {
        raster: Raster {
            size: [crop_rect.width, crop_rect.height],
            rgb,
        },
        timing: Timing {
            feedback_suspend_ms: 0.0,
            capture_ms,
            conversion_ms,
            encoding_ms: 0.0,
            raw_bytes: crop_rect.width as usize * crop_rect.height as usize * 4,
            png_bytes: 0,
        },
        feedback: VisualFeedback {
            requested: mode,
            suspension_ticket: None,
            exclusion: "window_surface_wgc_excludes_desktop_overlay_and_cursor".into(),
            before_copy,
            after_copy: after_copy.clone(),
            after_release: after_copy,
        },
        backend: backend_name,
        print_window_fallback_reason: None,
    })
}

unsafe fn read_wgc_bgra(
    w: HWND,
    driver_type: D3D_DRIVER_TYPE,
) -> std::result::Result<(Vec<u8>, u32, u32), String> {
    let mut d3d_device: Option<ID3D11Device> = None;
    let mut d3d_context: Option<ID3D11DeviceContext> = None;
    unsafe {
        D3D11CreateDevice(
            None,
            driver_type,
            HMODULE(std::ptr::null_mut()),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut d3d_device),
            None,
            Some(&mut d3d_context),
        )
    }
    .map_err(|_| "wgc_d3d11_device_unavailable".to_owned())?;
    let d3d_device = d3d_device.ok_or_else(|| "wgc_d3d11_device_null".to_owned())?;
    let d3d_context = d3d_context.ok_or_else(|| "wgc_d3d11_context_null".to_owned())?;

    let dxgi_device: IDXGIDevice = d3d_device
        .cast()
        .map_err(|_| "wgc_dxgi_cast_failed".to_owned())?;
    let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device) }
        .map_err(|_| "wgc_winrt_d3d11_device_failed".to_owned())?;
    let direct3d_device: IDirect3DDevice = inspectable
        .cast()
        .map_err(|_| "wgc_idirect3ddevice_cast_failed".to_owned())?;

    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .map_err(|_| "wgc_interop_factory_unavailable".to_owned())?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(w) }
        .map_err(|_| "wgc_create_for_window_failed".to_owned())?;
    let item_size = item.Size().map_err(|_| "wgc_item_size_failed".to_owned())?;
    if item_size.Width <= 0 || item_size.Height <= 0 {
        return Err("wgc_item_zero_size".into());
    }

    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &direct3d_device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        2,
        item_size,
    )
    .map_err(|_| "wgc_frame_pool_failed".to_owned())?;
    let session = pool
        .CreateCaptureSession(&item)
        .map_err(|_| "wgc_create_session_failed".to_owned())?;
    let _guard = SessionGuard {
        session: session.clone(),
        pool: pool.clone(),
    };

    let _ = session.SetIsBorderRequired(false);
    let _ = session.SetIsCursorCaptureEnabled(false);
    session
        .StartCapture()
        .map_err(|_| "wgc_start_capture_failed".to_owned())?;

    let deadline = Instant::now() + Duration::from_millis(350);
    let frame = loop {
        if checkpoint("wgc_poll").is_err() {
            return Err("operation_cancelled".into());
        }
        if let Ok(f) = pool.TryGetNextFrame() {
            break f;
        }
        if Instant::now() >= deadline {
            return Err("wgc_frame_timeout".into());
        }
        std::thread::sleep(Duration::from_millis(15));
    };

    let surface = frame
        .Surface()
        .map_err(|_| "wgc_surface_failed".to_owned())?;
    let access: IDirect3DDxgiInterfaceAccess = surface
        .cast()
        .map_err(|_| "wgc_dxgi_surface_access_failed".to_owned())?;
    let frame_tex: ID3D11Texture2D =
        unsafe { access.GetInterface() }.map_err(|_| "wgc_get_texture2d_failed".to_owned())?;

    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { frame_tex.GetDesc(&mut desc) };
    if desc.Width == 0 || desc.Height == 0 {
        let _ = frame.Close();
        return Err("wgc_texture_zero_size".into());
    }
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    desc.MiscFlags = 0;
    let mut staging: Option<ID3D11Texture2D> = None;
    unsafe { d3d_device.CreateTexture2D(&desc, None, Some(&mut staging)) }
        .map_err(|_| "wgc_staging_texture_failed".to_owned())?;
    let staging = staging.ok_or_else(|| "wgc_staging_texture_null".to_owned())?;
    unsafe { d3d_context.CopyResource(&staging, &frame_tex) };
    let _ = frame.Close();

    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe { d3d_context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }
        .map_err(|_| "wgc_staging_map_failed".to_owned())?;
    let width = desc.Width as usize;
    let height = desc.Height as usize;
    let stride = mapped.RowPitch as usize;
    if mapped.pData.is_null() || stride < width.saturating_mul(4) {
        unsafe { d3d_context.Unmap(&staging, 0) };
        return Err("wgc_staging_invalid_pitch".into());
    }
    let mut bgra = vec![0u8; width * height * 4];
    let src_base = mapped.pData.cast::<u8>();
    for row in 0..height {
        unsafe {
            std::ptr::copy_nonoverlapping(
                src_base.add(row * stride),
                bgra.as_mut_ptr().add(row * width * 4),
                width * 4,
            );
        }
    }
    unsafe { d3d_context.Unmap(&staging, 0) };
    Ok((bgra, desc.Width, desc.Height))
}

fn convert_or_crop_wgc_bgra(
    win_rect: Rect,
    dwm_rect: Option<Rect>,
    crop_rect: Rect,
    tex_w: u32,
    tex_h: u32,
    bgra: &[u8],
) -> std::result::Result<Vec<u8>, String> {
    if tex_w == crop_rect.width && tex_h == crop_rect.height {
        return bgra_to_rgb([tex_w, tex_h], (tex_w as usize).saturating_mul(4), bgra)
            .map_err(|e| e.code);
    }
    if let Some(dwm) = dwm_rect
        && tex_w == dwm.width
        && tex_h == dwm.height
        && dwm.contains(crop_rect)
    {
        return crop_bgra_window_to_rgb(dwm, crop_rect, bgra).map_err(|e| e.code);
    }
    if tex_w == win_rect.width && tex_h == win_rect.height && win_rect.contains(crop_rect) {
        return crop_bgra_window_to_rgb(win_rect, crop_rect, bgra).map_err(|e| e.code);
    }
    let origin = dwm_rect
        .filter(|d| d.contains(crop_rect))
        .unwrap_or(win_rect);
    if tex_w >= crop_rect.width && tex_h >= crop_rect.height {
        let max_dx = (tex_w - crop_rect.width) as i32;
        let max_dy = (tex_h - crop_rect.height) as i32;
        let dx = (crop_rect.x - origin.x).clamp(0, max_dx);
        let dy = (crop_rect.y - origin.y).clamp(0, max_dy);
        let synth_win = Rect {
            x: 0,
            y: 0,
            width: tex_w,
            height: tex_h,
        };
        let synth_crop = Rect {
            x: dx,
            y: dy,
            width: crop_rect.width,
            height: crop_rect.height,
        };
        return crop_bgra_window_to_rgb(synth_win, synth_crop, bgra).map_err(|e| e.code);
    }
    if tex_w > 0 && tex_h > 0 {
        return crate::capture_policy::scale_and_crop_bgra_to_rgb(
            [tex_w, tex_h],
            origin,
            crop_rect,
            bgra,
        )
        .map_err(|e| e.code);
    }
    Err("wgc_dimension_smaller_than_crop".into())
}
