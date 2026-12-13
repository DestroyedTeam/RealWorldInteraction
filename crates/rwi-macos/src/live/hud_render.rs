//! Display-only Live View HUD compositor and input-intent telemetry recorder for macOS.
//! Never alters `computer.snapshot` grounding frames or dispatches OS input.
use rwi_core::{Intent, Resolved, VisualCapture};
use rwi_pointer::live_hud::{self, PointerKind};

pub(crate) fn tap_hotkey(
    window: &str,
    pid: u32,
    key: &str,
    res: rwi_core::Result<serde_json::Value>,
) -> rwi_core::Result<serde_json::Value> {
    if res.is_ok() {
        live_hud::record_keyboard(window, pid, live_hud::parse_hotkey_keycaps(key), None, None);
    }
    res
}

/// Record a dispatched macOS input intent into the shared Live HUD telemetry hub.
pub(crate) fn record_intent(
    window: &str,
    pid: u32,
    target: &Resolved,
    intent: &Intent,
    value: Option<&str>,
    element_hint: Option<&str>,
) {
    let hint = element_hint.or(target.scope.element.as_deref());
    match intent {
        Intent::Click => {
            let kind = if target.native_action.is_some() {
                PointerKind::Semantic
            } else {
                PointerKind::Click
            };
            live_hud::record_pointer(window, pid, kind, target.point);
        }
        Intent::DoubleClick => {
            live_hud::record_pointer(window, pid, PointerKind::DoubleClick, target.point)
        }
        Intent::ContextMenu => {
            live_hud::record_pointer(window, pid, PointerKind::RightClick, target.point)
        }
        Intent::MovePointer => {
            live_hud::record_pointer(window, pid, PointerKind::Hover, target.point)
        }
        Intent::Scroll => live_hud::record_scroll(window, pid, target.point),
        Intent::Drag(path) => {
            let mut pts = Vec::with_capacity(path.waypoints.len());
            for wp in &path.waypoints {
                pts.push([
                    target.point[0] + wp.offset[0],
                    target.point[1] + wp.offset[1],
                ]);
            }
            live_hud::record_drag(window, pid, &pts);
        }
        Intent::DragBetween(_) => {
            live_hud::record_pointer(window, pid, PointerKind::Drag, target.point);
        }
        Intent::Text => {
            live_hud::record_pointer(window, pid, PointerKind::Semantic, target.point);
            live_hud::record_keyboard(window, pid, vec!["TYPE".into()], value, hint);
        }
        Intent::KeyChord => {
            live_hud::record_pointer(window, pid, PointerKind::Semantic, target.point);
            if let Some(key) = value {
                let caps = live_hud::parse_hotkey_keycaps(key);
                live_hud::record_keyboard(window, pid, caps, None, hint);
            }
        }
    }
}

const LIVE_JPEG_QUALITY: f64 = 0.68;

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImageDestinationLossyCompressionQuality: crate::ffi::Ref;
    fn CGImageSourceCreateWithData(
        data: crate::ffi::Ref,
        options: crate::ffi::Ref,
    ) -> crate::ffi::Ref;
    fn CGImageSourceCreateImageAtIndex(
        isrc: crate::ffi::Ref,
        index: usize,
        options: crate::ffi::Ref,
    ) -> crate::ffi::Ref;
    fn CGImageDestinationCreateWithData(
        data: crate::ffi::Ref,
        uttype: crate::ffi::Ref,
        count: usize,
        options: crate::ffi::Ref,
    ) -> crate::ffi::Ref;
    fn CGImageDestinationAddImage(
        idst: crate::ffi::Ref,
        image: crate::ffi::Ref,
        properties: crate::ffi::Ref,
    );
    fn CGImageDestinationFinalize(idst: crate::ffi::Ref) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataCreate(allocator: crate::ffi::Ref, bytes: *const u8, length: isize)
    -> crate::ffi::Ref;
    fn CFDataCreateMutable(allocator: crate::ffi::Ref, capacity: isize) -> crate::ffi::Ref;
    fn CFDataGetLength(the_data: crate::ffi::Ref) -> isize;
    fn CFDataGetBytePtr(the_data: crate::ffi::Ref) -> *const u8;
    fn CFDictionaryCreate(
        allocator: crate::ffi::Ref,
        keys: *const crate::ffi::Ref,
        values: *const crate::ffi::Ref,
        num_values: isize,
        key_callbacks: *const std::ffi::c_void,
        value_callbacks: *const std::ffi::c_void,
    ) -> crate::ffi::Ref;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
}

