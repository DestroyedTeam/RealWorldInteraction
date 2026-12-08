//! Current nested-receipt error presentation across all non-historical tools.
use rwi_core::device::DeviceResult;

pub(super) fn is_readonly_query_tool(tool: &str) -> bool {
    matches!(
        tool,
        "computer.operation"
            | "computer.cancel"
            | "computer.targets"
            | "computer.result"
            | "computer.lifecycle_receipt"
    )
}

pub(super) fn promote_current_error(tool: &str, result: &mut DeviceResult) {
    if result.data["historical_lookup"] == true || is_readonly_query_tool(tool) {
        return;
    }
    let Some(failure) = result
        .data
        .get("receipt")
        .and_then(|receipt| receipt.get("dispatch_error"))
        .filter(|failure| failure.is_object())
        .cloned()
    else {
        return;
    };
    // Device agents can wrap a current mutation failure in a successful envelope.
    // Keep the complete original receipt, dispatch/uncertainty and operation ref.
    result.is_error = true;
    if result.data.get("code").is_none()
        && let Some(value) = failure.get("code")
    {
        result.data["code"] = value.clone();
    }
    if result.data.get("message").is_none()
        && let Some(value) = failure.get("next_step").or_else(|| failure.get("message"))
    {
        result.data["message"] = value.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn failure() -> Value {
        json!({
            "receipt":{"dispatch":"rejected_before_dispatch","dispatch_error":{
                "code":"foreground_changed","next_step":"Global keyboard receiver changed; no further down event."
            },"request_id":"fixture-request","replay":"forbidden","goal_verified":false},
            "native_dispatch_entered":false,"operation_ref":{"fixture":"retained"},
            "unknown_future":{"button":"Close","point":[17,29]}
        })
    }

    #[test]
    fn f49_current_failure_promotes_flag_and_preserves_original_evidence() {
        let original = failure();
        let mut result = DeviceResult::value(original.clone());
        promote_current_error("computer.hotkey", &mut result);
        assert!(result.is_error);
        assert_eq!(result.data["code"], "foreground_changed");
        assert_eq!(
            result.data["message"],
            original["receipt"]["dispatch_error"]["next_step"]
        );
        let once = result.data.clone();
        promote_current_error("computer.hotkey", &mut result);
        assert_eq!(result.data, once);
        result.data.as_object_mut().unwrap().remove("code");
        result.data.as_object_mut().unwrap().remove("message");
        assert_eq!(result.data, original);
    }

    #[test]
    fn f49_success_absent_null_or_unknown_shapes_are_not_invented_errors() {
        for data in [
            Value::Null,
            json!([]),
            json!({}),
            json!({"receipt":null}),
            json!({"receipt":{"dispatch":"returned","dispatch_error":null,"goal_verified":false,"system_accepted":null}}),
            json!({"receipt":{"dispatch_error":false}}),
            json!({"receipt":{"dispatch_error":"unknown future representation"}}),
            json!({"receipt":{"dispatch_error":[]}}),
        ] {
            let mut result = DeviceResult::value(data.clone());
            promote_current_error("computer.hotkey", &mut result);
            assert!(!result.is_error);
            assert_eq!(result.data, data);
        }
    }

    #[test]
    fn f49_successful_history_queries_keep_their_envelope_while_mutations_promote() {
        for tool in [
            "computer.operation",
            "computer.cancel",
            "computer.targets",
            "computer.result",
            "computer.lifecycle_receipt",
        ] {
            let data = failure();
            let mut result = DeviceResult::value(data.clone());
            promote_current_error(tool, &mut result);
            assert!(!result.is_error, "{tool}");
            assert_eq!(result.data, data);
        }
        let mut historical = failure();
        historical["historical_lookup"] = json!(true);
        let mut hist_result = DeviceResult::value(historical.clone());
        promote_current_error("computer.resize_window", &mut hist_result);
        assert!(!hist_result.is_error);
        assert_eq!(hist_result.data, historical);

        for tool in [
            "computer.hotkey",
            "computer.focus_window",
            "computer.resize_window",
            "computer.window_state",
            "computer.move_window",
            "computer.set_text",
            "computer.focus_element",
            "computer.select_window_local",
        ] {
            let mut result = DeviceResult::value(failure());
            promote_current_error(tool, &mut result);
            assert!(result.is_error, "{tool} must promote nested dispatch_error");
            assert_eq!(result.data["code"], "foreground_changed");
            assert!(result.data["message"].is_string());
        }
    }

    #[test]
    fn f49_existing_diagnostics_and_uncertain_native_state_are_not_rewritten() {
        let mut data = failure();
        data["code"] = json!("existing_native_diagnostic");
        data["message"] = json!("Keep the original diagnostic.");
        data["receipt"]["dispatch"] = json!("uncertain");
        data["native_dispatch_entered"] = json!(true);
        data["operation"] =
            json!({"terminal":false,"native_call_pending":true,"resources_released":false});
        let mut result = DeviceResult::value(data.clone());
        result.is_error = true;
        promote_current_error("computer.hotkey", &mut result);
        assert!(result.is_error);
        assert_eq!(result.data, data);
    }

    #[test]
    fn f49_declared_empty_error_is_an_error_without_fabricated_diagnostics() {
        let data = json!({"receipt":{"dispatch_error":{}},"goal_verified":null});
        let mut result = DeviceResult::value(data.clone());
        promote_current_error("computer.hotkey", &mut result);
        assert!(result.is_error);
        assert_eq!(result.data, data);
        assert!(result.data.get("code").is_none());
        assert!(result.data.get("message").is_none());
    }

    fn focus_failure() -> Value {
        json!({
            "receipt":{"dispatch":"uncertain","dispatch_error":{
                "code":"foreground_identity_unknown",
                "next_step":"No exact foreground window number; do not guess."
            },"request_id":"fixture-focus","replay":"forbidden","goal_verified":false},
            "native_dispatch_entered":true,"operation_ref":{"fixture":"retained"},
            "diagnostic":{"native_request_counts":{"AXFrontmost":1,"AXRaise":1}},
            "operation":{"terminal":true,"native_call_pending":false,"resources_released":true}
        })
    }

    #[test]
    fn focus_receipt_error_preserves_uncertain_effect_and_original_evidence() {
        let original = focus_failure();
        let mut result = DeviceResult::value(original.clone());
        promote_current_error("computer.focus_window", &mut result);
        assert!(result.is_error);
        assert_eq!(result.data["code"], "foreground_identity_unknown");
        assert_eq!(
            result.data["message"],
            original["receipt"]["dispatch_error"]["next_step"]
        );
        let once = result.data.clone();
        promote_current_error("computer.focus_window", &mut result);
        assert_eq!(result.data, once);
        result.data.as_object_mut().unwrap().remove("code");
        result.data.as_object_mut().unwrap().remove("message");
        assert_eq!(result.data, original);
    }

    #[test]
    fn focus_receipt_error_does_not_invent_success_or_unknown_shape_failures() {
        for data in [
            Value::Null,
            json!([]),
            json!({}),
            json!({"receipt":null}),
            json!({"receipt":{"dispatch":"returned","dispatch_error":null,"goal_verified":false}}),
            json!({"receipt":{"dispatch":"uncertain"}}),
            json!({"receipt":{"dispatch_error":"future representation"}}),
            json!({"receipt":{"dispatch_error":false}}),
            json!({"receipt":{"dispatch_error":[]}}),
        ] {
            let mut result = DeviceResult::value(data.clone());
            promote_current_error("computer.focus_window", &mut result);
            assert!(!result.is_error);
            assert_eq!(result.data, data);
        }
        let data = json!({"receipt":{"dispatch_error":{}}});
        let mut result = DeviceResult::value(data.clone());
        promote_current_error("computer.focus_window", &mut result);
        assert!(result.is_error);
        assert_eq!(result.data, data, "do not fabricate diagnostics");
    }

    #[test]
    fn focus_receipt_error_keeps_existing_diagnostics_and_history_query_envelopes() {
        let mut data = focus_failure();
        data["code"] = json!("existing_native_code");
        data["message"] = json!("Keep the original diagnostic.");
        let mut current = DeviceResult::value(data.clone());
        promote_current_error("computer.focus_window", &mut current);
        assert!(current.is_error);
        assert_eq!(current.data, data);
        for tool in [
            "computer.operation",
            "computer.cancel",
            "computer.targets",
            "computer.result",
            "computer.lifecycle_receipt",
        ] {
            let mut query = DeviceResult::value(data.clone());
            promote_current_error(tool, &mut query);
            assert!(!query.is_error, "{tool}");
            assert_eq!(query.data, data);
        }
    }
}
