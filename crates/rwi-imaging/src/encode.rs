//! Delivery encodings of an already-bounded RGB view: lossless PNG or a lossy
//! baseline JPEG. Originals, frames and grounding pixels are never re-encoded.
use super::*;
use rwi_core::{ImageEncoding, ImageFormat};

/// JPEG chroma subsampling switches to full 4:4:4 at this quality so that
/// explicitly requested high-quality views keep colored small text crisp.
const FULL_CHROMA_QUALITY: u8 = 85;

/// Encode contiguous RGB8 pixels in the requested container within `limit`.
pub fn encode_rgb_as(
    size: [u32; 2],
    rgb: &[u8],
    encoding: ImageEncoding,
    limit: usize,
) -> Result<Vec<u8>> {
    match encoding.format {
        ImageFormat::Png => encode_rgb_limited(size, rgb, limit),
        ImageFormat::Jpeg => encode_jpeg_limited(
            size,
            rgb,
            encoding.quality.unwrap_or(rwi_core::DEFAULT_JPEG_QUALITY),
            limit,
        ),
    }
}

fn encode_jpeg_limited(size: [u32; 2], rgb: &[u8], quality: u8, limit: usize) -> Result<Vec<u8>> {
    // Re-validate here: callers may construct an encoding without `resolve`.
    let quality = rwi_core::ImageEncoding::resolve(
        Some(ImageFormat::Jpeg),
        Some(quality),
        ImageFormat::Jpeg,
    )?
    .quality
    .unwrap_or(rwi_core::DEFAULT_JPEG_QUALITY);
    Rect {
        x: 0,
        y: 0,
        width: size[0],
        height: size[1],
    }
    .checked()?;
    let (Ok(width), Ok(height)) = (u16::try_from(size[0]), u16::try_from(size[1])) else {
        return Err(fault(
            "image_dimension_limit",
            "JPEG views are limited to 65535 pixels per edge; request a smaller max_edge or format=\"png\".",
        ));
    };
    if rgb.len() != size[0] as usize * size[1] as usize * 3 {
        return Err(fault(
            "encoding_source_layout",
            "RGB rows must be contiguous with exactly three bytes per pixel.",
        ));
    }
    checkpoint("jpeg_encode_begin")?;
    let mut out = BoundedOutput {
        bytes: Vec::new(),
        limit_exceeded: false,
        limit,
    };
    let mut encoder = jpeg_encoder::Encoder::new(&mut out, quality);
    encoder.set_sampling_factor(if quality >= FULL_CHROMA_QUALITY {
        jpeg_encoder::SamplingFactor::R_4_4_4
    } else {
        jpeg_encoder::SamplingFactor::R_4_2_0
    });
    encoder.set_optimized_huffman_tables(true);
    let encoded = encoder.encode(rgb, width, height, jpeg_encoder::ColorType::Rgb);
    if out.limit_exceeded {
        return Err(fault(
            "image_size_limit",
            "Encoded JPEG exceeded its byte budget; request a smaller max_edge or a lower quality.",
        ));
    }
    encoded.map_err(|_| {
        fault(
            "jpeg_encoding_failed",
            "JPEG encoding failed; no transport attempted. Retry with format=\"png\".",
        )
    })?;
    checkpoint("jpeg_encode_returned")?;
    Ok(out.bytes)
}

