//! Progressive cross-platform (macOS + Windows) compaction applied ONLY when
//! `computer.targets` (including `presentation`) exceeds the 16 KiB budget.
//! Never touches unknown/future adapters, and preserves every ID, permission
//! boolean, fault/error field (`error`, `last_error`, `last_error_detail`,
//! `reason`, `code`), divergent `service_process_status`, capability status,
//! and full raw payload in `computer.result`.
use serde_json::{Map, Value, json};

#[path = "targets_budget_tiers.rs"]
mod tiers;

#[derive(Clone, Copy, PartialEq, Eq)]
enum AdapterKind {
    Unspecified,
    KnownNative,
    Unknown,
}

fn classify_adapter(v: Option<&Value>) -> AdapterKind {
    match v {
        None | Some(Value::Null) => AdapterKind::Unspecified,
        Some(Value::String(s))
            if matches!(s.as_str(), "rust-macos-native" | "rust-windows-native") =>
        {
            AdapterKind::KnownNative
        }
        // Any unknown string OR non-string JSON value (number/bool/object/array) is unknown.
        Some(_) => AdapterKind::Unknown,
    }
}

fn has_unknown_adapter(v: &Value) -> bool {
    match v {
        Value::Object(map) => {
            if classify_adapter(map.get("adapter")) == AdapterKind::Unknown {
                return true;
            }
            map.values().any(has_unknown_adapter)
        }
        Value::Array(arr) => arr.iter().any(has_unknown_adapter),
        _ => false,
    }
}

fn is_fault_key(k: &str) -> bool {
    if k == "ax_error_preserved" {
        return false;
    }
    matches!(
        k,
        "reason" | "code" | "reconnect_failure" | "original_failure"
    ) || k
        .split('_')
        .any(|tok| matches!(tok, "error" | "errors" | "fault" | "faults"))
}

/// Scoped fault check for `executor_features`: ignores only the static metadata
/// doc string `"unavailable_error"` (e.g. `resolve_view_red_marker_cluster`),
/// keeping `"unavailable_error"` fail-closed everywhere else in `targets`.
fn executor_features_has_fault(v: &Value) -> bool {
    match v {
        Value::Object(map) => map.iter().any(|(k, val)| {
            if k == "unavailable_error" && val.is_string() {
                return false;
            }
            (is_fault_key(k) && is_truthy_fault_value(val))
                || (k == "outcome" && val.as_str() == Some("failed"))
                || executor_features_has_fault(val)
        }),
        Value::Array(arr) => arr.iter().any(executor_features_has_fault),
        _ => false,
    }
}

fn is_truthy_fault_value(val: &Value) -> bool {
    match val {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => {
            n.as_i64() != Some(0) && n.as_u64() != Some(0) && n.as_f64() != Some(0.0)
        }
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(_) => true,
    }
}

fn is_active_fault_entry(k: &str, val: &Value) -> bool {
    (is_fault_key(k) && is_truthy_fault_value(val))
        || (k == "outcome" && val.as_str() == Some("failed"))
        || has_fault_field(val)
}

fn has_fault_field(v: &Value) -> bool {
    match v {
        Value::Object(map) => map.iter().any(|(k, val)| is_active_fault_entry(k, val)),
        Value::Array(arr) => arr.iter().any(has_fault_field),
        _ => false,
    }
}

fn json_bytes(v: &Value) -> usize {
    serde_json::to_vec(v).map_or(usize::MAX, |b| b.len())
}

fn windows_device_ids(data: &Value) -> Vec<String> {
    data.get("devices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let id = d.get("device_id").and_then(Value::as_str)?;
            let state = d.get("state")?;
            if has_unknown_adapter(state) {
                return None;
            }
            let plat = state.get("platform").and_then(Value::as_str)?;
            (plat == "windows").then(|| id.to_owned())
        })
        .collect()
}

fn target_is_known_native(target: &Value, win_devices: &[String]) -> bool {
    let Some(caps) = target.get("capabilities") else {
        return false;
    };
    match classify_adapter(caps.get("adapter")) {
        AdapterKind::KnownNative => true,
        AdapterKind::Unknown => false,
        AdapterKind::Unspecified => {
            caps.get("platform").and_then(Value::as_str) == Some("windows")
                || target
                    .get("target")
                    .and_then(Value::as_str)
                    .is_some_and(|handle| {
                        win_devices.iter().any(|dev| {
                            handle.starts_with(dev.as_str()) && handle[dev.len()..].starts_with(':')
                        })
                    })
        }
    }
}

