//! Portable background capture crop, occlusion probe points and black-frame guard.
use rwi_core::{Result, fault};
use rwi_imaging::{Rect, bgra_to_rgb};

/// Compute up to 5 desktop probe points (center + 4 inset corners) inside a
/// window's visible rectangle to check whether another higher-z window occludes it.
pub fn occlusion_probe_points(rect: Rect) -> Vec<[f64; 2]> {
    if rect.width == 0 || rect.height == 0 {
        return vec![];
    }
    let cx = f64::from(rect.x) + f64::from(rect.width) / 2.0;
    let cy = f64::from(rect.y) + f64::from(rect.height) / 2.0;
    if rect.width < 12 || rect.height < 12 {
        return vec![[cx, cy]];
    }
    let ix = (f64::from(rect.width) * 0.1).clamp(4.0, 24.0);
    let iy = (f64::from(rect.height) * 0.1).clamp(4.0, 24.0);
    let left = f64::from(rect.x) + ix;
    let right = f64::from(rect.x) + f64::from(rect.width) - 1.0 - ix;
    let top = f64::from(rect.y) + iy;
    let bottom = f64::from(rect.y) + f64::from(rect.height) - 1.0 - iy;
    vec![
        [cx, cy],
        [left, top],
        [right, top],
        [left, bottom],
        [right, bottom],
    ]
}

/// Detect broken PrintWindow outputs where hardware/protected surfaces render
/// >99.5% near-black RGB pixels (`r < 3 && g < 3 && b < 3`) on a non-tiny image.
pub fn is_mostly_black_rgb(size: [u32; 2], rgb: &[u8]) -> bool {
    let pixels = size[0] as usize * size[1] as usize;
    if pixels < 256 || rgb.len() < pixels * 3 {
        return false;
    }
    let step = (pixels / 4096).max(1);
    let mut sampled = 0usize;
    let mut black = 0usize;
    let mut idx = 0usize;
    while idx < pixels {
        let base = idx * 3;
        if rgb[base] < 3 && rgb[base + 1] < 3 && rgb[base + 2] < 3 {
            black += 1;
        }
        sampled += 1;
        idx += step;
    }
    sampled > 0 && black * 1000 >= sampled * 995
}

/// Crop a sub-rectangle (`crop_rect`, e.g., DWM visible frame or ROI) out of a
/// top-down 32-bpp BGRA `PrintWindow` surface sized to `window_rect`, and
/// convert to packed 24-bpp RGB.
pub fn crop_bgra_window_to_rgb(window_rect: Rect, crop_rect: Rect, bgra: &[u8]) -> Result<Vec<u8>> {
    let window_rect = window_rect.checked()?;
    let crop_rect = crop_rect.checked()?;
    if !window_rect.contains(crop_rect) {
        return Err(fault(
            "print_window_crop_out_of_bounds",
            "Target visible frame or ROI lies outside GetWindowRect; cannot crop PrintWindow buffer.",
        ));
    }
    let full_stride = window_rect.width as usize * 4;
    let expected = full_stride * window_rect.height as usize;
    if bgra.len() < expected {
        return Err(fault(
            "print_window_buffer_short",
            "PrintWindow DIB buffer was shorter than expected.",
        ));
    }
    let dx = (crop_rect.x - window_rect.x) as usize;
    let dy = (crop_rect.y - window_rect.y) as usize;
    if dx == 0
        && dy == 0
        && crop_rect.width == window_rect.width
        && crop_rect.height == window_rect.height
    {
        return bgra_to_rgb([crop_rect.width, crop_rect.height], full_stride, bgra);
    }
    let crop_stride = crop_rect.width as usize * 4;
    let mut cropped = vec![0u8; crop_stride * crop_rect.height as usize];
    for row in 0..crop_rect.height as usize {
        let src_off = (dy + row) * full_stride + dx * 4;
        let dst_off = row * crop_stride;
        cropped[dst_off..dst_off + crop_stride]
            .copy_from_slice(&bgra[src_off..src_off + crop_stride]);
    }
    bgra_to_rgb([crop_rect.width, crop_rect.height], crop_stride, &cropped)
}

/// Return true when a window is DPI-virtualized by DWM (not Per-Monitor DPI aware
/// and its window DPI differs from the hosting monitor's effective DPI). On such
/// windows Win32 `PrintWindow` renders at logical DPI into the top-left corner of
/// a physical-pixel DIB, leaving black margins; WGC captures the DWM surface.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_dpi_virtualized_window(awareness: i32, window_dpi: u32, monitor_dpi: u32) -> bool {
    const DPI_AWARENESS_PER_MONITOR_AWARE: i32 = 2;
    awareness != DPI_AWARENESS_PER_MONITOR_AWARE
        && window_dpi > 0
        && monitor_dpi > 0
        && window_dpi != monitor_dpi
}

