//! Virtual keyboard ribbon HUD and emerald task-completion animation overlays.
use super::KeyboardTelemetry;
use super::draw::{Canvas, draw_phase_pill};
use super::font::{GLYPH_H, draw_text, text_width};
use super::icon::AppIconBadge;
use std::time::Instant;

pub(super) fn draw_virtual_keyboard(
    canvas: &mut Canvas<'_>,
    kbd: &KeyboardTelemetry,
    scale: usize,
    now: Instant,
) {
    let elapsed_ms = now.saturating_duration_since(kbd.at).as_secs_f64() * 1000.0;
    let opacity = if elapsed_ms <= 3500.0 {
        1.0
    } else if elapsed_ms >= 3950.0 {
        0.0
    } else {
        let t = (elapsed_ms - 3500.0) / 450.0;
        (0.5 * (1.0 + (std::f64::consts::PI * t).cos())) as f32
    };
    if opacity <= 0.01 {
        return;
    }

    let s = scale as f32;
    let margin = (8.0 * s).max(6.0);
    let th = (GLYPH_H * scale) as f32;
    let bar_h = th + 12.0 * s;
    let bar_w = (canvas.w as f32 - margin * 2.0).max(40.0);
    let x0 = margin;
    let y0 = (canvas.h as f32 - bar_h - margin).max(margin);

    let border_col = if kbd.redacted {
        [245, 158, 11, 185]
    } else {
        [125, 211, 252, 165]
    };
    canvas.fill_rounded_rect(
        x0,
        y0,
        bar_w,
        bar_h,
        7.0 * s,
        [9, 17, 30, 224],
        Some((border_col, (1.0 * s).max(1.0))),
        opacity,
    );

    let mk_cols = 6usize;
    let mk_rows = 2usize;
    let mk_w = 5.0 * s;
    let mk_h = 3.2 * s;
    let mk_gap = 1.6 * s;
    let matrix_w = mk_cols as f32 * mk_w + (mk_cols - 1) as f32 * mk_gap;
    let matrix_h = mk_rows as f32 * mk_h + (mk_rows - 1) as f32 * mk_gap;
    let show_matrix = bar_w > matrix_w + 90.0 * s;
    let content_max_x = if show_matrix {
        let mx0 = x0 + bar_w - margin - matrix_w;
        let my0 = y0 + (bar_h - matrix_h) * 0.5;
        let hash = kbd
            .preview
            .bytes()
            .fold(0x517cc1b7u32, |h, b| h.rotate_left(5) ^ u32::from(b))
            ^ (kbd.keycaps.len() as u32 * 31);
        for row in 0..mk_rows {
            for col in 0..mk_cols {
                let idx = row * mk_cols + col;
                let lit = ((hash >> (idx % 16)) & 1) == 1
                    || (row == 1 && col == (hash as usize % mk_cols));
                let kx = mx0 + col as f32 * (mk_w + mk_gap);
                let ky = my0 + row as f32 * (mk_h + mk_gap);
                let col_rgba = if lit {
                    if kbd.redacted {
                        [245, 158, 11, 235]
                    } else {
                        [56, 189, 248, 245]
                    }
                } else {
                    [148, 163, 184, 88]
                };
                canvas.fill_rounded_rect(kx, ky, mk_w, mk_h, 1.2 * s, col_rgba, None, opacity);
            }
        }
        mx0 - 6.0 * s
    } else {
        x0 + bar_w - 6.0 * s
    };

    let mut cur_x = x0 + 7.0 * s;
    let cap_h = th + 5.0 * s;
    let cap_y = y0 + (bar_h - cap_h) * 0.5;
    for cap in kbd.keycaps.iter().take(3) {
        let cw = text_width(cap, scale) as f32 + 7.0 * s;
        if cur_x + cw > content_max_x {
            break;
        }
        let (cap_bg, cap_rim) = if kbd.redacted {
            ([146, 64, 14, 235], [251, 191, 36, 210])
        } else {
            ([2, 132, 199, 235], [125, 211, 252, 220])
        };
        canvas.fill_rounded_rect(
            cur_x,
            cap_y,
            cw,
            cap_h,
            3.0 * s,
            cap_bg,
            Some((cap_rim, 0.8 * s)),
            opacity,
        );
        draw_text(
            canvas.buf,
            canvas.w,
            canvas.h,
            canvas.ch,
            (cur_x + 3.5 * s).round() as i32,
            (cap_y + 2.5 * s).round() as i32,
            cap,
            scale,
            [255, 255, 255, (255.0 * opacity).round() as u8],
        );
        cur_x += cw + 4.0 * s;
    }

    if !kbd.preview.is_empty() && cur_x + 12.0 * s < content_max_x {
        let avail_px = (content_max_x - cur_x).max(0.0) as usize;
        let max_chars = (avail_px / (6 * scale).max(1)).max(1);
        let clipped: String = kbd.preview.chars().take(max_chars).collect();
        draw_text(
            canvas.buf,
            canvas.w,
            canvas.h,
            canvas.ch,
            cur_x.round() as i32,
            (y0 + (bar_h - th) * 0.5).round() as i32,
            &clipped,
            scale,
            [241, 245, 249, (255.0 * opacity).round() as u8],
        );
    }
}

