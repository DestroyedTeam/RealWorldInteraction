//! Anti-aliased SDF rendering primitives and pointer/phase compositor for RWI Live View HUD.
use super::font::{GLYPH_H, draw_text, text_width};
use super::icon::AppIconBadge;
use super::overlays::{draw_completion_overlay, draw_virtual_keyboard};
use super::{PointerKind, PointerTelemetry, WindowTelemetry};
use std::time::Instant;

pub(super) struct Canvas<'a> {
    pub(super) buf: &'a mut [u8],
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) ch: usize,
}

impl<'a> Canvas<'a> {
    fn blend_px(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, a: f32) {
        if a <= 0.002 || x < 0 || y < 0 {
            return;
        }
        let (ux, uy) = (x as usize, y as usize);
        if ux >= self.w || uy >= self.h {
            return;
        }
        let off = (uy * self.w + ux) * self.ch;
        if off + 2 >= self.buf.len() {
            return;
        }
        let a = a.clamp(0.0, 1.0);
        let inv = 1.0 - a;
        self.buf[off] = (f32::from(r) * a + f32::from(self.buf[off]) * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
        self.buf[off + 1] = (f32::from(g) * a + f32::from(self.buf[off + 1]) * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
        self.buf[off + 2] = (f32::from(b) * a + f32::from(self.buf[off + 2]) * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn fill_rounded_rect(
        &mut self,
        x0: f32,
        y0: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: [u8; 4],
        border: Option<([u8; 4], f32)>,
        opacity: f32,
    ) {
        let cx = x0 + w * 0.5;
        let cy = y0 + h * 0.5;
        let hw = (w * 0.5).max(1.0);
        let hh = (h * 0.5).max(1.0);
        let rad = radius.min(hw).min(hh);
        let min_x = (x0 - 2.0).floor().max(0.0) as i32;
        let max_x = (x0 + w + 2.0).ceil().min(self.w as f32) as i32;
        let min_y = (y0 - 2.0).floor().max(0.0) as i32;
        let max_y = (y0 + h + 2.0).ceil().min(self.h as f32) as i32;

        for y in min_y..max_y {
            let py = (y as f32 + 0.5 - cy).abs() - (hh - rad);
            for x in min_x..max_x {
                let px = (x as f32 + 0.5 - cx).abs() - (hw - rad);
                let dist = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - rad;
                if dist > 1.2 {
                    continue;
                }
                let fill_cov = (0.5 - dist).clamp(0.0, 1.0);
                if fill_cov > 0.0 && fill[3] > 0 {
                    let fa = (f32::from(fill[3]) / 255.0) * fill_cov * opacity;
                    self.blend_px(x, y, fill[0], fill[1], fill[2], fa);
                }
                if let Some((bc, bw)) = border {
                    let ring = (bw * 0.5 + 0.5 - dist.abs()).clamp(0.0, 1.0);
                    if ring > 0.0 && bc[3] > 0 {
                        let ba = (f32::from(bc[3]) / 255.0) * ring * opacity;
                        self.blend_px(x, y, bc[0], bc[1], bc[2], ba);
                    }
                }
            }
        }
    }

    pub(super) fn draw_circle(&mut self, cx: f32, cy: f32, r: f32, rgba: [u8; 4], opacity: f32) {
        let min_x = (cx - r - 2.0).floor().max(0.0) as i32;
        let max_x = (cx + r + 2.0).ceil().min(self.w as f32) as i32;
        let min_y = (cy - r - 2.0).floor().max(0.0) as i32;
        let max_y = (cy + r + 2.0).ceil().min(self.h as f32) as i32;
        let base_a = (f32::from(rgba[3]) / 255.0) * opacity;
        for y in min_y..max_y {
            let dy = y as f32 + 0.5 - cy;
            for x in min_x..max_x {
                let dx = x as f32 + 0.5 - cx;
                let dist = dx.hypot(dy) - r;
                if dist > 1.0 {
                    continue;
                }
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                self.blend_px(x, y, rgba[0], rgba[1], rgba[2], base_a * cov);
            }
        }
    }

    pub(super) fn draw_ring(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        stroke: f32,
        rgba: [u8; 4],
        opacity: f32,
    ) {
        let half = stroke * 0.5;
        let min_x = (cx - r - half - 2.0).floor().max(0.0) as i32;
        let max_x = (cx + r + half + 2.0).ceil().min(self.w as f32) as i32;
        let min_y = (cy - r - half - 2.0).floor().max(0.0) as i32;
        let max_y = (cy + r + half + 2.0).ceil().min(self.h as f32) as i32;
        let base_a = (f32::from(rgba[3]) / 255.0) * opacity;
        for y in min_y..max_y {
            let dy = y as f32 + 0.5 - cy;
            for x in min_x..max_x {
                let dx = x as f32 + 0.5 - cx;
                let dist = (dx.hypot(dy) - r).abs() - half;
                if dist > 1.0 {
                    continue;
                }
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                self.blend_px(x, y, rgba[0], rgba[1], rgba[2], base_a * cov);
            }
        }
    }

    pub(super) fn draw_segment(
        &mut self,
        p0: [f32; 2],
        p1: [f32; 2],
        thickness: f32,
        rgba: [u8; 4],
        opacity: f32,
    ) {
        let half = thickness * 0.5;
        let min_x = (p0[0].min(p1[0]) - half - 2.0).floor().max(0.0) as i32;
        let max_x = (p0[0].max(p1[0]) + half + 2.0).ceil().min(self.w as f32) as i32;
        let min_y = (p0[1].min(p1[1]) - half - 2.0).floor().max(0.0) as i32;
        let max_y = (p0[1].max(p1[1]) + half + 2.0).ceil().min(self.h as f32) as i32;
        let vx = p1[0] - p0[0];
        let vy = p1[1] - p0[1];
        let len_sq = vx * vx + vy * vy;
        let base_a = (f32::from(rgba[3]) / 255.0) * opacity;
        for y in min_y..max_y {
            let py = y as f32 + 0.5;
            for x in min_x..max_x {
                let px = x as f32 + 0.5;
                let t = if len_sq > 1e-4 {
                    (((px - p0[0]) * vx + (py - p0[1]) * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = p0[0] + vx * t;
                let cy = p0[1] + vy * t;
                let dist = (px - cx).hypot(py - cy) - half;
                if dist > 1.0 {
                    continue;
                }
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                self.blend_px(x, y, rgba[0], rgba[1], rgba[2], base_a * cov);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn blit_rounded_rgba(
        &mut self,
        x0: f32,
        y0: f32,
        w: f32,
        h: f32,
        radius: f32,
        icon: &AppIconBadge,
        opacity: f32,
    ) {
        if w <= 1.0 || h <= 1.0 || opacity <= 0.01 {
            return;
        }
        let cx = x0 + w * 0.5;
        let cy = y0 + h * 0.5;
        let hw = (w * 0.5).max(1.0);
        let hh = (h * 0.5).max(1.0);
        let rad = radius.min(hw).min(hh);
        let min_x = x0.floor().max(0.0) as i32;
        let max_x = (x0 + w).ceil().min(self.w as f32) as i32;
        let min_y = y0.floor().max(0.0) as i32;
        let max_y = (y0 + h).ceil().min(self.h as f32) as i32;
        for y in min_y..max_y {
            let py_f = y as f32 + 0.5;
            let py = (py_f - cy).abs() - (hh - rad);
            let v = (py_f - y0) / h;
            for x in min_x..max_x {
                let px_f = x as f32 + 0.5;
                let px = (px_f - cx).abs() - (hw - rad);
                let dist = px.max(0.0).hypot(py.max(0.0)) + px.max(py).min(0.0) - rad;
                if dist > 1.0 {
                    continue;
                }
                let mask = (0.5 - dist).clamp(0.0, 1.0);
                let u = (px_f - x0) / w;
                let [r, g, b, sa] = icon.sample_bilinear(u, v);
                let a = sa * mask * opacity;
                if a > 0.002 {
                    self.blend_px(x, y, r.round() as u8, g.round() as u8, b.round() as u8, a);
                }
                let rim = (0.65 - dist.abs()).clamp(0.0, 1.0);
                if rim > 0.0 {
                    self.blend_px(x, y, 255, 255, 255, 0.22 * rim * opacity);
                }
            }
        }
    }
}

fn map_point(pt: [f64; 2], src_rect: [f64; 4], w: usize, h: usize) -> Option<[f32; 2]> {
    let [sx, sy, sw, sh] = src_rect;
    if !sw.is_finite() || !sh.is_finite() || sw <= 1.0 || sh <= 1.0 {
        return None;
    }
    let nx = ((pt[0] - sx) / sw).clamp(0.0, 1.0);
    let ny = ((pt[1] - sy) / sh).clamp(0.0, 1.0);
    Some([
        (nx * (w.saturating_sub(1) as f64)) as f32,
        (ny * (h.saturating_sub(1) as f64)) as f32,
    ])
}

fn pointer_label(kind: PointerKind) -> &'static str {
    match kind {
        PointerKind::Hover => "HOVER",
        PointerKind::Click => "CLICK",
        PointerKind::DoubleClick => "2X",
        PointerKind::RightClick => "R-CLK",
        PointerKind::Drag => "DRAG",
        PointerKind::Scroll => "SCROLL",
        PointerKind::Semantic => "ACT",
    }
}

pub(super) fn draw_phase_pill(
    canvas: &mut Canvas<'_>,
    label: &str,
    dot_color: [u8; 4],
    app_icon: Option<&AppIconBadge>,
    scale: usize,
    opacity: f32,
) {
    let s = scale as f32;
    let pad_x = (6 * scale) as f32;
    let pad_y = (4 * scale) as f32;
    let dot_r = (3.0 * s).max(2.5);
    let th = (GLYPH_H * scale) as f32;
    let show_app_name = app_icon.is_some_and(|ic| !ic.label.is_empty()) && canvas.w >= 260;
    let combined = match (app_icon, show_app_name) {
        (Some(ic), true) => format!("{} · {label}", ic.label),
        _ => label.to_owned(),
    };
    let tw = text_width(&combined, scale) as f32;
    let icon_side = if app_icon.is_some() {
        (th + 6.0 * s).min(26.0 * (s * 0.5).max(1.0))
    } else {
        0.0
    };
    let icon_gap = if app_icon.is_some() { 5.0 * s } else { 0.0 };
    let pill_h = (th + pad_y * 2.0).max(icon_side + 4.0 * s);
    let pill_w = pad_x * 2.0 + icon_side + icon_gap + dot_r * 2.0 + (5 * scale) as f32 + tw;
    let x0 = (8 * scale) as f32;
    let y0 = (8 * scale) as f32;
    canvas.fill_rounded_rect(
        x0,
        y0,
        pill_w,
        pill_h,
        pill_h * 0.5,
        [10, 20, 34, 218],
        Some(([dot_color[0], dot_color[1], dot_color[2], 165], s.max(1.0))),
        opacity,
    );
    let mut cursor_x = x0 + pad_x;
    if let Some(icon) = app_icon {
        let icon_y = y0 + (pill_h - icon_side) * 0.5;
        canvas.blit_rounded_rgba(
            cursor_x,
            icon_y,
            icon_side,
            icon_side,
            (icon_side * 0.24).max(2.0),
            icon,
            opacity,
        );
        cursor_x += icon_side + icon_gap;
    }
    canvas.draw_circle(
        cursor_x + dot_r,
        y0 + pill_h * 0.5,
        dot_r,
        dot_color,
        opacity,
    );
    draw_text(
        canvas.buf,
        canvas.w,
        canvas.h,
        canvas.ch,
        (cursor_x + dot_r * 2.0 + (5 * scale) as f32).round() as i32,
        (y0 + (pill_h - th) * 0.5).round() as i32,
        &combined,
        scale,
        [232, 248, 255, (255.0 * opacity).round() as u8],
    );
}

fn draw_pointer(
    canvas: &mut Canvas<'_>,
    ptr: &PointerTelemetry,
    src_rect: [f64; 4],
    scale: usize,
    now: Instant,
) {
    let elapsed_ms = now.saturating_duration_since(ptr.at).as_secs_f64() * 1000.0;
    let opacity = crate::dwell_opacity(elapsed_ms, false) as f32;
    if opacity <= 0.01 {
        return;
    }

    if ptr.trail.len() >= 2 {
        let mapped: Vec<[f32; 2]> = ptr
            .trail
            .iter()
            .filter_map(|p| map_point(*p, src_rect, canvas.w, canvas.h))
            .collect();
        if mapped.len() >= 2 {
            let s = scale as f32;
            for seg in mapped.windows(2) {
                canvas.draw_segment(seg[0], seg[1], 4.0 * s, [2, 132, 199, 105], opacity);
                canvas.draw_segment(seg[0], seg[1], 2.0 * s, [56, 189, 248, 235], opacity);
            }
            canvas.draw_circle(
                mapped[0][0],
                mapped[0][1],
                3.2 * s,
                [255, 255, 255, 225],
                opacity,
            );
            canvas.draw_circle(
                mapped[0][0],
                mapped[0][1],
                2.0 * s,
                [56, 189, 248, 255],
                opacity,
            );
        }
    }

    let Some([px, py]) = map_point(ptr.point, src_rect, canvas.w, canvas.h) else {
        return;
    };
    let s = scale as f32;

    if matches!(
        ptr.kind,
        PointerKind::Click
            | PointerKind::DoubleClick
            | PointerKind::RightClick
            | PointerKind::Semantic
    ) && elapsed_ms <= 360.0
    {
        let t = (elapsed_ms / 360.0).clamp(0.0, 1.0) as f32;
        let ease = 1.0 - (1.0 - t).powi(3);
        let ripple_r = (8.0 + 18.0 * ease) * s;
        let ripple_a = (1.0 - t) * opacity;
        canvas.draw_circle(px, py, ripple_r, [56, 189, 248, 42], ripple_a);
        canvas.draw_ring(px, py, ripple_r, 1.8 * s, [125, 211, 252, 220], ripple_a);
    }

    canvas.draw_circle(px, py, 8.2 * s, [8, 25, 38, 175], opacity);
    canvas.draw_circle(px, py, 6.2 * s, [255, 255, 255, 245], opacity);
    canvas.draw_circle(px, py, 4.4 * s, [14, 165, 233, 248], opacity);
    canvas.draw_circle(px, py, 1.6 * s, [240, 252, 255, 255], opacity);

    let tag = pointer_label(ptr.kind);
    let tw = text_width(tag, scale) as f32;
    let th = (GLYPH_H * scale) as f32;
    let pad_x = (4 * scale) as f32;
    let pad_y = (2 * scale) as f32;
    let box_w = tw + pad_x * 2.0;
    let box_h = th + pad_y * 2.0;
    let bx = if px + 11.0 * s + box_w < canvas.w as f32 - 4.0 {
        px + 10.0 * s
    } else {
        (px - 10.0 * s - box_w).max(4.0)
    };
    let by = if py + 9.0 * s + box_h < canvas.h as f32 - 4.0 {
        py + 8.0 * s
    } else {
        (py - 8.0 * s - box_h).max(4.0)
    };
    canvas.fill_rounded_rect(
        bx,
        by,
        box_w,
        box_h,
        3.5 * s,
        [8, 25, 38, 224],
        Some(([83, 213, 255, 175], (0.9 * s).max(1.0))),
        opacity,
    );
    draw_text(
        canvas.buf,
        canvas.w,
        canvas.h,
        canvas.ch,
        (bx + pad_x).round() as i32,
        (by + pad_y).round() as i32,
        tag,
        scale,
        [226, 251, 255, (255.0 * opacity).round() as u8],
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn composite(
    buf: &mut [u8],
    width: u32,
    height: u32,
    channels: usize,
    source_rect: [f64; 4],
    telemetry: Option<&WindowTelemetry>,
    completion_progress: Option<f64>,
    now: Instant,
) {
    let (w, h) = (width as usize, height as usize);
    let required = w.checked_mul(h).and_then(|n| n.checked_mul(channels));
    if w < 32 || h < 32 || channels < 3 || required.is_none_or(|n| buf.len() < n) {
        return;
    }
    let scale = ((w.min(h) as f32) / 260.0).round().clamp(1.0, 3.0) as usize;
    let mut canvas = Canvas {
        buf,
        w,
        h,
        ch: channels,
    };

    let app_icon = telemetry.and_then(|t| t.app_icon.as_ref());
    if let Some(t) = completion_progress {
        draw_completion_overlay(&mut canvas, t, app_icon, scale);
        return;
    }

    let mut phase = ("LIVE", [56, 189, 248, 255]);
    if let Some(tel) = telemetry {
        if let Some(ptr) = &tel.pointer {
            let age_ms = now.saturating_duration_since(ptr.at).as_secs_f64() * 1000.0;
            if age_ms <= (crate::DWELL_MS + crate::FADE_MS) as f64 {
                draw_pointer(&mut canvas, ptr, source_rect, scale, now);
                if age_ms <= 2400.0 {
                    phase = (pointer_label(ptr.kind), [56, 189, 248, 255]);
                }
            }
        }
        if let Some(kbd) = &tel.keyboard {
            let age_ms = now.saturating_duration_since(kbd.at).as_secs_f64() * 1000.0;
            if age_ms <= 3950.0 {
                draw_virtual_keyboard(&mut canvas, kbd, scale, now);
                if age_ms <= 2400.0 {
                    let klabel = if kbd.redacted { "KEY SECURE" } else { "KEY" };
                    let kcol = if kbd.redacted {
                        [245, 158, 11, 255]
                    } else {
                        [56, 189, 248, 255]
                    };
                    phase = (klabel, kcol);
                }
            }
        }
    }

    draw_phase_pill(&mut canvas, phase.0, phase.1, app_icon, scale, 0.92);
}