/// Scale a top-down 32-bpp BGRA window texture of `src_size` into physical
/// `window_rect`, cropping to `crop_rect` and converting to packed 24-bpp RGB.
/// Used when WGC returns a logical-DPI texture smaller than physical `window_rect`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn scale_and_crop_bgra_to_rgb(
    src_size: [u32; 2],
    window_rect: Rect,
    crop_rect: Rect,
    bgra: &[u8],
) -> Result<Vec<u8>> {
    let window_rect = window_rect.checked()?;
    let crop_rect = crop_rect.checked()?;
    if src_size[0] == 0 || src_size[1] == 0 {
        return Err(fault(
            "wgc_texture_zero_size",
            "Captured window texture had zero width or height.",
        ));
    }
    if !window_rect.contains(crop_rect) {
        return Err(fault(
            "wgc_crop_out_of_bounds",
            "Target visible frame or ROI lies outside window bounds.",
        ));
    }
    let src_w = src_size[0] as usize;
    let src_h = src_size[1] as usize;
    let expected = src_w
        .checked_mul(src_h)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| fault("capture_buffer_overflow", "Source BGRA size overflowed."))?;
    if bgra.len() < expected {
        return Err(fault(
            "capture_buffer_short",
            "Captured BGRA buffer was shorter than expected.",
        ));
    }
    let dx = (crop_rect.x - window_rect.x) as u64;
    let dy = (crop_rect.y - window_rect.y) as u64;
    let win_w = u64::from(window_rect.width);
    let win_h = u64::from(window_rect.height);
    let out_w = crop_rect.width as usize;
    let out_h = crop_rect.height as usize;
    let mut rgb = vec![0u8; out_w * out_h * 3];
    for row in 0..out_h {
        let sy = (((dy + row as u64) * u64::from(src_size[1])) / win_h)
            .min(u64::from(src_size[1] - 1)) as usize;
        let row_src = sy * src_w * 4;
        let row_dst = row * out_w * 3;
        for col in 0..out_w {
            let sx = (((dx + col as u64) * u64::from(src_size[0])) / win_w)
                .min(u64::from(src_size[0] - 1)) as usize;
            let s = row_src + sx * 4;
            let d = row_dst + col * 3;
            rgb[d] = bgra[s + 2];
            rgb[d + 1] = bgra[s + 1];
            rgb[d + 2] = bgra[s];
        }
    }
    Ok(rgb)
}

/// Maximum per-edge invisible border overhang (in physical pixels) tolerated
/// when a Win32 window is maximized (`IsZoomed == true`). Windows 10/11
/// `SM_CXSIZEFRAME + SM_CXPADDEDBORDER` overhangs by ~8px at 100% DPI, ~9-10px
/// at 125% DPI (`win-phys-x64` `BUG-WINPHYS-01`), up to ~24px at 300% DPI.
pub const MAX_MAXIMIZED_BORDER_OVERHANG_PX: i64 = 32;

