//! Precise no-held-input fence classification for semantic AX/UIA mutations.
use super::*;

pub(super) fn needs_execution_input_fence(
    tool: &str,
    writes: bool,
    entered: bool,
    resources_released: bool,
    native_call_pending: bool,
    result: &DeviceResult,
) -> bool {
    if !writes {
        return false;
    }
    let has_nested_receipt = result
        .data
        .get("receipt")
        .and_then(Value::as_object)
        .is_some();
    let is_semantic_exemptible = matches!(
        tool,
        "computer.focus_element" | "computer.select_window_local" | "computer.set_text"
    );
    if !has_nested_receipt && !is_semantic_exemptible {
        return needs_input_fence(writes, entered, resources_released, result);
    }
    if !resources_released
        || native_call_pending
        || result.data["resource_release_uncertain"] == true
        || result
            .data
            .get("cleanup")
            .is_some_and(|v| v["resources_released"] != true)
    {
        return true;
    }
    let mut normalized = result.clone();
    if let Some(receipt) = result.data.get("receipt").and_then(Value::as_object) {
        for key in ["dispatch", "dispatch_error"] {
            if let Some(value) = receipt.get(key) {
                normalized.data[key] = value.clone();
            }
        }
    }
    let returned = normalized.data["dispatch"] == "returned";
    let uncertain = entered && !returned;
    let ordinary = needs_input_fence(writes, entered, resources_released, &normalized);
    let no_held_input = match tool {
        "computer.set_text" => set_text_no_held_input_proof(&normalized),
        "computer.focus_element" => semantic_focus_no_held_input_proof(&normalized),
        "computer.select_window_local" => window_local_no_held_input_proof(&normalized),
        _ => false,
    };
    (uncertain || ordinary) && !no_held_input
}

fn semantic_focus_no_held_input_proof(result: &DeviceResult) -> bool {
    let error = &result.data["dispatch_error"];
    let proof = &error["diagnostic"];
    let before = proof["native_dispatch_count_before"].as_u64();
    let after = proof["native_dispatch_count_after"].as_u64();
    error["code"] == "semantic_focus_unconfirmed"
        && proof["version"] == 1
        && proof["operation_kind"] == "semantic_focus"
        && proof["native_setter_attempts"] == 1
        && proof["native_dispatch_counter_known"] == true
        && proof["native_call_pending"] == false
        && proof["native_resources_released"] == true
        && matches!(
            (proof["api"].as_str(), proof["attribute"].as_str()),
            (Some("AXUIElementSetAttributeValue"), Some("AXFocused"))
                | (
                    Some("IUIAutomationElement::SetFocus"),
                    Some("UIAHasKeyboardFocus")
                )
        )
        && proof["native_setter_attempted"] == true
        && proof["native_status"]
            .as_i64()
            .is_some_and(|status| i32::try_from(status).is_ok())
        && proof["held_input_resources"] == false
        && proof["replay_allowed"] == false
        && before
            .zip(after)
            .is_some_and(|(n, next)| n.checked_add(1) == Some(next))
        && result.data["receipt"]["replay"] == "forbidden"
        && result.data["resource_release_uncertain"] != true
}

fn set_text_no_held_input_proof(result: &DeviceResult) -> bool {
    let error = &result.data["dispatch_error"];
    let proof = &error["diagnostic"];
    let before = proof["native_dispatch_count_before"].as_u64();
    let after = proof["native_dispatch_count_after"].as_u64();
    error["code"] == "set_text_unconfirmed"
        && proof["version"] == 1
        && proof["operation_kind"] == "set_text"
        && proof["native_setter_attempts"] == 1
        && proof["native_dispatch_counter_known"] == true
        && matches!(
            (proof["api"].as_str(), proof["attribute"].as_str()),
            (Some("AXUIElementSetAttributeValue"), Some("AXValue"))
                | (
                    Some("IUIAutomationValuePattern::SetValue"),
                    Some("UIAValue")
                )
        )
        && proof["native_setter_attempted"] == true
        && proof["native_status"]
            .as_i64()
            .is_some_and(|status| i32::try_from(status).is_ok())
        && proof["held_input_resources"] == false
        && proof["replay_allowed"] == false
        && before
            .zip(after)
            .is_some_and(|(n, next)| n.checked_add(1) == Some(next))
        && result.data["receipt"]["replay"] == "forbidden"
        && result.data["resource_release_uncertain"] != true
}

fn window_local_no_held_input_proof(result: &DeviceResult) -> bool {
    let error = &result.data["dispatch_error"];
    let proof = &error["diagnostic"];
    let before = proof["native_dispatch_count_before"].as_u64();
    let after = proof["native_dispatch_count_after"].as_u64();
    let macos_window_local = matches!(
        (proof["kind"].as_str(), proof["attribute"].as_str()),
        (Some("main"), Some("AXMain")) | (Some("key"), Some("AXFocused"))
    ) && proof["native_window_role"] == "AXWindow"
        && proof["api"] == "AXUIElementSetAttributeValue";
    let windows_window_local = proof["kind"] == "key"
        && proof["attribute"] == "UIAHasKeyboardFocus"
        && proof["native_window_role"] == "UIAWindow"
        && proof["api"] == "IUIAutomationElement::SetFocus";
    error["code"] == "window_local_selection_unconfirmed"
        && proof["version"] == 1
        && proof["operation_kind"] == "window_local_selection"
        && (macos_window_local || windows_window_local)
        && proof["native_setter_attempts"] == 1
        && proof["native_dispatch_counter_known"] == true
        && proof["native_call_pending"] == false
        && proof["native_resources_released"] == true
        && proof["native_setter_attempted"] == true
        && proof["native_status"]
            .as_i64()
            .is_some_and(|s| i32::try_from(s).is_ok())
        && proof["held_input_resources"] == false
        && proof["replay_allowed"] == false
        && before
            .zip(after)
            .is_some_and(|(n, next)| n.checked_add(1) == Some(next))
        && result.data["receipt"]["replay"] == "forbidden"
        && result.data["resource_release_uncertain"] != true
}