/// Deliver a validated lossless PNG visual in `encoding`. PNG requests return
/// the exact input bytes; JPEG requests decode once and re-encode the same
/// pixel grid (dimensions and any pixel mapping are unchanged).
pub fn transcode_png(png: &[u8], encoding: ImageEncoding, limit: usize) -> Result<Vec<u8>> {
    if encoding.format == ImageFormat::Png {
        if png.len() > limit {
            return Err(fault(
                "png_size_limit",
                "Encoded PNG exceeded its byte budget; request a smaller visual or format=\"jpeg\".",
            ));
        }
        return Ok(png.to_vec());
    }
    let raster = decode_original(png)?;
    encode_rgb_as(raster.size, &raster.rgb, encoding, limit)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Smooth two-axis gradient with mild deterministic noise: a stand-in for
    /// photographic/antialiased desktop content where PNG compresses poorly.
    pub(crate) fn photographic(size: [u32; 2]) -> Vec<u8> {
        let mut seed = 0x9e37_79b9u32;
        let mut rgb = Vec::with_capacity(size[0] as usize * size[1] as usize * 3);
        for y in 0..size[1] {
            for x in 0..size[0] {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let noise = (seed % 9) as i32 - 4;
                let r = (x * 255 / size[0]) as i32 + noise;
                let g = (y * 255 / size[1]) as i32 - noise;
                let b = ((x + y) * 255 / (size[0] + size[1])) as i32 + noise / 2;
                rgb.extend([r, g, b].map(|v| v.clamp(0, 255) as u8));
            }
        }
        rgb
    }

    fn decode_jpeg(bytes: &[u8]) -> ([u32; 2], Vec<u8>) {
        let mut decoder = jpeg_decoder::Decoder::new(bytes);
        let pixels = decoder.decode().unwrap();
        let info = decoder.info().unwrap();
        assert_eq!(info.pixel_format, jpeg_decoder::PixelFormat::RGB24);
        ([u32::from(info.width), u32::from(info.height)], pixels)
    }

    #[test]
    fn jpeg_round_trips_with_declared_size_and_bounded_error() {
        let size = [320, 200];
        let rgb = photographic(size);
        let jpeg = encode_rgb_as(size, &rgb, ImageEncoding::JPEG_DEFAULT, usize::MAX).unwrap();
        assert_eq!(&jpeg[..2], &[0xff, 0xd8]);
        assert_eq!(&jpeg[jpeg.len() - 2..], &[0xff, 0xd9]);
        assert!(rwi_core::encoded_image_matches(
            &jpeg,
            ImageFormat::Jpeg,
            size
        ));
        let (decoded_size, decoded) = decode_jpeg(&jpeg);
        assert_eq!(decoded_size, size);
        assert_eq!(decoded.len(), rgb.len());
        let mean_error = rgb
            .iter()
            .zip(&decoded)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum::<u64>()
            / rgb.len() as u64;
        assert!(mean_error <= 6, "mean absolute error {mean_error}");
    }

    #[test]
    fn jpeg_is_much_smaller_than_png_on_photographic_content() {
        let size = [1280, 800];
        let rgb = photographic(size);
        let png = encode_rgb_as(size, &rgb, ImageEncoding::PNG, usize::MAX).unwrap();
        let jpeg = encode_rgb_as(size, &rgb, ImageEncoding::JPEG_DEFAULT, usize::MAX).unwrap();
        // Recorded in the delivery report: PNG ≈ several MiB, JPEG q70 a
        // small fraction of it on this synthetic gradient.
        eprintln!("png_bytes={} jpeg_q70_bytes={}", png.len(), jpeg.len());
        assert!(
            jpeg.len() * 4 < png.len(),
            "{} vs {}",
            jpeg.len(),
            png.len()
        );
        let high =
            ImageEncoding::resolve(Some(ImageFormat::Jpeg), Some(95), ImageFormat::Png).unwrap();
        let low =
            ImageEncoding::resolve(Some(ImageFormat::Jpeg), Some(40), ImageFormat::Png).unwrap();
        let high = encode_rgb_as(size, &rgb, high, usize::MAX).unwrap();
        let low = encode_rgb_as(size, &rgb, low, usize::MAX).unwrap();
        assert!(low.len() < jpeg.len() && jpeg.len() < high.len());
    }

    #[test]
    fn jpeg_limits_quality_layout_and_budget_fail_closed() {
        let rgb = photographic([64, 64]);
        let bad = ImageEncoding {
            format: ImageFormat::Jpeg,
            quality: Some(10),
        };
        assert_eq!(
            encode_rgb_as([64, 64], &rgb, bad, usize::MAX)
                .unwrap_err()
                .code,
            "invalid_image_quality"
        );
        assert_eq!(
            encode_rgb_as([64, 64], &rgb[1..], ImageEncoding::JPEG_DEFAULT, usize::MAX)
                .unwrap_err()
                .code,
            "encoding_source_layout"
        );
        assert_eq!(
            encode_rgb_as([64, 64], &rgb, ImageEncoding::JPEG_DEFAULT, 64)
                .unwrap_err()
                .code,
            "image_size_limit"
        );
        assert_eq!(
            encode_rgb_as(
                [70_000, 1],
                &vec![0; 210_000],
                ImageEncoding::JPEG_DEFAULT,
                usize::MAX
            )
            .unwrap_err()
            .code,
            "image_dimension_limit"
        );
    }

    #[test]
    fn transcode_keeps_png_bytes_exact_and_converts_jpeg_on_request() {
        let size = [96, 48];
        let rgb = photographic(size);
        let png = encode_rgb(size, &rgb).unwrap();
        assert_eq!(
            transcode_png(&png, ImageEncoding::PNG, usize::MAX).unwrap(),
            png
        );
        assert_eq!(
            transcode_png(&png, ImageEncoding::PNG, 16)
                .unwrap_err()
                .code,
            "png_size_limit"
        );
        let jpeg = transcode_png(&png, ImageEncoding::JPEG_DEFAULT, usize::MAX).unwrap();
        assert_eq!(decode_jpeg(&jpeg).0, size);
        assert!(transcode_png(b"not png", ImageEncoding::JPEG_DEFAULT, usize::MAX).is_err());
    }
}