/// Resolve the single owning physical monitor and capture rectangle for a
/// window. Normal windows must fit strictly inside one monitor (`contains`);
/// maximized windows (`IsZoomed`) whose DWM/Win32 border overhangs the owning
/// monitor by at most `MAX_MAXIMIZED_BORDER_OVERHANG_PX` per edge are clamped
/// to that owning monitor's bounds so GDI/PrintWindow/WGC and coordinate
/// projection stay pixel-exact without admitting genuinely spanning/offscreen
/// windows.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn resolve_single_monitor_capture_rect(
    rect: Rect,
    maximized: bool,
    displays: &[Rect],
) -> Option<(usize, Rect)> {
    let rect = rect.checked().ok()?;
    if let Some(idx) = displays.iter().position(|d| d.contains(rect)) {
        return Some((idx, rect));
    }
    if !maximized {
        return None;
    }
    let rx0 = i64::from(rect.x);
    let ry0 = i64::from(rect.y);
    let rx1 = rx0 + i64::from(rect.width);
    let ry1 = ry0 + i64::from(rect.height);
    let (idx, owning, ix0, iy0, ix1, iy1) = displays
        .iter()
        .enumerate()
        .filter_map(|(i, &d)| {
            let dx0 = i64::from(d.x);
            let dy0 = i64::from(d.y);
            let dx1 = dx0 + i64::from(d.width);
            let dy1 = dy0 + i64::from(d.height);
            let x0 = rx0.max(dx0);
            let y0 = ry0.max(dy0);
            let x1 = rx1.min(dx1);
            let y1 = ry1.min(dy1);
            let w = x1 - x0;
            let h = y1 - y0;
            (w > 0 && h > 0).then_some((i, d, x0, y0, x1, y1, w.saturating_mul(h)))
        })
        .max_by_key(|&(_, _, _, _, _, _, area)| area)
        .map(|(i, d, x0, y0, x1, y1, _)| (i, d, x0, y0, x1, y1))?;
    let dx0 = i64::from(owning.x);
    let dy0 = i64::from(owning.y);
    let dx1 = dx0 + i64::from(owning.width);
    let dy1 = dy0 + i64::from(owning.height);
    let over_left = (dx0 - rx0).max(0);
    let over_top = (dy0 - ry0).max(0);
    let over_right = (rx1 - dx1).max(0);
    let over_bottom = (ry1 - dy1).max(0);
    if over_left > MAX_MAXIMIZED_BORDER_OVERHANG_PX
        || over_top > MAX_MAXIMIZED_BORDER_OVERHANG_PX
        || over_right > MAX_MAXIMIZED_BORDER_OVERHANG_PX
        || over_bottom > MAX_MAXIMIZED_BORDER_OVERHANG_PX
    {
        return None;
    }
    let clamped = Rect {
        x: i32::try_from(ix0).ok()?,
        y: i32::try_from(iy0).ok()?,
        width: u32::try_from(ix1 - ix0).ok()?,
        height: u32::try_from(iy1 - iy0).ok()?,
    }
    .checked()
    .ok()?;
    (owning.contains(clamped) && rect.contains(clamped)).then_some((idx, clamped))
}