fn encode_cgimage_jpeg(
    cg_image: crate::ffi::Ref,
    quality: f64,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    use core_foundation::{base::TCFType, number::CFNumber, string::CFString};
    let out = unsafe { crate::ffi::Cf::owned(CFDataCreateMutable(std::ptr::null(), 0)).ok()? };
    let uttype = CFString::from_static_string("public.jpeg");
    let dest = unsafe {
        crate::ffi::Cf::owned(CGImageDestinationCreateWithData(
            out.0,
            uttype.as_concrete_TypeRef().cast(),
            1,
            std::ptr::null(),
        ))
        .ok()?
    };
    let q_num = CFNumber::from(quality);
    let keys = [unsafe { kCGImageDestinationLossyCompressionQuality }];
    let vals = [q_num.as_concrete_TypeRef().cast::<std::ffi::c_void>() as crate::ffi::Ref];
    let props = unsafe {
        crate::ffi::Cf::owned(CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            vals.as_ptr(),
            1,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        ))
        .ok()?
    };
    unsafe {
        CGImageDestinationAddImage(dest.0, cg_image, props.0);
        if !CGImageDestinationFinalize(dest.0) {
            return None;
        }
        let len = usize::try_from(CFDataGetLength(out.0)).ok()?;
        if len == 0 || len > max_bytes {
            return None;
        }
        let ptr = CFDataGetBytePtr(out.0);
        if ptr.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(ptr, len).to_vec())
    }
}

fn transcode_png_to_jpeg(png_bytes: &[u8], quality: f64, max_bytes: usize) -> Option<Vec<u8>> {
    let len = isize::try_from(png_bytes.len()).ok()?;
    let cf_data = unsafe {
        crate::ffi::Cf::owned(CFDataCreate(std::ptr::null(), png_bytes.as_ptr(), len)).ok()?
    };
    let src = unsafe {
        crate::ffi::Cf::owned(CGImageSourceCreateWithData(cf_data.0, std::ptr::null())).ok()?
    };
    let img = unsafe {
        crate::ffi::Cf::owned(CGImageSourceCreateImageAtIndex(src.0, 0, std::ptr::null())).ok()?
    };
    encode_cgimage_jpeg(img.0, quality, max_bytes)
}

fn encode_rgba_to_jpeg(
    width: u32,
    height: u32,
    rgba: &[u8],
    quality: f64,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    use core_graphics::{
        color_space::CGColorSpace,
        context::CGContext,
        image::{CGImageAlphaInfo, CGImageByteOrderInfo},
    };
    use foreign_types::ForeignType;
    let (w, h) = (width as usize, height as usize);
    let expected = w.checked_mul(h)?.checked_mul(4)?;
    if rgba.len() != expected {
        return None;
    }
    let color = CGColorSpace::create_device_rgb();
    let mut ctx = CGContext::create_bitmap_context(
        None,
        w,
        h,
        8,
        w * 4,
        &color,
        CGImageAlphaInfo::CGImageAlphaNoneSkipLast as u32
            | CGImageByteOrderInfo::CGImageByteOrder32Big as u32,
    );
    ctx.data().copy_from_slice(rgba);
    let cg_image = ctx.create_image()?;
    encode_cgimage_jpeg(cg_image.as_ptr().cast(), quality, max_bytes)
}

