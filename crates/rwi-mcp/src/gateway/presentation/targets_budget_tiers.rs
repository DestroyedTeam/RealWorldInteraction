//! Helper compaction routines kept separate so `targets_budget.rs` stays well below 600 lines.
use serde_json::{Map, Value, json};

pub(super) fn collapse_idle_pointer_feedback(
    pf: &mut Map<String, Value>,
    pointer: String,
    is_active_fault: impl Fn(&str, &Value) -> bool,
) -> bool {
    if pf.get("visible").and_then(Value::as_bool) == Some(false)
        && !pf.iter().any(|(k, v)| is_active_fault(k, v))
    {
        let mut next = Map::new();
        for keep in ["implemented", "installed", "created", "visible"] {
            if let Some(v) = pf.get(keep) {
                next.insert(keep.into(), v.clone());
            }
        }
        next.insert("details_pointer".into(), Value::String(pointer));
        *pf = next;
        return true;
    }
    false
}

/// Tier-4 compaction (3+ online devices): summarize Tier-2 `available_tools` and
/// `selected_window_required_tools` string arrays into exact counts while preserving
/// `restricted_or_unavailable` verbatim and `details_pointer`.
pub(super) fn compact_ready_tool_lists(data: &mut Value, known_native_devs: &[String]) -> bool {
    let mut compacted = false;
    let Some(devices) = data.get_mut("devices").and_then(Value::as_array_mut) else {
        return false;
    };
    for device in devices.iter_mut() {
        let is_known_dev = device
            .get("device_id")
            .and_then(Value::as_str)
            .is_some_and(|id| known_native_devs.iter().any(|d| d == id));
        if !is_known_dev {
            continue;
        }
        let Some(caps) = device
            .get_mut("state")
            .and_then(|s| s.get_mut("capabilities"))
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        if let Some(avail) = caps
            .remove("available_tools")
            .and_then(|v| v.as_array().map(Vec::len))
        {
            caps.insert("available_tool_count".into(), json!(avail));
            compacted = true;
        }
        if let Some(win_req) = caps
            .remove("selected_window_required_tools")
            .and_then(|v| v.as_array().map(Vec::len))
        {
            caps.insert("selected_window_required_tool_count".into(), json!(win_req));
            compacted = true;
        }
    }
    compacted
}