fn known_native_device_ids(data: &Value, win_devices: &[String]) -> Vec<String> {
    let all_devs: Vec<String> = data
        .get("devices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            d.get("device_id")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    let mut matched = Vec::new();
    let mut blocked_unknown = Vec::new();
    let mut devices_with_targets = Vec::new();
    for target in data
        .get("targets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(handle) = target.get("target").and_then(Value::as_str) else {
            continue;
        };
        let Some(dev) = all_devs
            .iter()
            .filter(|d| handle.starts_with(d.as_str()) && handle[d.len()..].starts_with(':'))
            .max_by_key(|d| d.len())
        else {
            continue;
        };
        if !devices_with_targets.contains(dev) {
            devices_with_targets.push(dev.clone());
        }
        if target
            .get("capabilities")
            .is_some_and(|c| classify_adapter(c.get("adapter")) == AdapterKind::Unknown)
        {
            if !blocked_unknown.contains(dev) {
                blocked_unknown.push(dev.clone());
            }
            continue;
        }
        if target_is_known_native(target, win_devices) && !matched.contains(dev) {
            matched.push(dev.clone());
        }
    }
    matched.retain(|d| !blocked_unknown.contains(d));
    // Locked or unavailable native devices have no `targets[]` entries yet still
    // carry full `devices[*].state`; compact them only when platform is macos/windows,
    // no unknown adapter is declared anywhere in `state`, and `service == "healthy"`
    // or standard native state keys are present.
    for dev_obj in data
        .get("devices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = dev_obj.get("device_id").and_then(Value::as_str) else {
            continue;
        };
        if matched.iter().any(|m| m == id)
            || blocked_unknown.iter().any(|b| b == id)
            || devices_with_targets.iter().any(|d| d == id)
        {
            continue;
        }
        let Some(state) = dev_obj.get("state") else {
            continue;
        };
        let Some(state_obj) = state.as_object() else {
            continue;
        };
        let known_platform = matches!(
            state_obj.get("platform").and_then(Value::as_str),
            Some("macos" | "windows")
        );
        let explicitly_known_or_native_shape = classify_adapter(state_obj.get("adapter"))
            == AdapterKind::KnownNative
            || (!has_unknown_adapter(state)
                && state_obj
                    .get("runtime_status")
                    .and_then(|r| r.get("permissions"))
                    .is_some_and(Value::is_object))
            || (!has_unknown_adapter(state)
                && state_obj.get("availability").and_then(Value::as_str) == Some("unavailable"));
        if known_platform && !has_unknown_adapter(state) && explicitly_known_or_native_shape {
            matched.push(id.to_owned());
        }
    }
    matched
}

