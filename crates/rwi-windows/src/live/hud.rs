//! Display-only Live View HUD telemetry recorder and compositor for Windows.
//! Never alters `computer.snapshot` grounding frames or dispatches OS input.
#[cfg(windows)]
use rwi_core::{Intent, Resolved};
use rwi_pointer::live_hud;
#[cfg(windows)]
use rwi_pointer::live_hud::PointerKind;

#[cfg(windows)]
pub(crate) fn record_intent(
    window: &str,
    pid: u32,
    target: &Resolved,
    intent: &Intent,
    value: Option<&str>,
) {
    let hint = target.scope.element.as_deref();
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

#[cfg(windows)]
pub(crate) fn record_set_text(window: &str, pid: u32, reference: &Resolved, text: &str) {
    live_hud::record_pointer(window, pid, PointerKind::Semantic, reference.point);
    live_hud::record_keyboard(
        window,
        pid,
        vec!["SET".into()],
        Some(text),
        reference.scope.element.as_deref(),
    );
}

#[cfg(windows)]
pub(crate) fn record_hotkey(window: &str, pid: u32, key: &str) {
    let caps = live_hud::parse_hotkey_keycaps(key);
    live_hud::record_keyboard(window, pid, caps, None, None);
}

#[cfg(windows)]
pub(crate) fn tap_hotkey(
    window: &str,
    pid: u32,
    key: &str,
    res: rwi_core::Result<serde_json::Value>,
) -> rwi_core::Result<serde_json::Value> {
    if res.is_ok() {
        record_hotkey(window, pid, key);
    }
    res
}

#[cfg(windows)]
pub(crate) fn tap_set_text(
    reference: &Resolved,
    text: &str,
    res: rwi_core::Result<rwi_core::set_text::SetTextReadback>,
) -> rwi_core::Result<rwi_core::set_text::SetTextReadback> {
    if res.is_ok() {
        record_set_text(
            &reference.scope.window,
            reference.scope.pid,
            reference,
            text,
        );
    }
    res
}

#[cfg(windows)]
pub(crate) fn tap_act(
    window: &str,
    pid: u32,
    target: &Resolved,
    intent: &Intent,
    value: Option<&str>,
    res: rwi_core::Result<Option<bool>>,
) -> rwi_core::Result<Option<bool>> {
    if res.is_ok() {
        record_intent(window, pid, target, intent, value);
    }
    res
}

pub(crate) fn decorate_panel_rgb(
    base_rgb: &[u8],
    size: [u32; 2],
    window: &str,
    pid: u32,
    source_rect: [f64; 4],
    completion: Option<f64>,
) -> Vec<u8> {
    let mut rgb = base_rgb.to_vec();
    let telemetry = live_hud::snapshot_for_window(window, pid);
    live_hud::composite_on_rgb(
        &mut rgb,
        size[0],
        size[1],
        source_rect,
        telemetry.as_ref(),
        completion,
    );
    rgb
}