/// Prepare a display-only Live preview frame (JPEG q68 via native Apple ImageIO) with optional
/// HUD compositing (virtual cursor, click ripple, drag trail, keyboard HUD, completion glow).
/// When no HUD overlay is active, skips HUD compositing and transcodes straight to JPEG q68
/// (avoiding redundant PNG->RGBA->PNG re-encoding). Falls back to `None` (keep raw PNG) if
/// JPEG encoding fails or is not smaller than the input PNG.
pub(crate) fn decorate_live_capture(
    capture: &VisualCapture,
    completion: Option<f64>,
) -> Option<Vec<u8>> {
    let source_rect = [
        f64::from(capture.source_rect.x),
        f64::from(capture.source_rect.y),
        f64::from(capture.source_rect.width),
        f64::from(capture.source_rect.height),
    ];
    decorate_png(
        &capture.png,
        &capture.window.window,
        capture.window.pid,
        source_rect,
        completion,
    )
}

pub(crate) fn decorate_png(
    png_bytes: &[u8],
    window: &str,
    pid: u32,
    source_rect: [f64; 4],
    completion: Option<f64>,
) -> Option<Vec<u8>> {
    let telemetry = live_hud::snapshot_for_window(window, pid);
    let max_bytes = rwi_core::live_image::MAX_LIVE_IMAGE_BYTES;
    if telemetry.is_none() && completion.is_none() {
        let jpeg = transcode_png_to_jpeg(png_bytes, LIVE_JPEG_QUALITY, max_bytes)?;
        return (jpeg.len() < png_bytes.len()).then_some(jpeg);
    }
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder.read_info().ok()?;
    let buf_size = reader.output_buffer_size()?;
    if buf_size > 32 * 1024 * 1024 {
        return None;
    }
    let mut pixels = vec![0u8; buf_size];
    let info = reader.next_frame(&mut pixels).ok()?;
    if info.bit_depth != png::BitDepth::Eight || info.width == 0 || info.height == 0 {
        return None;
    }
    let data = &mut pixels[..info.buffer_size()];
    let rgba_buf: Vec<u8>;
    let rgba: &[u8] = match info.color_type {
        png::ColorType::Rgba => {
            live_hud::composite_on_rgba(
                data,
                info.width,
                info.height,
                source_rect,
                telemetry.as_ref(),
                completion,
            );
            data
        }
        png::ColorType::Rgb => {
            live_hud::composite_on_rgb(
                data,
                info.width,
                info.height,
                source_rect,
                telemetry.as_ref(),
                completion,
            );
            let mut out = Vec::with_capacity((info.width as usize) * (info.height as usize) * 4);
            for px in data.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            rgba_buf = out;
            &rgba_buf
        }
        _ => return None,
    };
    if let Some(jpeg) =
        encode_rgba_to_jpeg(info.width, info.height, rgba, LIVE_JPEG_QUALITY, max_bytes)
    {
        return Some(jpeg);
    }
    let mut out = Vec::with_capacity(png_bytes.len() + 4096);
    {
        let mut encoder = png::Encoder::new(&mut out, info.width, info.height);
        encoder.set_color(info.color_type);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(data).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decorate_png_emits_compact_jpeg_with_and_without_hud_overlay() {
        let (w, h) = (256u32, 192u32);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        let mut state: u32 = 0x1234_5678;
        for _ in 0..(w * h * 3) {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            rgb.push((state & 0xff) as u8);
        }
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, w, h);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&rgb).unwrap();
        }
        // No HUD overlay -> transcodes straight to smaller JPEG q68 via Apple ImageIO.
        let no_hud = decorate_png(&png, "cgwindow:999001", 999001, [0., 0., 256., 192.], None)
            .expect("compact jpeg expected for noisy desktop frame");
        assert_eq!(
            rwi_core::live_image::validate_live_image_bytes(&no_hud, [w, h]),
            Some("image/jpeg")
        );
        assert!(no_hud.len() < png.len());

        // Active completion HUD -> composites once and emits JPEG q68 (no PNG #2).
        let with_hud = decorate_png(
            &png,
            "cgwindow:999001",
            999001,
            [0., 0., 256., 192.],
            Some(0.5),
        )
        .expect("hud jpeg expected");
        assert_eq!(
            rwi_core::live_image::validate_live_image_bytes(&with_hud, [w, h]),
            Some("image/jpeg")
        );
    }
}
