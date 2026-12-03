//! Offscreen CoreGraphics/AppKit raster and coordinate placement helpers for the macOS pointer HUD.
use core_graphics::{
    color_space::CGColorSpace,
    context::CGContext,
    image::{CGImageAlphaInfo, CGImageByteOrderInfo},
};
use foreign_types::ForeignType;
use objc2::{
    msg_send,
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

pub(super) const SIZE_PT: f64 = rwi_pointer::SIZE as f64;
pub(super) const HOTSPOT_PT: f64 = rwi_pointer::CENTER as f64;

pub(super) fn sprite_rect() -> NSRect {
    NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(SIZE_PT, SIZE_PT))
}

/// Effective dpi from the window's actual screen backing scale. Read after the
/// window is ordered onto the target display so Retina rasters stay 1:1.
pub(super) unsafe fn window_dpi(window: *mut AnyObject) -> u32 {
    let scale: f64 = unsafe { msg_send![window, backingScaleFactor] };
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    (96.0 * scale)
        .round()
        .clamp(96.0, f64::from(rwi_pointer::MAX_DPI)) as u32
}

/// Convert a global top-left desktop point into a Cocoa frame origin so the
/// fixed lens hotspot lands exactly on the point.
pub(super) fn cocoa_origin(point: [f64; 2]) -> Option<[f64; 2]> {
    let primary = core_graphics::display::CGDisplay::main().bounds();
    cocoa_origin_with_height(point, primary.size.height)
}

pub(super) fn cocoa_origin_with_height(point: [f64; 2], height: f64) -> Option<[f64; 2]> {
    if !height.is_finite() || height <= 0.0 || !point.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some([point[0] - HOTSPOT_PT, height - point[1] - HOTSPOT_PT])
}

fn display_work_rect(point: [f64; 2]) -> Option<[f64; 4]> {
    let displays = crate::native::displays().ok()?;
    let d = displays
        .iter()
        .find(|d| {
            point[0] >= d.rect.x
                && point[0] <= d.rect.x + d.rect.w
                && point[1] >= d.rect.y
                && point[1] <= d.rect.y + d.rect.h
        })
        .or_else(|| displays.first())?;
    Some([d.rect.x, d.rect.y, d.rect.x + d.rect.w, d.rect.y + d.rect.h])
}

/// Rasterize one material frame into the layer contents. The lens hotspot is
/// the raster center; `"RWI"` and live `(x,y)` coordinates sit at bottom-right.
pub(super) unsafe fn present(
    layer: *mut AnyObject,
    cache: &mut Option<(u32, rwi_pointer::material::Material)>,
    dpi: u32,
    frame: rwi_pointer::motion::Frame,
    point: Option<[f64; 2]>,
    opacity: f64,
) -> std::result::Result<(), String> {
    unsafe {
        if cache
            .as_ref()
            .is_none_or(|(cached_dpi, _)| *cached_dpi != dpi)
        {
            let material = rwi_pointer::material::Material::new(
                dpi,
                rwi_pointer::material::Style::default(),
                rwi_pointer::material::Label::fallback(dpi),
            );
            *cache = Some((dpi, material));
        }
        let material = &cache.as_ref().expect("material cached").1;
        let raster = rwi_pointer::raster_size(dpi);
        let (label_offset, coords) = match point {
            Some(pt) => {
                let off = rwi_pointer::coords::badge_offset(pt, display_work_rect(pt), 1.0);
                (
                    [f64::from(off[0]), f64::from(off[1])],
                    Some([pt[0].round() as i32, pt[1].round() as i32]),
                )
            }
            None => ([14.0, 14.0], None),
        };
        let bgra = material.raster_with_coords(frame, label_offset, coords, 1.0);
        if bgra.len() != raster * raster * 4 {
            return Err("material raster size mismatch".into());
        }
        let color = CGColorSpace::create_device_rgb();
        let mut context = CGContext::create_bitmap_context(
            None,
            raster,
            raster,
            8,
            raster * 4,
            &color,
            CGImageAlphaInfo::CGImageAlphaPremultipliedFirst as u32
                | CGImageByteOrderInfo::CGImageByteOrder32Little as u32,
        );
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), context.data().as_mut_ptr(), bgra.len());
        let image = context
            .create_image()
            .ok_or("CGImage unavailable for the material raster")?;
        let contents = image.as_ptr() as *mut AnyObject;
        let _: () = msg_send![layer, setContentsScale: f64::from(dpi) / 96.0];
        let _: () = msg_send![layer, setOpacity: opacity.clamp(0.0, 1.0) as f32];
        let _: () = msg_send![layer, setContents: contents];
        Ok(())
    }
}

pub(super) unsafe fn create_window(
    dpi: u32,
    cache: &mut Option<(u32, rwi_pointer::material::Material)>,
) -> std::result::Result<(*mut AnyObject, *mut AnyObject), String> {
    unsafe {
        let window_class = AnyClass::get(c"NSWindow").ok_or("NSWindow unavailable")?;
        let view_class = AnyClass::get(c"NSView").ok_or("NSView unavailable")?;
        let color_class = AnyClass::get(c"NSColor").ok_or("NSColor unavailable")?;
        let rect = sprite_rect();
        let allocated: *mut AnyObject = msg_send![window_class, alloc];
        let window: *mut AnyObject = msg_send![
            allocated,
            initWithContentRect: rect,
            styleMask: 0usize,
            backing: 2usize,
            defer: false
        ];
        if window.is_null() {
            return Err("NSWindow init returned null".into());
        }
        let title = NSString::from_str("Real World Interaction AI Cursor");
        let _: () = msg_send![window, setTitle: &*title];
        let _: () = msg_send![window, setOpaque: false];
        let _: () = msg_send![window, setHasShadow: false];
        let _: () = msg_send![window, setIgnoresMouseEvents: true];
        let _: () = msg_send![window, setLevel: 1000i64];
        let _: () = msg_send![window, setCollectionBehavior: 1usize | 16 | 256];
        let clear: *mut AnyObject = msg_send![color_class, clearColor];
        let _: () = msg_send![window, setBackgroundColor: clear];
        let view_allocated: *mut AnyObject = msg_send![view_class, alloc];
        let view: *mut AnyObject = msg_send![view_allocated, initWithFrame: rect];
        if view.is_null() {
            return Err("NSView init returned null".into());
        }
        let _: () = msg_send![view, setWantsLayer: true];
        let layer: *mut AnyObject = msg_send![view, layer];
        if layer.is_null() {
            return Err("content view has no layer".into());
        }
        present(
            layer,
            cache,
            dpi,
            rwi_pointer::motion::Frame::idle(),
            None,
            1.0,
        )?;
        let _: () = msg_send![window, setContentView: view];
        Ok((window, layer))
    }
}
