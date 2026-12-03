//! Shared bottom-right coordinate badge and screen-edge placement for the A1 pointer HUD.
//! Renders a crisp, zero-dependency, theme-aware `(x,y)` pill directly onto premultiplied BGRA.
use crate::material::{Style, Theme};

/// Canonical badge offset in logical points relative to the lens hotspot `(0, 0)`.
/// `work_rect` is `[left, top, right, bottom]` in the same coordinate space as `point`.
/// `scale` converts logical points to `point`/`work_rect` units (`1.0` on macOS logical points,
/// `scale_for_dpi(dpi)` on Windows physical pixels).
pub fn badge_offset(point: [f64; 2], work_rect: Option<[f64; 4]>, scale: f64) -> [i32; 2] {
    let Some([left, top, right, bottom]) = work_rect else {
        return [14, 14];
    };
    if !scale.is_finite() || scale <= 0.0 || right <= left || bottom <= top {
        return [14, 14];
    }
    let x = if right - point[0] < 82.0 * scale {
        -74
    } else if point[0] - left < 8.0 * scale {
        18
    } else {
        14
    };
    let y = if bottom - point[1] < 52.0 * scale {
        -42
    } else {
        14
    };
    [x, y]
}

fn glyph(ch: u8) -> Option<[u8; 6]> {
    // Crisp 4x6 monospaced bitmap glyphs (MSB = bit 3, LSB = bit 0).
    Some(match ch {
        b'0' => [0b0110, 0b1001, 0b1011, 0b1101, 0b1001, 0b0110],
        b'1' => [0b0010, 0b0110, 0b0010, 0b0010, 0b0010, 0b0111],
        b'2' => [0b0110, 0b1001, 0b0010, 0b0100, 0b1000, 0b1111],
        b'3' => [0b1110, 0b0001, 0b0110, 0b0001, 0b0001, 0b1110],
        b'4' => [0b1001, 0b1001, 0b1111, 0b0001, 0b0001, 0b0001],
        b'5' => [0b1111, 0b1000, 0b1110, 0b0001, 0b0001, 0b1110],
        b'6' => [0b0111, 0b1000, 0b1110, 0b1001, 0b1001, 0b0110],
        b'7' => [0b1111, 0b0001, 0b0010, 0b0100, 0b0100, 0b0100],
        b'8' => [0b0110, 0b1001, 0b0110, 0b1001, 0b1001, 0b0110],
        b'9' => [0b0110, 0b1001, 0b0111, 0b0001, 0b0001, 0b1110],
        b'-' => [0b0000, 0b0000, 0b1110, 0b0000, 0b0000, 0b0000],
        b',' => [0b0000, 0b0000, 0b0000, 0b0010, 0b0010, 0b0100],
        _ => return None,
    })
}