pub(super) fn needs_input_fence(
    writes: bool,
    entered: bool,
    resources_released: bool,
    result: &DeviceResult,
) -> bool {
    let semantic_without_held_input = result.data["dispatch_error"]["code"]
        == "native_action_unconfirmed"
        && matches!(
            result.data["dispatch_error"]["diagnostic"]["api"].as_str(),
            Some(
                "AXUIElementPerformAction"
                    | "UIAInvokePattern"
                    | "UIATogglePattern"
                    | "UIAExpandCollapsePattern"
                    | "UIASelectionItemPattern"
                    | "UIAScrollItemPattern"
                    | "UIAScrollPattern"
            )
        )
        && result.data["dispatch_error"]["diagnostic"]["held_input_resources"] == false
        && result.data["dispatch_error"]["diagnostic"]["replay_allowed"] == false;
    let preparation = &result.data["dispatch_error"]["diagnostic"]["dispatch_evidence"];
    let preparation_without_requested_input = preparation["version"] == 1
        && preparation["kind"] == "macos_background_preparation_only"
        && preparation["api"] == "CGEventPostToPid"
        && preparation["preparation_event"] == "NSApplicationActivatedEventType"
        && preparation["preparation_events"] == 1
        && preparation["requested_input_events"] == 0
        && preparation["held_input_resources"] == false
        && preparation["replay_allowed"] == false;
    let balanced_sequence_stopped = preparation["version"] == 1
        && preparation["kind"] == "macos_balanced_sequence_stopped"
        && preparation["api"] == "CGEventPostToPid"
        && preparation["completed_pairs"]
            .as_u64()
            .is_some_and(|pairs| {
                pairs >= 1 && pairs.checked_mul(2) == preparation["posted_events"].as_u64()
            })
        && preparation["unpaired_downs"] == 0
        && preparation["held_input_resources"] == false
        && preparation["replay_allowed"] == false;
    writes
        && (!resources_released
            || result.data["resource_release_uncertain"] == true
            || (entered
                && !(semantic_without_held_input
                    || preparation_without_requested_input
                    || balanced_sequence_stopped)
                && (result.is_error
                    || result.data["dispatch"] == "uncertain"
                    || result.data["state"] == "uncertain")))
}

#[cfg(test)]
mod windows_uia_fence_tests {
    use super::*;

    #[test]
    fn windows_uia_pattern_and_value_uncertainty_does_not_fence_hid_when_proven_clean() {
        let mut invoke = DeviceResult::error("native_action_unconfirmed", "Inspect; never replay.");
        invoke.data["dispatch"] = json!("uncertain");
        invoke.data["dispatch_error"] = json!({
            "code": "native_action_unconfirmed",
            "diagnostic": {"api": "UIAInvokePattern", "held_input_resources": false, "replay_allowed": false}
        });
        assert!(!needs_input_fence(true, true, true, &invoke));
        assert!(needs_input_fence(true, true, false, &invoke));

        // RWI-TICKET-20261209-014 (C1): clean UIAScrollPattern COM uncertainty must not fence HID.
        let mut scroll = DeviceResult::error("native_action_unconfirmed", "Inspect; never replay.");
        scroll.data["dispatch"] = json!("uncertain");
        scroll.data["dispatch_error"] = json!({
            "code": "native_action_unconfirmed",
            "diagnostic": {
                "api": "UIAScrollPattern",
                "held_input_resources": false,
                "replay_allowed": false
            }
        });
        assert!(!needs_input_fence(true, true, true, &scroll));
        assert!(needs_input_fence(true, true, false, &scroll));

        // Fail closed if held_input_resources or replay_allowed is not explicitly false.
        let mut scroll_held = scroll.clone();
        scroll_held.data["dispatch_error"]["diagnostic"]["held_input_resources"] = json!(true);
        assert!(needs_input_fence(true, true, true, &scroll_held));

        let mut scroll_replay = scroll;
        scroll_replay.data["dispatch_error"]["diagnostic"]["replay_allowed"] = json!(true);
        assert!(needs_input_fence(true, true, true, &scroll_replay));

        let set_text = DeviceResult::value(json!({
            "receipt": {
                "dispatch": "uncertain",
                "replay": "forbidden",
                "dispatch_error": {
                    "code": "set_text_unconfirmed",
                    "diagnostic": {
                        "version": 1,
                        "operation_kind": "set_text",
                        "native_setter_attempts": 1,
                        "native_dispatch_counter_known": true,
                        "api": "IUIAutomationValuePattern::SetValue",
                        "attribute": "UIAValue",
                        "native_setter_attempted": true,
                        "native_status": -2147220991,
                        "native_dispatch_count_before": 1,
                        "native_dispatch_count_after": 2,
                        "held_input_resources": false,
                        "replay_allowed": false
                    }
                }
            }
        }));
        assert!(!needs_execution_input_fence(
            "computer.set_text",
            true,
            true,
            true,
            false,
            &set_text
        ));
    }
}