fn sync_omitted(data: &mut Value, omitted: &[&'static str]) {
    if let Some(pres) = data.get_mut("presentation").and_then(Value::as_object_mut) {
        pres.insert("omitted_sections".into(), json!(omitted));
    }
}

fn compact_section_object(entry: &Value, pointer: String) -> Value {
    let mut compact = Map::new();
    if let Some(obj) = entry.as_object() {
        for (k, v) in obj {
            let keep_bool = matches!(
                k.as_str(),
                "implemented" | "available" | "authorized" | "enabled" | "visible"
            );
            let keep_fault = is_active_fault_entry(k, v);
            if (keep_bool && !v.is_null()) || keep_fault {
                compact.insert(k.clone(), v.clone());
            }
        }
    }
    compact.insert("details_pointer".into(), Value::String(pointer));
    Value::Object(compact)
}

fn collapse_idle_pointer_feedback(pf: &mut Map<String, Value>, pointer: String) -> bool {
    tiers::collapse_idle_pointer_feedback(pf, pointer, is_active_fault_entry)
}

pub(super) fn compact_over_budget(
    data: &mut Value,
    omitted: &mut Vec<&'static str>,
    budget: usize,
) {
    let win_devices = windows_device_ids(data);
    let known_native_devs = known_native_device_ids(data, &win_devices);
    let mut compacted = false;
    if let Some(devices) = data.get_mut("devices").and_then(Value::as_array_mut) {
        for (didx, device) in devices.iter_mut().enumerate() {
            let Some(dev_obj) = device.as_object_mut() else {
                continue;
            };
            let is_known_dev = dev_obj
                .get("device_id")
                .and_then(Value::as_str)
                .is_some_and(|id| known_native_devs.iter().any(|d| d == id));
            if !is_known_dev {
                continue;
            }
            if let Some(transport) = dev_obj.get("adapter_transport")
                && transport.is_object()
                && !has_fault_field(transport)
            {
                dev_obj.remove("adapter_transport");
                compacted = true;
            }
            let Some(state) = dev_obj.get_mut("state").and_then(Value::as_object_mut) else {
                continue;
            };
            if state.get("recent_operations").is_some_and(Value::is_array) {
                state.remove("recent_operations");
                compacted = true;
            }
            // Collapse `service_process_status` ONLY when it is an exact duplicate of
            // `runtime_status` — preserving both Windows-only process/token fields
            // (`pid`, `user_sid`, `session_id`, `token_privilege`) and any macOS
            // security/TCC/lock/fault divergence.
            if let Some(service) = state.get("service_process_status")
                && service.is_object()
                && state.get("runtime_status") == Some(service)
            {
                state.insert(
                    "service_process_status".into(),
                    json!({"details_pointer": format!("/devices/{didx}/state/service_process_status")}),
                );
                compacted = true;
            }
            let context = state.get("native_context").cloned();
            if let Some(rt) = state
                .get_mut("runtime_status")
                .and_then(Value::as_object_mut)
            {
                if context.is_some() && rt.get("native_context") == context.as_ref() {
                    rt.remove("native_context");
                    compacted = true;
                }
                if rt.get("console").is_some()
                    && rt.get("security_session_id").is_some()
                    && rt.get("context_probe").is_some_and(|p| !has_fault_field(p))
                    && rt.remove("context_probe").is_some()
                {
                    compacted = true;
                }
                if let Some(pm) = rt
                    .get_mut("permissions")
                    .and_then(|p| p.get_mut("permission_model"))
                    .and_then(Value::as_object_mut)
                    && pm.get("note").is_some_and(Value::is_string)
                {
                    pm.remove("note");
                    compacted = true;
                }
                if let Some(pf) = rt
                    .get_mut("pointer_feedback")
                    .and_then(Value::as_object_mut)
                {
                    compacted |= collapse_idle_pointer_feedback(
                        pf,
                        format!("/devices/{didx}/state/runtime_status/pointer_feedback"),
                    );
                }
            }
            if let Some(facts) = state
                .get_mut("live_desktop_facts")
                .and_then(Value::as_object_mut)
            {
                if context.is_some() && facts.get("identity") == context.as_ref() {
                    facts.remove("identity");
                    compacted = true;
                }
                if facts.get("scope").is_some_and(Value::is_string) {
                    facts.remove("scope");
                    compacted = true;
                }
                if let Some(pf) = facts
                    .get_mut("values")
                    .and_then(|v| v.get_mut("pointer_feedback"))
                    .and_then(Value::as_object_mut)
                {
                    compacted |= collapse_idle_pointer_feedback(
                        pf,
                        format!("/devices/{didx}/state/live_desktop_facts/values/pointer_feedback"),
                    );
                }
            }
        }
    }
    if let Some(targets) = data.get_mut("targets").and_then(Value::as_array_mut) {
        for (idx, target) in targets.iter_mut().enumerate() {
            if !target_is_known_native(target, &win_devices) {
                continue;
            }
            let Some(caps) = target
                .get_mut("capabilities")
                .and_then(Value::as_object_mut)
            else {
                continue;
            };
            if let Some(pm) = caps.get_mut("pointer_move").and_then(Value::as_object_mut) {
                for branch in [
                    "background_appkit_experimental",
                    "background_appkit_tracking_experimental",
                    "background_cooperative_tracking_experimental",
                    "background_skylight_experimental",
                    "visible_desktop_system",
                    "foreground_system",
                ] {
                    if let Some(entry) = pm.get_mut(branch)
                        && entry.is_object()
                    {
                        *entry = compact_section_object(
                            entry,
                            format!("/targets/{idx}/capabilities/pointer_move/{branch}"),
                        );
                        compacted = true;
                    }
                }
            }
            compacted |=
                tiers::compact_pointer_click(caps, idx, &is_fault_key, &is_truthy_fault_value);
            for section in [
                "keyboard_preparation",
                "select_window_local",
                "focus_element",
                "local_pixel_grounding",
                "set_text",
                "pointer_feedback",
                "capture_visual",
                "live",
                "pointer_drag",
                "paired_pointer_drag",
                "background_input",
                "background_first_policy",
                "foreground_keyboard",
                "input_contract",
                "input_dispatch",
                "revalidation_timings",
                "window_discovery",
                "window_attachment",
                "window_geometry",
                "semantic_dialog_discovery",
                "semantic_object_identity",
                "visual_only_snapshot",
            ] {
                if let Some(entry) = caps.get_mut(section)
                    && entry.is_object()
                {
                    *entry = compact_section_object(
                        entry,
                        format!("/targets/{idx}/capabilities/{section}"),
                    );
                    compacted = true;
                }
            }
        }
    }
    if compacted {
        omitted.push("/targets/*/capabilities & /devices/*/state secondary sub-details (raw in computer.result)");
        sync_omitted(data, omitted);
    }
    if json_bytes(data) > budget {
        let mut compacted_caps = false;
        if let Some(devices) = data.get_mut("devices").and_then(Value::as_array_mut) {
            for (didx, device) in devices.iter_mut().enumerate() {
                let is_known_dev = device
                    .get("device_id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| known_native_devs.iter().any(|d| d == id));
                if !is_known_dev {
                    continue;
                }
                let Some(state) = device.get_mut("state").and_then(Value::as_object_mut) else {
                    continue;
                };
                if state
                    .get("executor_features")
                    .is_some_and(|ef| ef.is_object() && !executor_features_has_fault(ef))
                {
                    state.insert(
                        "executor_features".into(),
                        json!({"details_pointer": format!("/devices/{didx}/state/executor_features")}),
                    );
                    compacted_caps = true;
                }
                if let Some(arr) = state.get("capabilities").and_then(Value::as_array) {
                    let mut ready_ids = Vec::new();
                    let mut window_req_ids = Vec::new();
                    let mut non_ready = Vec::new();
                    for item in arr {
                        let impl_ok =
                            item.get("implemented").and_then(Value::as_bool) == Some(true);
                        let auth_ok = item.get("authorized").and_then(Value::as_bool) == Some(true);
                        let avail = item.get("available").and_then(Value::as_bool);
                        let reason_val = item.get("reason");
                        let reason_absent = reason_val.is_none_or(Value::is_null);
                        let extra_fault = item.as_object().is_some_and(|obj| {
                            obj.iter()
                                .any(|(k, v)| k != "reason" && is_active_fault_entry(k, v))
                        });
                        if impl_ok
                            && auth_ok
                            && avail == Some(true)
                            && reason_absent
                            && !extra_fault
                            && let Some(id) = item.get("id").and_then(Value::as_str)
                        {
                            ready_ids.push(Value::String(id.to_owned()));
                        } else if impl_ok
                            && auth_ok
                            && avail == Some(false)
                            && reason_val.and_then(Value::as_str)
                                == Some("selected_window_required")
                            && !extra_fault
                            && let Some(id) = item.get("id").and_then(Value::as_str)
                        {
                            window_req_ids.push(Value::String(id.to_owned()));
                        } else {
                            non_ready.push(item.clone());
                        }
                    }
                    if !ready_ids.is_empty() || !window_req_ids.is_empty() {
                        state.insert(
                            "capabilities".into(),
                            json!({
                                "available_tools": ready_ids,
                                "selected_window_required_tools": window_req_ids,
                                "restricted_or_unavailable": non_ready,
                                "details_pointer": format!("/devices/{didx}/state/capabilities"),
                            }),
                        );
                        compacted_caps = true;
                    }
                }
            }
        }
        if compacted_caps {
            omitted.push(
                "/devices/*/state/{capabilities,executor_features} uniform rows summarized (raw in computer.result)",
            );
            sync_omitted(data, omitted);
        }
    }
    if json_bytes(data) > budget {
        let mut trimmed_extra = false;
        if let Some(targets) = data.get_mut("targets").and_then(Value::as_array_mut) {
            for (idx, target) in targets.iter_mut().enumerate() {
                if !target_is_known_native(target, &win_devices) {
                    continue;
                }
                let Some(caps) = target
                    .get_mut("capabilities")
                    .and_then(Value::as_object_mut)
                else {
                    continue;
                };
                let before = caps.len();
                caps.retain(|k, v| {
                    matches!(
                        k.as_str(),
                        "adapter"
                            | "platform"
                            | "permissions"
                            | "control_channels"
                            | "current_foreground"
                            | "lock_state"
                            | "secure_event_input_enabled"
                            | "input_opt_in"
                            | "window_selected"
                            | "unsupported"
                            | "foreground_diagnostics"
                            | "desktop_system_modals"
                    ) || tiers::target_cap_has_active_fault(
                        k,
                        v,
                        &is_fault_key,
                        &is_truthy_fault_value,
                        &is_active_fault_entry,
                    )
                });
                if caps.len() != before {
                    caps.insert(
                        "details_pointer".into(),
                        Value::String(format!("/targets/{idx}/capabilities")),
                    );
                    trimmed_extra = true;
                }
            }
        }
        if trimmed_extra {
            omitted
                .push("/targets/*/capabilities secondary policy detail (raw in computer.result)");
            sync_omitted(data, omitted);
        }
    }
    if json_bytes(data) > budget && tiers::compact_ready_tool_lists(data, &known_native_devs) {
        omitted.push(
            "/devices/*/state/capabilities ready tool lists summarized to counts (raw in computer.result)",
        );
        sync_omitted(data, omitted);
    }
    if super::super::version_drift::compact_for_targets_budget(data, budget, omitted) {
        sync_omitted(data, omitted);
    }
}

#[cfg(test)]
#[path = "targets_budget_tests.rs"]
mod extra_tests;
