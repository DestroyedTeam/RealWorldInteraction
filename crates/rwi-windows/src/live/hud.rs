//! Display-only Live View HUD telemetry recorder and compositor for Windows.
//! Never alters `computer.snapshot` grounding frames or dispatches OS input.
#[cfg(windows)]
use rwi_core::{Intent, Resolved};
use rwi_pointer::live_hud;
#[cfg(windows)]
use rwi_pointer::live_hud::PointerKind;

#[cfg(windows)]
fn sensitive_hint_from_diag(diag: &serde_json::Value, elem_id: Option<&str>) -> Option<String> {
    let id = elem_id?;
    let entry = diag["uia"]["walk"]["details"]
        .as_array()?
        .iter()
        .find(|e| e["element_id"].as_str() == Some(id))?;
    if entry["password"].as_bool() == Some(true) {
        return Some("password".into());
    }
    entry["automation_id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[cfg(windows)]
pub(crate) fn record_intent(
    diag: &serde_json::Value,
    window: &str,
    pid: u32,
    target: &Resolved,
    intent: &Intent,
    value: Option<&str>,
) {
    let diag_hint = sensitive_hint_from_diag(diag, target.scope.element.as_deref());
    let hint = diag_hint.as_deref().or(target.scope.element.as_deref());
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
pub(crate) fn record_set_text(
    diag: &serde_json::Value,
    window: &str,
    pid: u32,
    reference: &Resolved,
    text: &str,
) {
    let diag_hint = sensitive_hint_from_diag(diag, reference.scope.element.as_deref());
    let hint = diag_hint.as_deref().or(reference.scope.element.as_deref());
    live_hud::record_pointer(window, pid, PointerKind::Semantic, reference.point);
    live_hud::record_keyboard(window, pid, vec!["SET".into()], Some(text), hint);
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
    diag: &serde_json::Value,
    reference: &Resolved,
    text: &str,
    res: rwi_core::Result<rwi_core::set_text::SetTextReadback>,
) -> rwi_core::Result<rwi_core::set_text::SetTextReadback> {
    if res.is_ok() {
        record_set_text(
            diag,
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
    diag: &serde_json::Value,
    target: &Resolved,
    intent: &Intent,
    value: Option<&str>,
    res: rwi_core::Result<Option<bool>>,
) -> rwi_core::Result<Option<bool>> {
    if res.is_ok() {
        record_intent(
            diag,
            &target.scope.window,
            target.scope.pid,
            target,
            intent,
            value,
        );
    }
    res
}

pub(crate) const PANEL_MAX_WIDTH: u32 = 400;
pub(crate) const PANEL_MAX_HEIGHT: u32 = 300;
pub(crate) const PANEL_MIN_WIDTH: u32 = 160;
pub(crate) const PANEL_MIN_HEIGHT: u32 = 100;

/// Compute the longest-edge parameter for `rwi_imaging::resize_visual_rgb` so the
/// preview preserves exact source aspect ratio while fitting inside
/// `[PANEL_MAX_WIDTH, PANEL_MAX_HEIGHT]`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn panel_resize_edge(src_size: [u32; 2]) -> u32 {
    let [w, h] = src_size;
    if w == 0 || h == 0 {
        return PANEL_MAX_WIDTH;
    }
    let mw = u64::from(PANEL_MAX_WIDTH);
    let mh = u64::from(PANEL_MAX_HEIGHT);
    let sw = u64::from(w);
    let sh = u64::from(h);
    let edge = if sw * mh >= sh * mw {
        mw.min(sw)
    } else if sh >= sw {
        mh.min(sh)
    } else {
        ((mh * sw) / sh).min(sw)
    };
    (edge as u32).clamp(64, PANEL_MAX_WIDTH.max(PANEL_MAX_HEIGHT))
}

/// Compute aspect-preserving Win32 panel window dimensions `[width, height]`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn panel_window_size(frame_size: [u32; 2]) -> [i32; 2] {
    let [w, h] = frame_size;
    if w == 0 || h == 0 {
        return [280, 180];
    }
    let (mut pw, mut ph) = (w, h);
    if pw > PANEL_MAX_WIDTH || ph > PANEL_MAX_HEIGHT {
        let edge = panel_resize_edge([pw, ph]);
        let longest = pw.max(ph);
        pw = ((u64::from(pw) * u64::from(edge)) / u64::from(longest)).max(1) as u32;
        ph = ((u64::from(ph) * u64::from(edge)) / u64::from(longest)).max(1) as u32;
    }
    [
        pw.clamp(PANEL_MIN_WIDTH, PANEL_MAX_WIDTH) as i32,
        ph.clamp(PANEL_MIN_HEIGHT, PANEL_MAX_HEIGHT) as i32,
    ]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_resize_and_window_size_preserve_landscape_and_portrait_aspect() {
        // Wide Notepad (1794x1020) fits width=400 proportionally
        let np_edge = panel_resize_edge([1794, 1020]);
        assert_eq!(np_edge, 400);
        assert_eq!(panel_window_size([400, 227]), [400, 227]);

        // Portrait Calculator (640x1000) fits height=300 without vertical squash
        let port_edge = panel_resize_edge([640, 1000]);
        assert_eq!(port_edge, 300);
        assert_eq!(panel_window_size([192, 300]), [192, 300]);

        // Mild landscape taller than 4:3 (2426x1878) scales width so height stays <= 300
        let calc_edge = panel_resize_edge([2426, 1878]);
        assert_eq!(calc_edge, 387);
        assert_eq!(panel_window_size([387, 299]), [387, 299]);

        // Oversized portrait passed directly to panel_window_size still scales proportionally
        assert_eq!(panel_window_size([230, 360]), [191, 300]);

        // Small source stays un-upscaled above min bounds; tiny popup clamps cleanly
        assert_eq!(panel_resize_edge([320, 200]), 320);
        assert_eq!(panel_window_size([320, 200]), [320, 200]);
        assert_eq!(panel_resize_edge([40, 30]), 64);
        assert_eq!(panel_window_size([80, 60]), [160, 100]);
    }
}