fn rounded_box_sdf(px: f64, py: f64, half_w: f64, half_h: f64, radius: f64) -> f64 {
    let qx = px.abs() - (half_w - radius);
    let qy = py.abs() - (half_h - radius);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

fn rgba_premul(hex: u32, opacity: f64) -> [f32; 4] {
    let [r, g, b, a] = hex.to_be_bytes();
    let alpha = (f32::from(a) / 255.0) * (opacity.clamp(0.0, 1.0) as f32);
    [
        (f32::from(b) / 255.0) * alpha,
        (f32::from(g) / 255.0) * alpha,
        (f32::from(r) / 255.0) * alpha,
        alpha,
    ]
}

fn rgb_hex(rgb: [u8; 3], alpha: u8) -> u32 {
    u32::from_be_bytes([rgb[0], rgb[1], rgb[2], alpha])
}

fn blend_over_bgra(dst: &mut [u8], src: [f32; 4]) {
    if src[3] <= 0.0 {
        return;
    }
    let inv = 1.0 - src[3];
    let out_a = (src[3] + (f32::from(dst[3]) / 255.0) * inv).clamp(0.0, 1.0);
    let a_byte = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    for i in 0..3 {
        let c = (src[i] + (f32::from(dst[i]) / 255.0) * inv).clamp(0.0, out_a);
        dst[i] = (c * 255.0).round().clamp(0.0, f32::from(a_byte)) as u8;
    }
    dst[3] = a_byte;
}

/// Composite a crisp rounded `(x,y)` coordinate pill right beneath the `"RWI"` label.
pub(crate) fn composite_badge(
    out: &mut [u8],
    size: usize,
    scale: f64,
    label_offset: [f64; 2],
    coords: [i32; 2],
    style: Style,
) {
    let text = format!("{},{}", coords[0], coords[1]);
    let bytes = text.as_bytes();
    if bytes.is_empty() || size == 0 || !scale.is_finite() || scale <= 0.0 {
        return;
    }

    let glyph_px = 0.9_f64; // logical pt per bitmap pixel
    let glyph_w = 4.0 * glyph_px;
    let glyph_h = 6.0 * glyph_px;
    let advance = 5.0 * glyph_px;
    let text_w = (bytes.len().saturating_sub(1) as f64) * advance + glyph_w;
    let pad_x = 3.8;
    let pad_y = 2.6;
    let pill_w = text_w + pad_x * 2.0;
    let pill_h = glyph_h + pad_y * 2.0;
    let radius = 3.2;

    let half_canvas = (size as f64 / 2.0) / scale;
    let max_x = half_canvas - pill_w - 2.0;
    let max_y = half_canvas - pill_h - 2.0;
    let min_xy = -half_canvas + 2.0;

    let pill_x = label_offset[0].clamp(min_xy, max_x.max(min_xy));
    let pill_y = (label_offset[1] + 13.5).clamp(min_xy, max_y.max(min_xy));
    let cx = pill_x + pill_w * 0.5;
    let cy = pill_y + pill_h * 0.5;
    let text_x = pill_x + pad_x;
    let text_y = pill_y + pad_y;

    let (fill_hex, border_hex, text_hex) = match style.theme {
        Theme::HighContrast => (
            rgb_hex(style.background, 245),
            rgb_hex(style.foreground, 255),
            rgb_hex(style.foreground, 255),
        ),
        Theme::Dark => (0x081e29dc, 0x53d5ff99, 0xe2fbffff),
        Theme::Light => (0x0d2836d6, 0x76e2ffaa, 0xf2fdffff),
    };

    let center = (size / 2) as f64;
    let x0 = ((pill_x - 1.5) * scale + center)
        .floor()
        .clamp(0.0, size as f64) as usize;
    let y0 = ((pill_y - 1.5) * scale + center)
        .floor()
        .clamp(0.0, size as f64) as usize;
    let x1 = ((pill_x + pill_w + 1.5) * scale + center)
        .ceil()
        .clamp(0.0, size as f64) as usize;
    let y1 = ((pill_y + pill_h + 1.5) * scale + center)
        .ceil()
        .clamp(0.0, size as f64) as usize;

    let aa = (0.75 / scale).max(0.25);
    let border_w = if style.theme == Theme::HighContrast {
        1.1
    } else {
        0.75
    };

    for y in y0..y1 {
        let py = (y as f64 + 0.5 - center) / scale;
        for x in x0..x1 {
            let px = (x as f64 + 0.5 - center) / scale;
            let d = rounded_box_sdf(px - cx, py - cy, pill_w * 0.5, pill_h * 0.5, radius);
            if d > aa {
                continue;
            }
            let idx = (y * size + x) * 4;
            let pixel = &mut out[idx..idx + 4];
            let fill_cov = (0.5 - d / (2.0 * aa)).clamp(0.0, 1.0);
            if fill_cov > 0.0 {
                blend_over_bgra(pixel, rgba_premul(fill_hex, fill_cov));
            }
            let border_d = (d + border_w * 0.5).abs() - border_w * 0.5;
            let border_cov = (0.5 - border_d / (2.0 * aa)).clamp(0.0, 1.0);
            if border_cov > 0.0 {
                blend_over_bgra(pixel, rgba_premul(border_hex, border_cov));
            }
            let rel_x = px - text_x;
            let rel_y = py - text_y;
            if rel_x >= 0.0 && rel_y >= 0.0 && rel_x < text_w && rel_y < glyph_h {
                let char_idx = (rel_x / advance).floor() as usize;
                let gx = ((rel_x - char_idx as f64 * advance) / glyph_px).floor() as isize;
                let gy = (rel_y / glyph_px).floor() as isize;
                if char_idx < bytes.len()
                    && (0..4).contains(&gx)
                    && (0..6).contains(&gy)
                    && let Some(rows) = glyph(bytes[char_idx])
                    && (rows[gy as usize] & (1 << (3 - gx))) != 0
                {
                    blend_over_bgra(pixel, rgba_premul(text_hex, 1.0));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        DWELL_MS, FADE_MS, dwell_opacity,
        material::{Label, Material, Style, Theme},
        motion::Frame,
        raster_size,
    };

    #[test]
    fn badge_offset_places_bottom_right_and_flips_cleanly_at_monitor_edges() {
        let work = Some([0.0, 0.0, 1920.0, 1080.0]);
        assert_eq!(badge_offset([960.0, 540.0], work, 1.0), [14, 14]);
        assert_eq!(badge_offset([1900.0, 540.0], work, 1.0), [-74, 14]);
        assert_eq!(badge_offset([960.0, 1060.0], work, 1.0), [14, -42]);
        assert_eq!(badge_offset([1900.0, 1060.0], work, 1.0), [-74, -42]);
        assert_eq!(badge_offset([2.0, 540.0], work, 1.0), [18, 14]);
        assert_eq!(badge_offset([960.0, 540.0], None, 1.0), [14, 14]);
    }

    #[test]
    fn coordinate_badge_renders_premultiplied_bottom_right_and_reflects_point() {
        for theme in [Theme::Light, Theme::Dark, Theme::HighContrast] {
            let m = Material::new(
                192,
                Style {
                    theme,
                    foreground: [255; 3],
                    background: [0; 3],
                },
                Label::fallback(192),
            );
            let plain = m.raster(Frame::idle(), [14.0, 14.0]);
            let a = m.raster_with_coords(Frame::idle(), [14.0, 14.0], Some([100, 200]), 1.0);
            let b = m.raster_with_coords(Frame::idle(), [14.0, 14.0], Some([1860, 540]), 1.0);
            assert_eq!(a.len(), raster_size(192) * raster_size(192) * 4);
            assert_ne!(plain, a);
            assert_ne!(a, b);
            assert!(a.chunks_exact(4).all(|p| p[..3].iter().all(|v| *v <= p[3])));
            assert!(b.chunks_exact(4).all(|p| p[..3].iter().all(|v| *v <= p[3])));
        }
    }

    #[test]
    fn dwell_opacity_holds_smoothly_between_actions_then_fades_out() {
        assert_eq!(dwell_opacity(0.0, false), 1.0);
        assert_eq!(dwell_opacity(DWELL_MS as f64, false), 1.0);
        let mid = dwell_opacity(DWELL_MS as f64 + FADE_MS as f64 * 0.5, false);
        assert!(mid > 0.3 && mid < 0.7, "expected mid-fade ~0.5, got {mid}");
        assert_eq!(dwell_opacity((DWELL_MS + FADE_MS) as f64, false), 0.0);
        assert_eq!(dwell_opacity((DWELL_MS + FADE_MS + 5000) as f64, true), 1.0);
    }
}
