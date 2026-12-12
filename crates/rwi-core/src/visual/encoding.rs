//! Transport encoding of model-facing images. Capture and original artifacts
//! stay lossless PNG; this only describes the bytes delivered for viewing.
use crate::{Result, fault};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Lowest accepted JPEG quality; below this small UI text becomes unreadable.
pub const MIN_JPEG_QUALITY: u8 = 40;
/// Highest accepted JPEG quality; above this lossless PNG is the better choice.
pub const MAX_JPEG_QUALITY: u8 = 95;
/// Default JPEG quality for overview screenshots and snapshot previews.
pub const DEFAULT_JPEG_QUALITY: u8 = 70;
/// Default longest edge for model-facing overview/snapshot images.
pub const DEFAULT_OVERVIEW_MAX_EDGE: u32 = 1280;

/// Model-facing image container. `png` is lossless and exact; `jpeg` is a
/// lossy, much smaller overview whose geometry (size/mapping) is unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    #[default]
    Png,
    Jpeg,
}

impl ImageFormat {
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
        }
    }
}

/// A validated delivery encoding. `quality` is meaningful only for JPEG and is
/// reported as `None` for PNG so responses never imply a lossy PNG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ImageEncoding {
    pub format: ImageFormat,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<u8>,
}

impl ImageEncoding {
    pub const PNG: Self = Self {
        format: ImageFormat::Png,
        quality: None,
    };
    pub const JPEG_DEFAULT: Self = Self {
        format: ImageFormat::Jpeg,
        quality: Some(DEFAULT_JPEG_QUALITY),
    };

    /// Resolve optional caller arguments against a path-specific default.
    /// Quality without an explicit or defaulted JPEG format is rejected rather
    /// than silently ignored.
    pub fn resolve(
        format: Option<ImageFormat>,
        quality: Option<u8>,
        default: ImageFormat,
    ) -> Result<Self> {
        let format = format.unwrap_or(default);
        match (format, quality) {
            (ImageFormat::Png, None) => Ok(Self::PNG),
            (ImageFormat::Png, Some(_)) => Err(fault(
                "invalid_image_quality",
                "quality applies only to format=\"jpeg\"; omit it for lossless PNG.",
            )),
            (ImageFormat::Jpeg, quality) => {
                let quality = quality.unwrap_or(DEFAULT_JPEG_QUALITY);
                if !(MIN_JPEG_QUALITY..=MAX_JPEG_QUALITY).contains(&quality) {
                    return Err(fault(
                        "invalid_image_quality",
                        "JPEG quality must be 40..=95 (default 70); use format=\"png\" for exact pixels.",
                    ));
                }
                Ok(Self {
                    format,
                    quality: Some(quality),
                })
            }
        }
    }
    pub fn mime(self) -> &'static str {
        self.format.mime()
    }
}

/// Check the container signature and declared pixel size without decoding.
/// Returns false for any truncated, mismatched or unknown container.
pub fn encoded_image_matches(bytes: &[u8], format: ImageFormat, size: [u32; 2]) -> bool {
    match format {
        ImageFormat::Png => {
            bytes.len() >= 45
                && &bytes[..8] == b"\x89PNG\r\n\x1a\n"
                && &bytes[bytes.len() - 12..] == b"\0\0\0\0IEND\xaeB`\x82"
                && bytes[8..12] == 13u32.to_be_bytes()
                && &bytes[12..16] == b"IHDR"
                && bytes[16..20] == size[0].to_be_bytes()
                && bytes[20..24] == size[1].to_be_bytes()
        }
        ImageFormat::Jpeg => jpeg_frame_size(bytes) == Some(size),
    }
}

/// Walk JPEG marker segments up to the first start-of-frame header.
fn jpeg_frame_size(bytes: &[u8]) -> Option<[u32; 2]> {
    if bytes.len() < 4 || bytes[..2] != [0xff, 0xd8] || bytes[bytes.len() - 2..] != [0xff, 0xd9] {
        return None;
    }
    let mut at = 2usize;
    while at + 4 <= bytes.len() {
        if bytes[at] != 0xff {
            return None;
        }
        let marker = bytes[at + 1];
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if length < 2 || at + 2 + length > bytes.len() {
            return None;
        }
        // SOF0..SOF15 except DHT(C4), JPG(C8) and DAC(CC).
        if (0xc0..=0xcf).contains(&marker) && ![0xc4, 0xc8, 0xcc].contains(&marker) {
            if length < 8 {
                return None;
            }
            let height = u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]);
            let width = u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]);
            return Some([u32::from(width), u32::from(height)]);
        }
        if marker == 0xda {
            return None;
        }
        at += 2 + length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolve_applies_path_defaults_and_quality_bounds() {
        assert_eq!(
            ImageEncoding::resolve(None, None, ImageFormat::Jpeg).unwrap(),
            ImageEncoding::JPEG_DEFAULT
        );
        assert_eq!(
            ImageEncoding::resolve(None, None, ImageFormat::Png).unwrap(),
            ImageEncoding::PNG
        );
        let explicit =
            ImageEncoding::resolve(Some(ImageFormat::Jpeg), Some(40), ImageFormat::Png).unwrap();
        assert_eq!(
            (explicit.mime(), explicit.quality),
            ("image/jpeg", Some(40))
        );
        assert!(ImageEncoding::resolve(None, Some(95), ImageFormat::Jpeg).is_ok());
        for bad in [0, 39, 96, 100] {
            assert_eq!(
                ImageEncoding::resolve(None, Some(bad), ImageFormat::Jpeg)
                    .unwrap_err()
                    .code,
                "invalid_image_quality"
            );
        }
        assert_eq!(
            ImageEncoding::resolve(Some(ImageFormat::Png), Some(70), ImageFormat::Jpeg)
                .unwrap_err()
                .code,
            "invalid_image_quality"
        );
        assert_eq!(
            serde_json::from_value::<ImageFormat>(serde_json::json!("jpeg")).unwrap(),
            ImageFormat::Jpeg
        );
        assert!(serde_json::from_value::<ImageFormat>(serde_json::json!("gif")).is_err());
    }
    #[test]
    fn jpeg_signature_check_reads_frame_header_without_decoding() {
        // SOI, APP0 (len 4), SOF0 (len 11, 8-bit, h=3, w=5, 1 component), EOI.
        let jpeg = [
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00,
            0x03, 0x00, 0x05, 0x01, 0x01, 0x11, 0x00, 0xff, 0xd9,
        ];
        assert!(encoded_image_matches(&jpeg, ImageFormat::Jpeg, [5, 3]));
        assert!(!encoded_image_matches(&jpeg, ImageFormat::Jpeg, [3, 5]));
        assert!(!encoded_image_matches(&jpeg, ImageFormat::Png, [5, 3]));
        assert!(!encoded_image_matches(
            &jpeg[..jpeg.len() - 1],
            ImageFormat::Jpeg,
            [5, 3]
        ));
        assert!(!encoded_image_matches(
            &[0xff, 0xd8, 0xff, 0xd9],
            ImageFormat::Jpeg,
            [1, 1]
        ));
    }
}
