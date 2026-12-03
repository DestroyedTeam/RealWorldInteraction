//! Read-only macOS `AXExtrasMenuBar` (`NSStatusItem` / `LSUIElement`) discovery probe.
//! Never activates apps, clicks status items, or requests OS permissions.
use super::super::{Cf, ax_rect, ffi};
use serde_json::{Value, json};

const MAX_EXTRAS_ITEMS: usize = 16;

/// Probe read-only `AXExtrasMenuBar` status items for a pinned same-UID PID.
/// Returns `Value::Null` when no extras menu bar is exposed or AX is untrusted.
pub(crate) fn menubar_extras_probe(pid: u32) -> Value {
    if pid == 0 || pid > i32::MAX as u32 || unsafe { ffi::AXIsProcessTrusted() } == 0 {
        return Value::Null;
    }
    let Ok(app) = (unsafe { Cf::owned(ffi::AXUIElementCreateApplication(pid as i32)) }) else {
        return Value::Null;
    };
    unsafe {
        ffi::AXUIElementSetMessagingTimeout(app.0, 0.05);
    }
    let Ok(bar) = app.attr("AXExtrasMenuBar") else {
        return json!({"present": false, "items": []});
    };
    let Ok(children_val) = bar.attr("AXChildren") else {
        return json!({"present": true, "items": []});
    };
    let Ok(children) = (unsafe { ffi::array(children_val.0, MAX_EXTRAS_ITEMS) }) else {
        return json!({"present": true, "items": []});
    };
    let mut items = Vec::with_capacity(children.len());
    for item in children {
        let role = item.attr("AXRole").ok().and_then(|v| v.string().ok());
        let title = item.attr("AXTitle").ok().and_then(|v| v.string().ok());
        let description = item
            .attr("AXDescription")
            .ok()
            .and_then(|v| v.string().ok());
        let bounds = ax_rect(&item).ok().map(|r| [r.x, r.y, r.w, r.h]);
        items.push(json!({
            "role": role,
            "title": title,
            "description": description,
            "bounds": bounds,
        }));
    }
    json!({"present": true, "items": items})
}
