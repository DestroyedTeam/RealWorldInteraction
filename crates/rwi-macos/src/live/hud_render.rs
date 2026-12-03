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

/// Composite Live View virtual cursor / virtual keyboard / completion animation onto a display-only
/// copy of a Live preview PNG. Returns `None` on unsupported PNG layouts so callers keep raw PNG.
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
    let telemetry = live_hud::snapshot_for_window(window, pid);
    let data = &mut pixels[..info.buffer_size()];
    match info.color_type {
        png::ColorType::Rgb => {
            live_hud::composite_on_rgb(
                data,
                info.width,
                info.height,
                source_rect,
                telemetry.as_ref(),
                completion,
            );
        }
        png::ColorType::Rgba => {
            live_hud::composite_on_rgba(
                data,
                info.width,
                info.height,
                source_rect,
                telemetry.as_ref(),
                completion,
            );
        }
        _ => return None,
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