/// Compute a centered target origin for `window` inside `display` without
/// silently resizing or clipping a window that exceeds the display bounds.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn centered_origin_in_display(display: Rect, window: Rect) -> Result<[i32; 2]> {
    if window.width > display.width || window.height > display.height {
        return Err(fault(
            "window_exceeds_display",
            "Window is larger than the target display; refusing to resize or clip silently.",
        ));
    }
    let dx = i64::from(display.width - window.width) / 2;
    let dy = i64::from(display.height - window.height) / 2;
    let x = i32::try_from(i64::from(display.x) + dx).map_err(|_| {
        fault(
            "invalid_window_origin",
            "Target display origin overflowed 32-bit screen coordinates.",
        )
    })?;
    let y = i32::try_from(i64::from(display.y) + dy).map_err(|_| {
        fault(
            "invalid_window_origin",
            "Target display origin overflowed 32-bit screen coordinates.",
        )
    })?;
    Ok([x, y])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_frame_guard_flags_all_black_and_accepts_ui_content() {
        let black = vec![0u8; 64 * 64 * 3];
        assert!(is_mostly_black_rgb([64, 64], &black));
        let mut mostly_black_with_ui = vec![0u8; 64 * 64 * 3];
        for px in 0..200 {
            mostly_black_with_ui[px * 3] = 240;
            mostly_black_with_ui[px * 3 + 1] = 240;
            mostly_black_with_ui[px * 3 + 2] = 240;
        }
        assert!(!is_mostly_black_rgb([64, 64], &mostly_black_with_ui));
        // Tiny 4x4 images are never falsely flagged.
        assert!(!is_mostly_black_rgb([4, 4], &[0u8; 4 * 4 * 3]));
    }

    #[test]
    fn crop_bgra_aligns_dwm_frame_inside_window_rect() {
        let win = Rect {
            x: 100,
            y: 50,
            width: 4,
            height: 4,
        };
        let dwm = Rect {
            x: 101,
            y: 51,
            width: 2,
            height: 2,
        };
        let mut bgra = vec![0u8; 4 * 4 * 4];
        // Pixel (1,1) in 4x4 window = index 5 -> BGRA (10, 20, 30, 255) -> RGB (30, 20, 10)
        let idx = 5 * 4;
        bgra[idx..idx + 4].copy_from_slice(&[10, 20, 30, 255]);
        let rgb = crop_bgra_window_to_rgb(win, dwm, &bgra).unwrap();
        assert_eq!(&rgb[..3], &[30, 20, 10]);
        assert_eq!(rgb.len(), 2 * 2 * 3);
    }

    #[test]
    fn occlusion_probe_points_lie_strictly_inside_rect() {
        let r = Rect {
            x: -500,
            y: 100,
            width: 400,
            height: 300,
        };
        let pts = occlusion_probe_points(r);
        assert_eq!(pts.len(), 5);
        for [x, y] in pts {
            assert!(x >= f64::from(r.x) && x < f64::from(r.x) + f64::from(r.width));
            assert!(y >= f64::from(r.y) && y < f64::from(r.y) + f64::from(r.height));
        }
    }

    #[test]
    fn centered_origin_places_window_inside_display_and_rejects_oversize() {
        let display = Rect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let win = Rect {
            x: 100,
            y: 100,
            width: 800,
            height: 600,
        };
        assert_eq!(
            centered_origin_in_display(display, win).unwrap(),
            [-1360, 240]
        );
        let oversize = Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 600,
        };
        assert_eq!(
            centered_origin_in_display(display, oversize)
                .unwrap_err()
                .code,
            "window_exceeds_display"
        );
    }

    #[test]
    fn dpi_virtualized_detection_and_scale_crop_cover_hidpi_legacy_windows() {
        // DPI-unaware (0) at 96 DPI on a 192 DPI (200%) monitor is virtualized.
        assert!(is_dpi_virtualized_window(0, 96, 192));
        // System-aware (1) on mismatched monitor DPI is virtualized.
        assert!(is_dpi_virtualized_window(1, 96, 144));
        // Same DPI (100% display) or Per-Monitor-Aware (2) is not virtualized.
        assert!(!is_dpi_virtualized_window(0, 96, 96));
        assert!(!is_dpi_virtualized_window(2, 192, 192));
        assert!(!is_dpi_virtualized_window(2, 96, 192));
        assert!(!is_dpi_virtualized_window(0, 0, 192));

        // 2x2 logical BGRA upscaled into 4x4 physical window and cropped to bottom-right 2x2.
        let mut bgra = vec![0u8; 2 * 2 * 4];
        // Logical pixel (1,1) = index 3 -> BGRA (11, 22, 33, 255) -> RGB (33, 22, 11)
        bgra[12..16].copy_from_slice(&[11, 22, 33, 255]);
        let win = Rect {
            x: 10,
            y: 20,
            width: 4,
            height: 4,
        };
        let crop = Rect {
            x: 12,
            y: 22,
            width: 2,
            height: 2,
        };
        let rgb = scale_and_crop_bgra_to_rgb([2, 2], win, crop, &bgra).unwrap();
        assert_eq!(rgb.len(), 2 * 2 * 3);
        assert_eq!(&rgb[..3], &[33, 22, 11]);
        assert_eq!(&rgb[9..12], &[33, 22, 11]);
    }

    #[test]
    fn maximized_dwm_border_overhang_clamps_to_owning_monitor_while_non_maximized_and_spanning_fail()
     {
        let primary = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let secondary = Rect {
            x: 1920,
            y: 0,
            width: 2560,
            height: 1440,
        };
        // Exact BUG-WINPHYS-01 repro: 125% DPI maximized 360ChromeX.exe on 1920x1080.
        let winphys_repro = Rect {
            x: -9,
            y: -9,
            width: 1938,
            height: 1038,
        };
        let (idx, clamped) =
            resolve_single_monitor_capture_rect(winphys_repro, true, &[primary]).unwrap();
        assert_eq!(idx, 0);
        assert_eq!(
            clamped,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1029,
            }
        );
        assert!(primary.contains(clamped));
        assert!(winphys_repro.contains(clamped));

        // Same overhang on a non-maximized window MUST still fail closed.
        assert!(resolve_single_monitor_capture_rect(winphys_repro, false, &[primary]).is_none());

        // Multi-monitor maximized window on secondary monitor with 9px border bleeding onto primary.
        let sec_max = Rect {
            x: 1911,
            y: -9,
            width: 2578,
            height: 1408,
        };
        let (sec_idx, sec_clamped) =
            resolve_single_monitor_capture_rect(sec_max, true, &[primary, secondary]).unwrap();
        assert_eq!(sec_idx, 1);
        assert_eq!(
            sec_clamped,
            Rect {
                x: 1920,
                y: 0,
                width: 2560,
                height: 1399,
            }
        );

        // Overhang > MAX_MAXIMIZED_BORDER_OVERHANG_PX (33px) or genuine spanning MUST fail closed.
        let too_wide = Rect {
            x: -33,
            y: 0,
            width: 1986,
            height: 1040,
        };
        assert!(resolve_single_monitor_capture_rect(too_wide, true, &[primary]).is_none());
        let spanning = Rect {
            x: 0,
            y: 0,
            width: 3000,
            height: 1040,
        };
        assert!(
            resolve_single_monitor_capture_rect(spanning, true, &[primary, secondary]).is_none()
        );
        assert!(resolve_single_monitor_capture_rect(winphys_repro, true, &[]).is_none());
    }
}
