//! Explicit route negotiation is read-only and never retries or claims input.
use super::*;
pub(super) mod focus;

fn normalize_click_delivery(
    a: &ClickArgs,
) -> Result<Option<rwi_core::ClickDeliveryOptions>, DeviceResult> {
    let Some(mut delivery) = a.delivery.clone() else {
        return Ok(None);
    };
    if let rwi_core::ClickDeliveryOptions::ForegroundSystem {
        expected_foreground,
        click_count,
        modifiers,
    } = &mut delivery
    {
        if a.click_count != 1 {
            if *click_count != 1 && *click_count != a.click_count {
                return Err(invalid(
                    "Conflicting click_count between top-level click arguments and foreground_system delivery.",
                ));
            }
            *click_count = a.click_count;
        }
        if !a.modifiers.is_empty() {
            if !modifiers.is_empty() {
                let mut left = a.modifiers.clone();
                let mut right = modifiers.clone();
                left.sort_unstable();
                left.dedup();
                right.sort_unstable();
                right.dedup();
                if left != right {
                    return Err(invalid(
                        "Conflicting modifiers between top-level click arguments and foreground_system delivery.",
                    ));
                }
            }
            *modifiers = a.modifiers.clone();
        }
        expected_foreground
            .validate()
            .map_err(|e| DeviceResult::error(&e.code, &e.next_step))?;
    }
    delivery
        .validate()
        .map_err(|e| DeviceResult::error(&e.code, &e.next_step))?;
    Ok(Some(delivery))
}

pub(super) fn validate_click_delivery(a: &ClickArgs) -> Result<&'static str, DeviceResult> {
    let action = matches!(
        &a.at,
        ClickTarget::Element {
            action: Some(_),
            ..
        }
    );
    if let Some(delivery) = &a.delivery {
        if action {
            return Err(invalid(
                "Explicit delivery cannot be combined with a native AX action.",
            ));
        }
        if delivery.requires_foreground() {
            if !(1..=3).contains(&a.click_count) {
                return Err(invalid("click_count must be 1..=3."));
            }
            let _ = normalize_click_delivery(a)?;
            return Ok("click");
        }
        if a.click_count != 1 || !a.modifiers.is_empty() {
            return Err(invalid(
                "Explicit delivery requires click_count=1, no modifiers, and no native action.",
            ));
        }
    }
    click_intent(a.click_count, action, !a.modifiers.is_empty())
}

