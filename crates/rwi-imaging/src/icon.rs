//! Bounded RGBA8 application icon PNG encoding & compact data-URI resizing.
use super::BoundedOutput;
use rwi_core::{Result, fault};
use std::io::Cursor;

const MAX_ICON_EDGE: u32 = 64;
const MAX_ICON_BYTES: usize = 16 * 1024;

/// Encode a small bounded straight-RGBA8 icon thumbnail (`1..=64` px, max `16 KiB` PNG).
pub fn encode_rgba_icon(size: [u32; 2], rgba: &[u8]) -> Result<Vec<u8>> {
    encode_rgba_icon_with(size, rgba, png::Compression::Fast, MAX_ICON_BYTES)
}

fn encode_rgba_icon_with(
    size: [u32; 2],
    rgba: &[u8],
    compression: png::Compression,
    limit: usize,
) -> Result<Vec<u8>> {
    if size[0] == 0
        || size[1] == 0
        || size[0] > MAX_ICON_EDGE
        || size[1] > MAX_ICON_EDGE
        || rgba.len() != size[0] as usize * size[1] as usize * 4
    {
        return Err(fault(
            "icon_source_layout",
            "Icon thumbnails must be 1..=64 px straight RGBA8.",
        ));
    }
    let mut out = BoundedOutput {
        bytes: Vec::with_capacity(limit.min(4096)),
        limit_exceeded: false,
        limit,
    };
    let encoded: Result<()> = (|| {
        let mut enc = png::Encoder::new(&mut out, size[0], size[1]);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(compression);
        let mut writer = enc
            .write_header()
            .map_err(|_| fault("png_encoding_failed", "Failed to encode icon PNG header."))?;
        writer
            .write_image_data(rgba)
            .map_err(|_| fault("png_encoding_failed", "Failed to encode icon PNG pixels."))?;
        Ok(())
    })();
    if out.limit_exceeded {
        return Err(fault(
            "icon_png_too_large",
            "Encoded icon PNG exceeded byte bound.",
        ));
    }
    encoded?;
    Ok(out.bytes)
}

fn decode_rgba_icon(png_bytes: &[u8]) -> Option<([u32; 2], Vec<u8>)> {
    if png_bytes.len() < 24 || png_bytes.len() > MAX_ICON_BYTES {
        return None;
    }
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    if w == 0 || h == 0 || w > MAX_ICON_EDGE || h > MAX_ICON_EDGE {
        return None;
    }
    let buf_size = reader.output_buffer_size()?;
    if buf_size > (MAX_ICON_EDGE as usize) * (MAX_ICON_EDGE as usize) * 4 {
        return None;
    }
    let mut buf = vec![0u8; buf_size];
    let frame = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..frame.buffer_size()];
    let rgba = match frame.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for px in raw.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for px in raw.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((w * h * 4) as usize);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        _ => return None,
    };
    (rgba.len() == (w * h * 4) as usize).then_some(([w, h], rgba))
}

fn resample_rgba_premultiplied(src: &[u8], [sw, sh]: [u32; 2], [dw, dh]: [u32; 2]) -> Vec<u8> {
    let mut dst = vec![0u8; (dw * dh * 4) as usize];
    for dy in 0..dh {
        let sy = ((f64::from(dy) + 0.5) * f64::from(sh) / f64::from(dh) - 0.5)
            .clamp(0.0, f64::from(sh.saturating_sub(1)));
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(sh.saturating_sub(1));
        let fy = sy - f64::from(y0);
        for dx in 0..dw {
            let sx = ((f64::from(dx) + 0.5) * f64::from(sw) / f64::from(dw) - 0.5)
                .clamp(0.0, f64::from(sw.saturating_sub(1)));
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(sw.saturating_sub(1));
            let fx = sx - f64::from(x0);
            let weights = [
                (x0, y0, (1.0 - fx) * (1.0 - fy)),
                (x1, y0, fx * (1.0 - fy)),
                (x0, y1, (1.0 - fx) * fy),
                (x1, y1, fx * fy),
            ];
            let (mut pr, mut pg, mut pb, mut a) = (0.0, 0.0, 0.0, 0.0);
            for (x, y, w) in weights {
                let idx = ((y * sw + x) * 4) as usize;
                let pa = f64::from(src[idx + 3]) / 255.0;
                pr += f64::from(src[idx]) * pa * w;
                pg += f64::from(src[idx + 1]) * pa * w;
                pb += f64::from(src[idx + 2]) * pa * w;
                a += pa * w;
            }
            let out_idx = ((dy * dw + dx) * 4) as usize;
            if a > 1e-6 {
                dst[out_idx] = (pr / a).round().clamp(0.0, 255.0) as u8;
                dst[out_idx + 1] = (pg / a).round().clamp(0.0, 255.0) as u8;
                dst[out_idx + 2] = (pb / a).round().clamp(0.0, 255.0) as u8;
                dst[out_idx + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    dst
}

/// Ensure a valid small icon PNG fits within `max_bytes` (for bounded `data:` URI hosts such as
/// 4096-char tool-surface logos), recompressing or bilinearly downscaling only when needed.
pub fn compact_icon_png(png_bytes: &[u8], max_bytes: usize) -> Option<Vec<u8>> {
    if max_bytes < 64 {
        return None;
    }
    if png_bytes.len() <= max_bytes
        && png_bytes.len() >= 24
        && png_bytes.starts_with(b"\x89PNG\r\n\x1a\n")
    {
        return Some(png_bytes.to_vec());
    }
    let ([sw, sh], rgba) = decode_rgba_icon(png_bytes)?;
    if let Ok(best) = encode_rgba_icon_with([sw, sh], &rgba, png::Compression::High, max_bytes) {
        return Some(best);
    }
    for edge in [32u32, 24, 20, 16] {
        let dw = sw.min(edge).max(1);
        let dh = sh.min(edge).max(1);
        if dw == sw && dh == sh {
            continue;
        }
        let scaled = resample_rgba_premultiplied(&rgba, [sw, sh], [dw, dh]);
        if let Ok(encoded) =
            encode_rgba_icon_with([dw, dh], &scaled, png::Compression::High, max_bytes)
        {
            return Some(encoded);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_icon_png_passes_through_small_png_and_shrinks_noisy_48x48() {
        let small = encode_rgba_icon([4, 4], &[200u8; 4 * 4 * 4]).unwrap();
        assert_eq!(compact_icon_png(&small, 3054).unwrap(), small);

        // Noisy 48x48 RGBA exceeds 3054 bytes under fast compression; compact_icon_png must fit.
        let mut noisy = vec![0u8; 48 * 48 * 4];
        let mut seed = 0x1234_5678u32;
        for byte in &mut noisy {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *byte = (seed >> 24) as u8;
        }
        let raw_png = encode_rgba_icon([48, 48], &noisy).unwrap();
        assert!(raw_png.len() > 3054);
        let compact = compact_icon_png(&raw_png, 3054).expect("downscaled icon must fit 3054 B");
        assert!(compact.len() <= 3054);
        assert!(compact.starts_with(b"\x89PNG\r\n\x1a\n"));
        let ([w, h], _) = decode_rgba_icon(&compact).expect("valid compacted PNG");
        assert!(w <= 32 && h <= 32);
    }
}
