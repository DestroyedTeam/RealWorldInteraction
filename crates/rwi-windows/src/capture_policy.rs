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

/// Convert/crop a WGC BGRA texture into packed 24-bpp RGB for `crop_rect`.
/// - When `dpi_virtualized` is true, always routes through
///   `scale_and_crop_bgra_to_rgb` against the texture's physical origin so
///   cross-DPI secondary monitors (where `tex_w > crop_rect.width`) and partial
///   `region` ROIs map accurately without unscaled top-left crop drift.
/// - When `clamped_window_rect` is supplied (e.g., a maximized window whose
///   negative DWM overhang was clamped to its owning monitor) and the WGC
///   texture matches `clamped_window_rect`'s dimensions, partial ROIs crop
///   relative to `clamped_window_rect`'s origin so full-frame and partial-ROI
///   outputs stay pixel-identical (`AUDIT-20261213-023` P2-2).
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn convert_or_crop_wgc_bgra_with_policy(
    win_rect: Rect,
    dwm_rect: Option<Rect>,
    clamped_window_rect: Option<Rect>,
    crop_rect: Rect,
    tex_w: u32,
    tex_h: u32,
    dpi_virtualized: bool,
    bgra: &[u8],
) -> std::result::Result<Vec<u8>, String> {
    let origin = clamped_window_rect
        .filter(|c| c.contains(crop_rect) && tex_w == c.width && tex_h == c.height)
        .or_else(|| dwm_rect.filter(|d| d.contains(crop_rect)))
        .or_else(|| clamped_window_rect.filter(|c| c.contains(crop_rect)))
        .unwrap_or(win_rect);
    if dpi_virtualized {
        if tex_w > 0 && tex_h > 0 {
            return scale_and_crop_bgra_to_rgb([tex_w, tex_h], origin, crop_rect, bgra)
                .map_err(|e| e.code);
        }
        return Err("wgc_texture_zero_size".into());
    }
    if let Some(clamped) = clamped_window_rect
        && tex_w == clamped.width
        && tex_h == clamped.height
        && clamped.contains(crop_rect)
    {
        return crop_bgra_window_to_rgb(clamped, crop_rect, bgra).map_err(|e| e.code);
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
    if tex_w == crop_rect.width && tex_h == crop_rect.height {
        return bgra_to_rgb([tex_w, tex_h], (tex_w as usize).saturating_mul(4), bgra)
            .map_err(|e| e.code);
    }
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
        return scale_and_crop_bgra_to_rgb([tex_w, tex_h], origin, crop_rect, bgra)
            .map_err(|e| e.code);
    }
    Err("wgc_dimension_smaller_than_crop".into())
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
    // Guard against small windows carrying WS_MAXIMIZE straddling a monitor
    // boundary: genuine maximized windows span at least half the owning
    // monitor on both axes.
    if i64::from(clamped.width) * 2 < i64::from(owning.width)
        || i64::from(clamped.height) * 2 < i64::from(owning.height)
    {
        return None;
    }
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
mod tests;
