//! Known, model-facing targets detail reduction. Immutable raw cache is separate.
//! IDs, permissions, capability booleans/reasons and unexpected values are never
//! shortened, invented or discarded just to satisfy the presentation budget.
use serde_json::Value;

const CAPABILITY_PROSE: &[&str] = &[
    "background_operation",
    "binding_identity",
    "mapping",
    "modal_policy",
    "interruption_coverage",
    "target_scope",
    "scope",
    "selection",
    "revalidation",
    "replacement_or_eviction",
    "meaning",
    "motion_history",
    "point_policy",
    "route",
    "readback",
    "write_budget",
    "ownership",
    "presentation",
    "source",
    "capture_scope",
    "retention",
    "source_space",
    "coordinate_space",
    "sampling_policy",
    "required_destination_readback",
    "receiver_preparation_scope",
    "authentication_requested_scope",
    "window_creation_time_assurance",
    "note",
];

fn omit_exact_object_duplicate(
    object: &mut serde_json::Map<String, Value>,
    redundant: &str,
    canonical: &str,
) -> bool {
    let equal = object.get(canonical).is_some_and(Value::is_object)
        && object.get(redundant) == object.get(canonical);
    if equal {
        object.remove(redundant);
    }
    equal
}
const TRANSPORT_STATISTICS: &[&str] = &[
    "authenticated_connections",
    "describe_reconnect_attempts",
    "describe_reconnect_successes",
    "keepalive_connections",
    "last_describe_reconnect",
    "pool_invalidations",
    "replies_validated",
    "request_writes_started",
    "retired_returns_discarded",
    "reused_checkouts",
];
const DOCUMENTED_BRANCHES: &[&str] = &[
    "background_input",
    "receiver_preparation",
    "capture_visual",
    "focus_element",
    "select_window_local",
    "foreground_activation",
    "foreground_keyboard",
    "live",
    "explicit_additional_visual_windows",
    "local_pixel_grounding",
    "paired_pointer_drag",
    "pointer_drag",
    "pointer_move",
    "background_appkit_experimental",
    "background_skylight_experimental",
    "foreground_system",
    "explicit_delta",
    "semantic_dialog_discovery",
    "semantic_object_identity",
    "visual_only_snapshot",
    "window_attachment",
    "window_discovery",
    "visible_desktop_system",
    "keyboard_preparation",
    "permission_model",
    "permissions",
];
fn native_capability_prose(value: &mut Value) -> bool {
    let Some(object) = value.as_object_mut() else {
        return false;
    };
    let before = object.len();
    object.retain(|key, value| !(CAPABILITY_PROSE.contains(&key.as_str()) && value.is_string()));
    let mut omitted = before != object.len();
    for (key, value) in object.iter_mut() {
        // Future/custom nested policy, arrays, values, identity tuples and native
        // coordinate objects are not documented prose sections; leave them exact.
        if DOCUMENTED_BRANCHES.contains(&key.as_str()) {
            omitted |= native_capability_prose(value);
        }
    }
    omitted
}