pub(super) fn draw_completion_overlay(
    canvas: &mut Canvas<'_>,
    progress: f64,
    app_icon: Option<&AppIconBadge>,
    scale: usize,
) {
    let t = progress.clamp(0.0, 1.0) as f32;
    let alpha = if t < 0.18 {
        let u = t / 0.18;
        1.0 - (1.0 - u).powi(2)
    } else if t <= 0.72 {
        1.0
    } else {
        let u = (t - 0.72) / 0.28;
        0.5 * (1.0 + (std::f32::consts::PI * u).cos())
    };
    if alpha <= 0.01 {
        return;
    }

    let s = scale as f32;
    canvas.fill_rounded_rect(
        0.0,
        0.0,
        canvas.w as f32,
        canvas.h as f32,
        0.0,
        [6, 24, 18, 108],
        None,
        alpha,
    );

    let cx = canvas.w as f32 * 0.5;
    let cy = canvas.h as f32 * 0.5;
    let label = "RWI DONE";
    let tw = text_width(label, scale) as f32;
    let th = (GLYPH_H * scale) as f32;
    let card_w = (tw + 34.0 * s).max(86.0 * s).min(canvas.w as f32 - 12.0);
    let card_h = (th + 46.0 * s).min(canvas.h as f32 - 12.0);
    let x0 = cx - card_w * 0.5;
    let y0 = cy - card_h * 0.5;

    let halo_r = (card_h * 0.42) + 18.0 * s * (1.0 - (1.0 - t).powi(3));
    canvas.draw_ring(
        cx,
        cy,
        halo_r,
        2.2 * s,
        [52, 211, 153, 185],
        alpha * (1.0 - t * 0.65),
    );

    canvas.fill_rounded_rect(
        x0,
        y0,
        card_w,
        card_h,
        11.0 * s,
        [7, 36, 27, 236],
        Some(([52, 211, 153, 220], (1.4 * s).max(1.0))),
        alpha,
    );

    let icon_r = 12.0 * s;
    let icon_cy = y0 + 18.0 * s;
    canvas.draw_circle(cx, icon_cy, icon_r, [52, 211, 153, 250], alpha);
    let p_left = [cx - 5.2 * s, icon_cy + 0.5 * s];
    let p_mid = [cx - 1.2 * s, icon_cy + 4.8 * s];
    let p_right = [cx + 6.0 * s, icon_cy - 4.2 * s];
    canvas.draw_segment(p_left, p_mid, 2.4 * s, [5, 46, 31, 255], alpha);
    canvas.draw_segment(p_mid, p_right, 2.4 * s, [5, 46, 31, 255], alpha);

    draw_text(
        canvas.buf,
        canvas.w,
        canvas.h,
        canvas.ch,
        (cx - tw * 0.5).round() as i32,
        (y0 + card_h - th - 9.0 * s).round() as i32,
        label,
        scale,
        [236, 253, 245, (255.0 * alpha).round() as u8],
    );
    draw_phase_pill(canvas, "✓ DONE", [52, 211, 153, 255], app_icon, scale, 0.95);
}