fn click_capability(
    a: &ClickArgs,
    device_id: &str,
    tool: &str,
    result: &DeviceResult,
) -> Result<(), DeviceResult> {
    let unavailable = || {
        DeviceResult::error(
            "capability_unavailable",
            "The exact macOS target/peer does not advertise explicit click delivery; no lease, input or fallback.",
        )
    };
    let devices: Vec<_> = result.data["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["device_id"] == device_id)
        .collect();
    if devices.len() != 1 {
        return Err(unavailable());
    }
    let device = devices[0];
    if device["is_error"] == true {
        return Err(DeviceResult {
            is_error: true,
            data: device["state"].clone(),
            images: vec![],
        });
    }
    let state = &device["state"];
    let tools: Vec<_> = state["capabilities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["id"] == tool)
        .collect();
    let authorized =
        tools.len() == 1 && tools[0]["implemented"] == true && tools[0]["authorized"] == true;
    if device["is_error"] != false
        || state["platform"] != "macos"
        || !authorized
        || state["executor_features"]["click_delivery_options"]["implemented"] != true
    {
        return Err(unavailable());
    }
    let targets: Vec<_> = result.data["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["target"] == a.target)
        .collect();
    if targets.len() != 1 {
        return Err(unavailable());
    }
    let capabilities = &targets[0]["capabilities"];
    if capabilities["window_selected"] != true {
        return Err(unavailable());
    }
    a.delivery
        .as_ref()
        .ok_or_else(unavailable)?
        .require_capability(capabilities)
        .map_err(|error| DeviceResult::error(&error.code, &error.next_step))
}

#[cfg(test)]
pub(super) async fn click<F, Fut>(a: ClickArgs, device_id: Option<String>, call: F) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    click_with_semantic_action(a, device_id, None, call).await
}

pub(super) async fn click_with_semantic_action<F, Fut>(
    a: ClickArgs,
    device_id: Option<String>,
    auto_semantic_action: Option<&'static str>,
    mut call: F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let intent = match validate_click_delivery(&a) {
        Ok(intent) => intent,
        Err(error) => return error,
    };
    let requested_delivery = a.delivery.as_ref().map(|delivery| delivery.delivery_name());
    let touch_requested = matches!(
        &a.delivery,
        Some(
            rwi_core::ClickDeliveryOptions::BackgroundPublicAppkitExperimental {
                mouse_subtype: rwi_core::ClickMouseSubtype::Touch,
                ..
            }
        )
    );
    let factory_source_requested = a
        .delivery
        .as_ref()
        .is_some_and(rwi_core::ClickDeliveryOptions::uses_appkit_factory_source);
    let tool = if matches!(&a.at, ClickTarget::Element { .. }) {
        "computer.act_checked"
    } else {
        "computer.act"
    };
    let normalized_delivery = match normalize_click_delivery(&a) {
        Ok(delivery) => delivery,
        Err(error) => return error,
    };
    let mut focus_probe = None;
    let value = if let Some(delivery) = &normalized_delivery {
        if a.target.is_empty() || !device::valid_id(&a.request_id) {
            return invalid("Use an exact target and stable request_id.");
        }
        let Some(device_id) = device_id else {
            return DeviceResult::error(
                "device_unknown",
                "No selected peer for explicit click delivery.",
            );
        };
        let inspected = call("computer.targets", json!({"device_id":device_id}), false).await;
        if inspected.is_error {
            return inspected;
        }
        if let Err(error) = click_capability(&a, &device_id, tool, &inspected) {
            return error;
        }
        focus_probe = focus::Probe::from_preflight(&inspected, &device_id, &a.target);
        match serde_json::to_string(delivery) {
            Ok(value) => Some(value),
            Err(_) => return invalid("Cannot encode explicit click delivery."),
        }
    } else if a.click_count == 3 || !a.modifiers.is_empty() {
        match rwi_core::ClickGestureOptions::new(a.click_count, a.modifiers.clone())
            .and_then(|opts| opts.to_click_value())
        {
            Ok(encoded) => encoded,
            Err(error) => return DeviceResult::error(&error.code, &error.next_step),
        }
    } else {
        None
    };
    let used_auto_semantic = a.delivery.is_none()
        && a.click_count == 1
        && a.modifiers.is_empty()
        && matches!(&a.at, ClickTarget::Element { action: None, .. })
        && auto_semantic_action.is_some();
    let action = match a.at {
        ClickTarget::Element {
            frame,
            element,
            action,
        } => {
            let resolved_value = value
                .or(action)
                .or_else(|| used_auto_semantic.then(|| auto_semantic_action.unwrap().to_owned()));
            json!({"frame":frame,"element":element,"intent":intent,"value":resolved_value})
        }
        ClickTarget::View {
            view_id,
            x,
            y,
            red_marker_cluster,
        } => {
            if !x.is_finite() || !y.is_finite() {
                return invalid("Coordinates must be finite.");
            }
            let resolved = call(
                "computer.resolve_view",
                view_resolution_args(&a.target, &view_id, x, y, red_marker_cluster),
                false,
            )
            .await;
            if resolved.is_error {
                return resolved;
            }
            let mut action = json!({"reference":resolved.data["reference"],"intent":intent});
            if let Some(value) = value {
                action["value"] = json!(value);
            }
            action
        }
    };
    // Single lease, single `act_checked`, caller's exact `request_id` (no multi-phase
    // retry or derived request IDs; preserves durable no-replay guarantees).
    let mut result = leased(&a.target, &a.request_id, tool, action, &mut call).await;
    if let Some(semantic_action) = auto_semantic_action.filter(|_| used_auto_semantic) {
        result.data["auto_semantic_action"] = json!(semantic_action);
    }
    if let Some(probe) = focus_probe.filter(|probe| probe.needs_post(&result)) {
        // The action has already returned and released its lease. Observation
        // failure must never turn into input replay, restoration or fallback.
        let after = call(
            "computer.targets",
            json!({"device_id":probe.device_id()}),
            false,
        )
        .await;
        result.data["focus_observation"] = probe.finish(&after);
    }
    if let Some(requested_delivery) = requested_delivery {
        result.data["requested_delivery"] = json!(requested_delivery);
        result.data["goal_verified"] = json!(false);
        if factory_source_requested {
            result.data["requested_event_source"] = json!("appkit_factory");
        }
        if touch_requested {
            result.data["requested_mouse_subtype"] = json!("touch");
        }
    }
    result
}

#[cfg(test)]
mod semantic_action_tests {
    use super::*;

    #[tokio::test]
    async fn single_lease_single_act_checked_uses_original_request_id_for_semantic_only_axpress() {
        let mut seen = Vec::new();
        let res = click_with_semantic_action(
            ClickArgs {
                target: "mac-host:gatekeeper".into(),
                request_id: "gk-1".into(),
                at: ClickTarget::Element {
                    frame: "frame-1".into(),
                    element: "ax-open-btn".into(),
                    action: None,
                },
                click_count: 1,
                modifiers: vec![],
                delivery: None,
            },
            Some("mac-host".into()),
            Some("AXPress"),
            |tool, args, _write| {
                seen.push((tool, args.clone()));
                async move {
                    match tool {
                        "computer.claim" => DeviceResult::value(json!({"lease": "L1"})),
                        "computer.release" => DeviceResult::value(json!({"released": true})),
                        "computer.act_checked" => {
                            assert_eq!(args["value"], "AXPress");
                            assert_eq!(args["request_id"], "gk-1");
                            DeviceResult::value(json!({
                                "dispatch": "returned",
                                "goal_verified": false
                            }))
                        }
                        other => panic!("unexpected tool {other}"),
                    }
                }
            },
        )
        .await;
        assert!(!res.is_error, "{res:?}");
        assert_eq!(res.data["dispatch"], "returned");
        assert_eq!(res.data["auto_semantic_action"], "AXPress");
        assert_eq!(
            seen.iter().filter(|(t, _)| *t == "computer.claim").count(),
            1
        );
        assert_eq!(
            seen.iter()
                .filter(|(t, _)| *t == "computer.act_checked")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn normal_window_click_without_auto_semantic_action_never_retries_on_error() {
        let mut seen = Vec::new();
        let res = click_with_semantic_action(
            ClickArgs {
                target: "mac-host:normal".into(),
                request_id: "norm-1".into(),
                at: ClickTarget::Element {
                    frame: "frame-1".into(),
                    element: "ax-btn".into(),
                    action: None,
                },
                click_count: 1,
                modifiers: vec![],
                delivery: None,
            },
            Some("mac-host".into()),
            None,
            |tool, args, _write| {
                seen.push((tool, args.clone()));
                async move {
                    match tool {
                        "computer.claim" => DeviceResult::value(json!({"lease": "L1"})),
                        "computer.release" => DeviceResult::value(json!({"released": true})),
                        "computer.act_checked" => {
                            assert!(args["value"].is_null());
                            DeviceResult::error("semantic_action_required", "explicit action")
                        }
                        other => panic!("unexpected tool {other}"),
                    }
                }
            },
        )
        .await;
        assert!(res.is_error);
        assert_eq!(res.data["code"], "semantic_action_required");
        assert!(res.data.get("auto_semantic_action").is_none());
        assert_eq!(
            seen.iter()
                .filter(|(t, _)| *t == "computer.act_checked")
                .count(),
            1
        );
    }
}