// Only these exact native documentation strings are delayed to the existing raw
// result_ref. Capability state, syntax examples, bounds and unknown values stay inline.
const KNOWN_POLICY_DETAIL: &[(&str, &str)] = &[
    (
        "/atomicity",
        "pre/post validation; neither CGEventPost nor property equality proves the business goal",
    ),
    (
        "/background_input/foreground_transition_scope",
        "no explicit system-frontmost request; not target AppKit key/order preservation",
    ),
    (
        "/background_input/receiver_preparation/keyboard",
        "legacy AppKit activation when inactive after payload/focus validation",
    ),
    (
        "/local_pixel_grounding/evidence",
        "stable textured local bitmap patch plus native input checks",
    ),
    (
        "/paired_pointer_drag/delivery",
        "initiating PID/window addressed; native drag manager owns destination routing",
    ),
    (
        "/paired_pointer_drag/endpoint_authority",
        "two independently resolved input targets; same native desktop/shared lease",
    ),
    (
        "/pointer_move/background_appkit_tracking_experimental/registration",
        "caller must establish exact currently registered legacy owner/tag/process/window lifetime",
    ),
    (
        "/pointer_move/background_appkit_tracking_experimental/scope",
        "experimental registered legacy owner calibration only; not generic modern tracking/tooltip",
    ),
    (
        "/pointer_move/background_cooperative_tracking_experimental/mutual_peer",
        "kernel PID + audit token/pidversion + native process birth, repeated before execution",
    ),
    (
        "/pointer_move/background_cooperative_tracking_experimental/registration_lifetime",
        "owner UI reservation; caller integration must defer close/reparent/remove while busy",
    ),
    (
        "/pointer_move/background_cooperative_tracking_experimental/route",
        "native-authenticated cooperative owner; synchronous owner-main-thread NSApplication.sendEvent",
    ),
    (
        "/pointer_move/foreground_system/goal_verification",
        "independent; not guaranteed tracking or tooltip",
    ),
    (
        "/pointer_move/foreground_system/requires",
        "fresh grounded reference + shared input lease + exact current foreground + idle HID + existing post/listen permissions",
    ),
    (
        "/recovery",
        "read-only HID + combined session resource state, requiring listen-event preflight and agent idle writer proof",
    ),
    (
        "/select_window_local/kind_support",
        "fresh exact per-kind settable status required; Main is not a Key fallback",
    ),
    (
        "/semantic_object_identity/identity",
        "retained type-checked AXUIElement plus CFEqual window/object identity and non-reused serial; not attribute hash alone",
    ),
    (
        "/set_text/readback",
        "two full retained-object CFString reads; no DOM or typing claim",
    ),
    (
        "/set_text/semantics",
        "entire current ordinary plain CFString replacement; empty clears",
    ),
    (
        "/text_input",
        "only the exact focused, explicitly classified non-secure AX text element; unknown classifications remain unavailable",
    ),
    (
        "/visual_only_snapshot/capture",
        "exact bound CGWindowID/PID via ScreenCaptureKit",
    ),
    (
        "/visual_only_snapshot/trigger",
        "exact AXWindows read CannotComplete after bounded settle, explicitly unsupported/no-value, or complete unambiguous AX search with no match",
    ),
];

fn native_known_policy_detail(value: &mut Value) -> bool {
    let mut omitted = false;
    for &(pointer, expected) in KNOWN_POLICY_DETAIL {
        let (parent, key) = pointer.rsplit_once('/').expect("static JSON pointer");
        let Some(object) = value.pointer_mut(parent).and_then(Value::as_object_mut) else {
            continue;
        };
        if object.get(key).and_then(Value::as_str) == Some(expected) {
            object.remove(key);
            omitted = true;
        }
    }
    omitted
}

