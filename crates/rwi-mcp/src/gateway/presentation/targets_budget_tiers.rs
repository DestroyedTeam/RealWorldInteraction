//! Helper compaction routines kept separate so `targets_budget.rs` stays well below 600 lines.
use serde_json::{Map, Value, json};

fn pointer_feedback_has_degraded_state(pf: &Map<String, Value>) -> bool {
    if pf.get("stopped").and_then(Value::as_bool) == Some(true) {
        return true;
    }
    if let Some(cs) = pf.get("capture_state").and_then(Value::as_object)
        && (cs
            .get("resource_release_uncertain")
            .and_then(Value::as_bool)
            == Some(true)
            || cs.get("visibility_known").and_then(Value::as_bool) == Some(false))
    {
        return true;
    }
    false
}

pub(super) fn compact_section_object(
    entry: &Value,
    pointer: String,
    is_active_fault: impl Fn(&str, &Value) -> bool,
) -> Value {
    let mut compact = Map::new();
    if let Some(obj) = entry.as_object() {
        for (k, v) in obj {
            let keep_bool = matches!(
                k.as_str(),
                "implemented" | "available" | "authorized" | "enabled" | "visible"
            );
            let keep_fault = is_active_fault(k, v);
            if (keep_bool && !v.is_null()) || keep_fault {
                compact.insert(k.clone(), v.clone());
            }
        }
    }
    compact.insert("details_pointer".into(), Value::String(pointer));
    Value::Object(compact)
}

pub(super) fn collapse_idle_pointer_feedback(
    pf: &mut Map<String, Value>,
    pointer: String,
    is_active_fault: impl Fn(&str, &Value) -> bool,
) -> bool {
    if pf.get("visible").and_then(Value::as_bool) == Some(false)
        && !pointer_feedback_has_degraded_state(pf)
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

const MODALS_OMITTED_NOTE: &str = "/devices/*/state/live_desktop_facts/values/desktop_system_modals bounded to fit 16 KiB budget (raw in computer.result)";

/// Progressive over-budget compaction for `devices[*].state.live_desktop_facts.values.desktop_system_modals`
/// (`AUDIT-20261213-024` P1-3, `AUDIT-20261213-026` P1-1): accounts for the `omitted_sections` note
/// BEFORE deciding whether Stage 1 fits `<= budget`, preserving highest-priority modals first while
/// never sacrificing fault fields or `version_drift_warnings`.
pub(super) fn compact_desktop_system_modals_for_budget(
    data: &mut Value,
    known_native_devs: &[String],
    budget: usize,
    omitted: &mut Vec<&'static str>,
) -> bool {
    let mut compacted = false;
    // Stage 1: cap each device to top-2 highest-priority modals without bulky title/rectangle fields.
    if let Some(devices) = data.get_mut("devices").and_then(Value::as_array_mut) {
        for (didx, device) in devices.iter_mut().enumerate() {
            let is_known = device
                .get("device_id")
                .and_then(Value::as_str)
                .is_some_and(|id| known_native_devs.iter().any(|d| d == id));
            if !is_known {
                continue;
            }
            let Some(values) = device
                .get_mut("state")
                .and_then(|s| s.get_mut("live_desktop_facts"))
                .and_then(|f| f.get_mut("values"))
                .and_then(Value::as_object_mut)
            else {
                continue;
            };
            let Some(arr) = values
                .get("desktop_system_modals")
                .and_then(Value::as_array)
            else {
                continue;
            };
            if arr.is_empty() {
                continue;
            }
            let total = arr.len();
            let slim: Vec<Value> = arr
                .iter()
                .take(2)
                .map(|m| {
                    let mut obj = Map::new();
                    for k in [
                        "window",
                        "pid",
                        "owner_name",
                        "interruption_class",
                        "requires_human_action",
                        "recommended_action",
                        "display",
                        "semantic_only",
                    ] {
                        if let Some(v) = m.get(k) {
                            obj.insert(k.into(), v.clone());
                        }
                    }
                    Value::Object(obj)
                })
                .collect();
            values.insert("desktop_system_modals".into(), Value::Array(slim));
            if total > 2 {
                values.insert("desktop_system_modals_omitted".into(), json!(total - 2));
            }
            values.insert(
                "desktop_system_modals_details_pointer".into(),
                Value::String(format!(
                    "/devices/{didx}/state/live_desktop_facts/values/desktop_system_modals"
                )),
            );
            compacted = true;
        }
    }
    if compacted {
        if !omitted.contains(&MODALS_OMITTED_NOTE) {
            omitted.push(MODALS_OMITTED_NOTE);
        }
        if let Some(pres) = data.get_mut("presentation").and_then(Value::as_object_mut) {
            pres.insert("omitted_sections".into(), json!(omitted));
        }
    }
    if serde_json::to_vec(data).map_or(usize::MAX, |b| b.len()) <= budget {
        return compacted;
    }
    // Stage 2: summarize to compact count + highest-priority severity + details_pointer.
    if let Some(devices) = data.get_mut("devices").and_then(Value::as_array_mut) {
        for (didx, device) in devices.iter_mut().enumerate() {
            let is_known = device
                .get("device_id")
                .and_then(Value::as_str)
                .is_some_and(|id| known_native_devs.iter().any(|d| d == id));
            if !is_known {
                continue;
            }
            let Some(values) = device
                .get_mut("state")
                .and_then(|s| s.get_mut("live_desktop_facts"))
                .and_then(|f| f.get_mut("values"))
                .and_then(Value::as_object_mut)
            else {
                continue;
            };
            let Some((arr_len, requires_human, top_owner, top_class)) = values
                .get("desktop_system_modals")
                .and_then(Value::as_array)
                .map(|arr| {
                    let top = arr.first();
                    (
                        arr.len(),
                        arr.iter().any(|m| m["requires_human_action"] == true),
                        top.and_then(|m| m.get("owner_name"))
                            .cloned()
                            .unwrap_or(Value::Null),
                        top.and_then(|m| m.get("interruption_class"))
                            .cloned()
                            .unwrap_or(Value::Null),
                    )
                })
            else {
                continue;
            };
            let omitted = values
                .remove("desktop_system_modals_omitted")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            let count = arr_len + omitted;
            values.remove("desktop_system_modals_details_pointer");
            values.insert(
                "desktop_system_modals".into(),
                json!({
                    "count": count,
                    "requires_human_action": requires_human,
                    "top_owner": top_owner,
                    "top_class": top_class,
                    "details_pointer": format!("/devices/{didx}/state/live_desktop_facts/values/desktop_system_modals")
                }),
            );
            compacted = true;
        }
    }
    compacted
}

/// Tier-4 compaction (over-budget fallback, e.g. 3+ online devices): summarize Tier-2
/// `available_tools` and `selected_window_required_tools` string arrays into exact counts
/// while preserving non-array values, `restricted_or_unavailable` verbatim, and `details_pointer`.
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
            .get("available_tools")
            .and_then(Value::as_array)
            .map(Vec::len)
        {
            caps.remove("available_tools");
            caps.insert("available_tool_count".into(), json!(avail));
            compacted = true;
        }
        if let Some(win_req) = caps
            .get("selected_window_required_tools")
            .and_then(Value::as_array)
            .map(Vec::len)
        {
            caps.remove("selected_window_required_tools");
            caps.insert("selected_window_required_tool_count".into(), json!(win_req));
            compacted = true;
        }
    }
    compacted
}

