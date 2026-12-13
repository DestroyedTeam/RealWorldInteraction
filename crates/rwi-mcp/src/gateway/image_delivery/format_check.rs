//! Pure-Rust structural verification for PNG and JPEG payloads prior to atomic
//! disk persistence (`AUDIT-20261213-029` P2-2): rejects truncated headers,
//! missing PNG `IDAT`/`IEND` chunks, and truncated JPEGs missing `SOS` or `EOI`.
use rwi_core::device::DeviceResult;

pub(super) fn verify_image_dimensions(
    bytes: &[u8],
    mime: &str,
) -> Result<(u32, u32), DeviceResult> {
    match mime {
        "image/png" => parse_png_dimensions(bytes).ok_or_else(|| {
            DeviceResult::error(
                "image_save_failed",
                "PNG structural verification failed (requires valid IHDR, IDAT, and IEND); save_path was not written.",
            )
        }),
        "image/jpeg" => parse_jpeg_dimensions(bytes).ok_or_else(|| {
            DeviceResult::error(
                "image_save_failed",
                "JPEG structural verification failed (requires valid SOF, SOS, and EOI); save_path was not written.",
            )
        }),
        _ => Err(DeviceResult::error(
            "image_save_failed",
            "Unsupported image MIME type for save_path; only image/png and image/jpeg are accepted.",
        )),
    }
}

/// Verify PNG signature + complete chunk chain: first chunk `IHDR` (len 13,
/// positive width/height), at least one `IDAT` chunk, and a terminating `IEND`
/// chunk (len 0) with no truncated chunk.
pub(super) fn parse_png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 8 + 12 + 13 || &bytes[0..8] != SIG {
        return None;
    }
    let mut offset = 8usize;
    let mut dims: Option<(u32, u32)> = None;
    let mut seen_idat = false;
    let mut seen_iend = false;
    let mut first_chunk = true;

    while offset + 12 <= bytes.len() {
        let len = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let chunk_end = data_start.checked_add(len)?.checked_add(4)?;
        if chunk_end > bytes.len() {
            return None;
        }
        if first_chunk {
            if kind != b"IHDR" || len != 13 {
                return None;
            }
            let width = u32::from_be_bytes([
                bytes[data_start],
                bytes[data_start + 1],
                bytes[data_start + 2],
                bytes[data_start + 3],
            ]);
            let height = u32::from_be_bytes([
                bytes[data_start + 4],
                bytes[data_start + 5],
                bytes[data_start + 6],
                bytes[data_start + 7],
            ]);
            if width == 0 || height == 0 {
                return None;
            }
            dims = Some((width, height));
            first_chunk = false;
        } else if kind == b"IDAT" {
            if len > 0 {
                seen_idat = true;
            }
        } else if kind == b"IEND" {
            if len != 0 {
                return None;
            }
            seen_iend = true;
            break;
        }
        offset = chunk_end;
    }

    (seen_idat && seen_iend).then_some(dims?)
}

/// Verify JPEG SOI (`FF D8`), valid SOF marker with positive dimensions, valid
/// SOS (`FF DA`) header after/with SOF, and a valid EOI (`FF D9`) marker
/// terminating the entropy-coded stream.
pub(super) fn parse_jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    let mut dims: Option<(u32, u32)> = None;
    let mut seen_sos = false;

    while i + 1 < bytes.len() {
        while i < bytes.len() && bytes[i] != 0xFF {
            i += 1;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xD9 {
            return None;
        }
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > bytes.len() {
            return None;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            return None;
        }
        if matches!(
            marker,
            0xC0 | 0xC1
                | 0xC2
                | 0xC3
                | 0xC5
                | 0xC6
                | 0xC7
                | 0xC9
                | 0xCA
                | 0xCB
                | 0xCD
                | 0xCE
                | 0xCF
        ) {
            if seg_len < 8 {
                return None;
            }
            let nf = usize::from(bytes[i + 7]);
            if nf == 0 || seg_len != 8 + 3 * nf {
                return None;
            }
            let height = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
            let width = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
            if width == 0 || height == 0 {
                return None;
            }
            dims = Some((width, height));
        } else if marker == 0xDA {
            if seg_len < 8 {
                return None;
            }
            let ns = usize::from(bytes[i + 2]);
            if ns == 0 || seg_len != 6 + 2 * ns {
                return None;
            }
            i += seg_len;
            seen_sos = true;
            break;
        }
        i += seg_len;
    }

    if !seen_sos {
        return None;
    }
    let dims = dims?;
    // Scan entropy-coded payload for at least one entropy byte followed by EOI
    // (`FF D9`), skipping stuffed `FF 00` bytes and restart markers `FF D0..=D7`.
    let mut j = i;
    let mut entropy_bytes = 0usize;
    while j + 1 < bytes.len() {
        if bytes[j] != 0xFF {
            entropy_bytes += 1;
            j += 1;
            continue;
        }
        while j < bytes.len() && bytes[j] == 0xFF {
            j += 1;
        }
        if j >= bytes.len() {
            return None;
        }
        let marker = bytes[j];
        j += 1;
        if marker == 0x00 {
            entropy_bytes += 1;
            continue;
        }
        if (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if marker == 0xD9 {
            return (entropy_bytes > 0).then_some(dims);
        }
        // Progressive JPEGs may carry subsequent DHT/SOS scans before EOI.
        if j + 2 > bytes.len() {
            return None;
        }
        let seg_len = u16::from_be_bytes([bytes[j], bytes[j + 1]]) as usize;
        if seg_len < 2 || j + seg_len > bytes.len() {
            return None;
        }
        if marker == 0xDA {
            if seg_len < 8 {
                return None;
            }
            let ns = usize::from(bytes[j + 2]);
            if ns == 0 || seg_len != 6 + 2 * ns {
                return None;
            }
        }
        j += seg_len;
    }
    None
}