pub(super) fn project_known_fields(data: &mut Value, omitted: &mut Vec<&'static str>) {
    let native_bindings: Vec<(String, Value)> = data
        .get("targets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|target| {
            target["capabilities"]["adapter"].as_str() == Some("rust-macos-native")
                && target["identity"].is_object()
        })
        .filter_map(|target| {
            Some((
                target["target"].as_str()?.to_owned(),
                target["identity"].clone(),
            ))
        })
        .collect();
    // Preserve the legacy targets omission declaration, including empty peers.
    let mut repeated_targets = data.get("devices").is_some_and(Value::is_array);
    let mut transport = false;
    let mut recent = false;
    let mut repeated_status = false;
    let mut repeated_context = false;
    if let Some(devices) = data.get_mut("devices").and_then(Value::as_array_mut) {
        for device in devices {
            let Some(device) = device.as_object_mut() else {
                continue;
            };
            if let Some(state) = device.get_mut("state").and_then(Value::as_object_mut) {
                // This was already omitted by the legacy formatter for all peers.
                repeated_targets |= state.remove("targets").is_some();
            }
            let known_native = device.get("state").is_some_and(|state| {
                let (Some(device_id), Some(instance), Some(context)) = (
                    device.get("device_id").and_then(Value::as_str),
                    state.get("instance").and_then(Value::as_str),
                    state.get("native_context").filter(|v| v.is_object()),
                ) else {
                    return false;
                };
                let prefix = format!("{device_id}:{instance}:");
                !device_id.is_empty()
                    && !instance.is_empty()
                    && state.get("device_id").and_then(Value::as_str) == Some(device_id)
                    && state.get("platform").and_then(Value::as_str) == Some("macos")
                    && native_bindings.iter().any(|(target, identity)| {
                        target.starts_with(&prefix) && identity == context
                    })
            });
            // Unknown/future adapters and legacy text-only fixtures keep their
            // previous structured shape; nicknames are not native provenance.
            if !known_native {
                continue;
            }
            // Connection pool statistics are diagnostics, not device authority.
            if let Some(stats) = device
                .get_mut("adapter_transport")
                .and_then(Value::as_object_mut)
            {
                let before = stats.len();
                stats.retain(|key, _| !TRANSPORT_STATISTICS.contains(&key.as_str()));
                transport |= before != stats.len();
                if stats.is_empty() {
                    device.remove("adapter_transport");
                }
            }
            let Some(state) = device.get_mut("state").and_then(Value::as_object_mut) else {
                continue;
            };
            if state.get("recent_operations").is_some_and(Value::is_array) {
                state.remove("recent_operations");
                recent = true;
            }
            // Conflicting, null or future status shapes stay visible. Only exact
            // object equality permits one redundant service status to disappear.
            repeated_status |=
                omit_exact_object_duplicate(state, "service_process_status", "runtime_status");
            let context = state
                .get("native_context")
                .filter(|v| v.is_object())
                .cloned();
            if let Some(runtime) = state
                .get_mut("runtime_status")
                .and_then(Value::as_object_mut)
                && context
                    .as_ref()
                    .is_some_and(|c| runtime.get("native_context") == Some(c))
            {
                runtime.remove("native_context");
                repeated_context = true;
            }
        }
    }
    if repeated_targets {
        omitted.push("/devices/*/state/targets (see /targets)");
    }
    if transport {
        omitted.push("/devices/*/adapter_transport");
    }
    if recent {
        omitted.push("/devices/*/state/recent_operations");
    }
    if repeated_status {
        omitted.push("/devices/*/state/service_process_status (exact duplicate of runtime_status)");
    }
    if repeated_context {
        omitted.push("/devices/*/state/runtime_status/native_context (exact duplicate of state/native_context)");
    }

    let mut prose = false;
    if let Some(targets) = data.get_mut("targets").and_then(Value::as_array_mut) {
        for target in targets {
            let Some(caps) = target.get_mut("capabilities") else {
                continue;
            };
            // No inference from nickname/platform or unknown future adapters.
            if caps.get("adapter").and_then(Value::as_str) != Some("rust-macos-native") {
                continue;
            }
            prose |= native_capability_prose(caps);
            prose |= native_known_policy_detail(caps);
        }
    }
    if prose {
        omitted.push("/targets/*/capabilities documented native prose (raw in computer.result)");
    }
    hoist_active_target_handles(data);
}

/// Place a compact handle summary under `active_targets` (alphabetically before
/// `devices` and `targets`) so target handles stay at the very top of compact output.
pub(super) fn hoist_active_target_handles(data: &mut Value) {
    let Some(targets) = data.get("targets").and_then(Value::as_array) else {
        return;
    };
    let summary: Vec<Value> = targets
        .iter()
        .filter_map(|entry| {
            let handle = entry.get("target").and_then(Value::as_str)?;
            let device_id = handle.split(':').next().unwrap_or("");
            let adapter = entry
                .get("capabilities")
                .and_then(|c| c.get("adapter"))
                .and_then(Value::as_str);
            Some(serde_json::json!({
                "device_id": device_id,
                "target": handle,
                "adapter": adapter,
            }))
        })
        .collect();
    if !summary.is_empty()
        && let Some(obj) = data.as_object_mut()
    {
        obj.insert("active_targets".into(), Value::Array(summary));
    }
}