const POINTER_CLICK_BRANCHES: &[&str] = &[
    "background_skylight_experimental",
    "background_skylight_appkit_experimental",
    "background_public_appkit_experimental",
    "background_public_appkit_zero_number_experimental",
    "foreground_system",
];

/// Scoped fault check for `pointer_click` (`RWI-TICKET-20261213-021`,
/// `AUDIT-20261213-020` P1-3): experimental macOS `pointer_click` routes emit
/// informational `"reason"` strings when healthy (`available: true`), whereas
/// real SPI/factory/input degradation is expressed ONLY via `available: false`
/// plus `"reason"`. Ignore `"reason"` ONLY when `available == Some(true)` on
/// the same object; preserve every degraded branch (`available != Some(true)`)
/// and real fault key fail-closed.
pub(super) fn pointer_click_has_fault(
    v: &Value,
    is_fault_key: &impl Fn(&str) -> bool,
    is_truthy: &impl Fn(&Value) -> bool,
) -> bool {
    match v {
        Value::Object(map) => {
            let branch_healthy = map.get("available").and_then(Value::as_bool) == Some(true);
            map.iter().any(|(k, val)| {
                if k == "reason" && val.is_string() && branch_healthy {
                    return false;
                }
                (is_fault_key(k) && is_truthy(val))
                    || (k == "outcome" && val.as_str() == Some("failed"))
                    || pointer_click_has_fault(val, is_fault_key, is_truthy)
            })
        }
        Value::Array(arr) => arr
            .iter()
            .any(|item| pointer_click_has_fault(item, is_fault_key, is_truthy)),
        _ => false,
    }
}

/// Tier-1 compaction for `targets[*].capabilities.pointer_click` (`RWI-TICKET-20261213-021`,
/// `AUDIT-20261213-020` P1-3): preserves capability flags (`implemented`, `available`,
/// `mouse_subtypes`, `event_sources`) and any real fault fields; strips `"reason"`
/// ONLY when `available == Some(true)` so degraded branches retain their exact
/// `"reason"` diagnostic verbatim.
pub(super) fn compact_pointer_click(
    caps: &mut Map<String, Value>,
    target_idx: usize,
    is_fault_key: &impl Fn(&str) -> bool,
    is_truthy: &impl Fn(&Value) -> bool,
) -> bool {
    let Some(pc) = caps.get_mut("pointer_click").and_then(Value::as_object_mut) else {
        return false;
    };
    let mut compacted = false;
    for branch in POINTER_CLICK_BRANCHES {
        let Some(entry) = pc.get_mut(*branch) else {
            continue;
        };
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let branch_healthy = obj.get("available").and_then(Value::as_bool) == Some(true);
        let mut next = Map::new();
        for (k, v) in obj {
            let keep_reason = k == "reason" && !branch_healthy && is_truthy(v);
            if matches!(
                k.as_str(),
                "implemented" | "available" | "mouse_subtypes" | "event_sources"
            ) || keep_reason
                || (k != "reason"
                    && ((is_fault_key(k) && is_truthy(v))
                        || (k == "outcome" && v.as_str() == Some("failed"))
                        || pointer_click_has_fault(v, is_fault_key, is_truthy)))
            {
                next.insert(k.clone(), v.clone());
            }
        }
        next.insert(
            "details_pointer".into(),
            Value::String(format!(
                "/targets/{target_idx}/capabilities/pointer_click/{branch}"
            )),
        );
        *entry = Value::Object(next);
        compacted = true;
    }
    compacted
}

pub(super) fn target_cap_has_active_fault(
    k: &str,
    v: &Value,
    is_fault_key: &impl Fn(&str) -> bool,
    is_truthy: &impl Fn(&Value) -> bool,
    is_active_fault: &impl Fn(&str, &Value) -> bool,
) -> bool {
    if k == "pointer_click" {
        return pointer_click_has_fault(v, is_fault_key, is_truthy);
    }
    is_active_fault(k, v)
}
