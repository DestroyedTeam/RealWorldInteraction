//! Explicit route negotiation is read-only and never retries or claims input.
use super::*;
pub(super) mod focus;

pub(super) fn validate_click_delivery(a: &ClickArgs) -> Result<&'static str, DeviceResult> {
    let action = matches!(
        &a.at,
        ClickTarget::Element {
            action: Some(_),
            ..
        }
    );
    if a.delivery.is_some() && (action || a.click_count != 1 || !a.modifiers.is_empty()) {
        return Err(invalid(
            "Explicit delivery requires click_count=1, no modifiers, and no native action.",
        ));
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

fn is_pre_dispatch_semantic_action_required(result: &DeviceResult) -> bool {
    let receipt = result.data.get("receipt").unwrap_or(&result.data);
    let dispatch = receipt
        .get("dispatch")
        .or_else(|| result.data.get("dispatch"))
        .and_then(Value::as_str);
    let code = receipt
        .get("dispatch_error")
        .and_then(|e| e.get("code"))
        .or_else(|| result.data.get("code"))
        .and_then(Value::as_str);
    code == Some("semantic_action_required")
        && matches!(dispatch, Some("rejected_before_dispatch") | None)
}

fn derive_semantic_action_request_id(request_id: &str) -> String {
    const SUFFIX: &str = ":axpress";
    if request_id.len() + SUFFIX.len() <= 128 {
        format!("{request_id}{SUFFIX}")
    } else {
        let hash = rwi_core::digest(request_id.as_bytes());
        format!("{}-{}{SUFFIX}", &request_id[..80], &hash[..32])
    }
}

pub(super) async fn click<F, Fut>(
    a: ClickArgs,
    device_id: Option<String>,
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
    let mut focus_probe = None;
    let value = if let Some(delivery) = &a.delivery {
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
    let auto_axpress_eligible = a.delivery.is_none()
        && a.click_count == 1
        && a.modifiers.is_empty()
        && matches!(&a.at, ClickTarget::Element { action: None, .. });
    let element_for_axpress = if auto_axpress_eligible {
        match &a.at {
            ClickTarget::Element { frame, element, .. } => Some((frame.clone(), element.clone())),
            ClickTarget::View { .. } => None,
        }
    } else {
        None
    };
    let action = match a.at {
        ClickTarget::Element {
            frame,
            element,
            action,
        } => json!({"frame":frame,"element":element,"intent":intent,"value":value.or(action)}),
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
    let mut result = leased(&a.target, &a.request_id, tool, action, &mut call).await;
    // RWI-TICKET-20261213-023(a): Logical `semantic_only: true` OS dialogs (e.g.
    // macOS Gatekeeper / CoreServicesUIAgent) reject pointer clicks pre-dispatch
    // with `semantic_action_required` (0 native dispatches). For plain element
    // clicks without explicit delivery/modifiers/multi-click, automatically
    // invoke the advertised `AXPress` semantic action using a deterministic
    // derived idempotency key (zero replay on disconnect, zero extra RPC on
    // normal windows, and raw `act_checked` remains fail-closed).
    if let Some((frame, element)) = element_for_axpress
        && is_pre_dispatch_semantic_action_required(&result)
    {
        let retry_request_id = derive_semantic_action_request_id(&a.request_id);
        let axpress_action = json!({
            "frame": frame,
            "element": element,
            "intent": intent,
            "value": "AXPress",
        });
        let mut retry = leased(
            &a.target,
            &retry_request_id,
            tool,
            axpress_action,
            &mut call,
        )
        .await;
        retry.data["auto_semantic_action"] = json!("AXPress");
        result = retry;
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

    #[test]
    fn derived_axpress_request_id_is_deterministic_and_always_valid() {
        let short = derive_semantic_action_request_id("gk-open-1");
        assert_eq!(short, "gk-open-1:axpress");
        assert!(device::valid_id(&short));

        let max_len = "a".repeat(128);
        let derived = derive_semantic_action_request_id(&max_len);
        assert!(derived.len() <= 128);
        assert!(device::valid_id(&derived));
        assert_eq!(derived, derive_semantic_action_request_id(&max_len));
        assert_ne!(derived, max_len);
    }

    #[test]
    fn pre_dispatch_semantic_action_detector_accepts_only_pre_dispatch_semantic_action_required() {
        let nested_pre = DeviceResult {
            is_error: false,
            data: json!({
                "receipt": {
                    "dispatch": "rejected_before_dispatch",
                    "dispatch_error": {"code": "semantic_action_required"}
                }
            }),
            images: vec![],
        };
        assert!(is_pre_dispatch_semantic_action_required(&nested_pre));

        let promoted = DeviceResult {
            is_error: true,
            data: json!({
                "code": "semantic_action_required",
                "dispatch": "rejected_before_dispatch"
            }),
            images: vec![],
        };
        assert!(is_pre_dispatch_semantic_action_required(&promoted));

        let uncertain = DeviceResult {
            is_error: true,
            data: json!({
                "code": "semantic_action_required",
                "dispatch": "uncertain"
            }),
            images: vec![],
        };
        assert!(!is_pre_dispatch_semantic_action_required(&uncertain));

        let other = DeviceResult::error("stale_reference", "observe again");
        assert!(!is_pre_dispatch_semantic_action_required(&other));
    }

    #[tokio::test]
    async fn computer_click_auto_promotes_axpress_on_pre_dispatch_semantic_action_required() {
        let mut seen = Vec::new();
        let res = click(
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
            |tool, args, _write| {
                seen.push((tool, args.clone()));
                async move {
                    match tool {
                        "computer.claim" => DeviceResult::value(json!({"lease": "L1"})),
                        "computer.release" => DeviceResult::value(json!({"released": true})),
                        "computer.act_checked" => {
                            if args.get("value").is_none_or(Value::is_null) {
                                DeviceResult {
                                    is_error: true,
                                    data: json!({
                                        "code": "semantic_action_required",
                                        "dispatch": "rejected_before_dispatch",
                                        "receipt": {
                                            "dispatch": "rejected_before_dispatch",
                                            "dispatch_error": {"code": "semantic_action_required"}
                                        }
                                    }),
                                    images: vec![],
                                }
                            } else {
                                assert_eq!(args["value"], "AXPress");
                                assert_eq!(args["request_id"], "gk-1:axpress");
                                DeviceResult::value(json!({
                                    "dispatch": "returned",
                                    "goal_verified": false
                                }))
                            }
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
            seen.iter()
                .filter(|(t, _)| *t == "computer.act_checked")
                .count(),
            2
        );
    }
}