/// When a known native targets response still exceeds the 16 KiB presentation budget,
/// collapse verbose experimental/secondary capability sub-trees and duplicate runtime probes
/// to `{implemented, available, details_pointer}` while keeping every ID, permission boolean,
/// device capability status, and full raw payload intact in `computer.result`.
pub(super) fn compact_over_budget_experimental_caps(
    data: &mut Value,
    omitted: &mut Vec<&'static str>,
) -> bool {
    let mut compacted = false;
    if let Some(devices) = data.get_mut("devices").and_then(Value::as_array_mut) {
        for (didx, device) in devices.iter_mut().enumerate() {
            let Some(state) = device.get_mut("state").and_then(Value::as_object_mut) else {
                continue;
            };
            if state.get("platform").and_then(Value::as_str) != Some("macos") {
                continue;
            }
            if let Some(rt) = state
                .get_mut("runtime_status")
                .and_then(Value::as_object_mut)
            {
                if rt.get("console").is_some()
                    && rt.get("security_session_id").is_some()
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
            }
            let context = state.get("native_context").cloned();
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
                    && pf.get("visible").and_then(Value::as_bool) == Some(false)
                    && pf.get("created").and_then(Value::as_bool) == Some(false)
                {
                    let implemented = pf.get("implemented").cloned().unwrap_or(Value::Null);
                    let installed = pf.get("installed").cloned().unwrap_or(Value::Null);
                    *pf = serde_json::json!({
                        "implemented": implemented,
                        "installed": installed,
                        "visible": false,
                        "details_pointer": format!("/devices/{didx}/state/live_desktop_facts/values/pointer_feedback"),
                    })
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                    compacted = true;
                }
            }
        }
    }
    let Some(targets) = data.get_mut("targets").and_then(Value::as_array_mut) else {
        if compacted {
            omitted.push("/targets/*/capabilities & /devices/*/state secondary sub-details (raw in computer.result)");
        }
        return compacted;
    };
    for (idx, target) in targets.iter_mut().enumerate() {
        let Some(caps) = target
            .get_mut("capabilities")
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        if caps.get("adapter").and_then(Value::as_str) != Some("rust-macos-native") {
            continue;
        }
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
                    let implemented = entry.get("implemented").cloned().unwrap_or(Value::Null);
                    let available = entry.get("available").cloned().unwrap_or(Value::Null);
                    *entry = serde_json::json!({
                        "implemented": implemented,
                        "available": available,
                        "details_pointer": format!("/targets/{idx}/capabilities/pointer_move/{branch}"),
                    });
                    compacted = true;
                }
            }
        }
        for section in [
            "keyboard_preparation",
            "select_window_local",
            "focus_element",
            "local_pixel_grounding",
            "set_text",
            "pointer_feedback",
            "capture_visual",
            "live",
        ] {
            if let Some(entry) = caps.get_mut(section)
                && entry.is_object()
            {
                let mut compact = serde_json::Map::new();
                if let Some(v) = entry.get("implemented") {
                    compact.insert("implemented".into(), v.clone());
                }
                if let Some(v) = entry.get("available") {
                    compact.insert("available".into(), v.clone());
                }
                compact.insert(
                    "details_pointer".into(),
                    Value::String(format!("/targets/{idx}/capabilities/{section}")),
                );
                *entry = Value::Object(compact);
                compacted = true;
            }
        }
    }
    if compacted {
        omitted.push("/targets/*/capabilities & /devices/*/state secondary sub-details (raw in computer.result)");
    }
    compacted
}
