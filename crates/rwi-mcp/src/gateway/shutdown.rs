//! EOF is a sticky admission latch, not merely a notification to current calls.
use super::{portable_numbers, presentation};
use rmcp::model::{CallToolResult, Content};
use rwi_core::device::DeviceResult;
use serde_json::Value;

pub(super) fn mcp_result(result: DeviceResult) -> CallToolResult {
    mcp_result_for_tool("", result)
}

pub(super) fn mcp_result_for_tool(tool: &str, mut result: DeviceResult) -> CallToolResult {
    // Native agents can report a failed dispatch either at top level or nested
    // inside `receipt.dispatch_error` (e.g. window geometry & semantic tools).
    // Surface the error without rewriting native uncertainty/effect evidence,
    // while preserving read-only query/historical lookups aligned with `hotkey_result`.
    let nested_failure = if result.data["historical_lookup"] == true
        || super::hotkey_result::is_readonly_query_tool(tool)
    {
        None
    } else {
        result
            .data
            .get("dispatch_error")
            .or_else(|| result.data.pointer("/receipt/dispatch_error"))
            .cloned()
    };
    if let Some(failure) = nested_failure
        && failure.is_object()
    {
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
        if result.data.get("diagnostic").is_none()
            && let Some(value) = failure.get("diagnostic")
        {
            result.data["diagnostic"] = value.clone();
        }
    }
    if result.is_error {
        rwi_core::fault_class::annotate_error_data(&mut result.data);
    }
    portable_numbers(&mut result.data);
    let mut reply = if result.is_error {
        CallToolResult::structured_error(result.data)
    } else {
        CallToolResult::structured(result.data)
    };
    for image in result.images {
        reply.content.push(Content::image(image.base64, image.mime));
    }
    reply
}

pub(super) fn mcp_result_with_text_projection_for_tool(
    tool: &str,
    result: DeviceResult,
    text: Option<Value>,
) -> CallToolResult {
    presentation::apply_text_projection(mcp_result_for_tool(tool, result), text)
}

#[cfg(test)]
pub(super) fn mcp_result_with_text_projection(
    result: DeviceResult,
    text: Option<Value>,
) -> CallToolResult {
    mcp_result_with_text_projection_for_tool("", result, text)
}

pub(super) struct Stop(pub tokio::sync::watch::Sender<bool>);
impl Drop for Stop {
    fn drop(&mut self) {
        // send() loses the value when there is no subscriber. Buffered calls
        // may subscribe only after EOF, so retain the closed state unconditionally.
        self.0.send_replace(true);
    }
}

#[cfg(test)]
#[test]
fn closed_state_survives_without_receivers() {
    let (sender, receiver) = tokio::sync::watch::channel(false);
    drop(receiver);
    drop(Stop(sender.clone()));
    assert!(*sender.subscribe().borrow());
}

#[cfg(test)]
#[test]
fn mcp_result_surfaces_nested_receipt_dispatch_error_as_is_error() {
    use serde_json::json;

    for (dispatch, code, next_step) in [
        (
            "rejected_before_dispatch",
            "resize_exceeds_display",
            "Pick dimensions inside the containing display work area.",
        ),
        (
            "uncertain",
            "window_state_failed",
            "Inspect window state before taking further action.",
        ),
    ] {
        let nested = DeviceResult::value(json!({
            "receipt": {
                "request_id": "req-nested-1",
                "frame": "resize_window",
                "scope": {"window": "mac:w7", "pid": 0, "element": null},
                "dispatch": dispatch,
                "dispatch_error": {"code": code, "next_step": next_step},
                "goal_verified": false,
                "replay": "forbidden",
                "deduplicated": false
            },
            "deduplicated": false
        }));
        let reply = mcp_result(nested);
        assert_eq!(
            reply.is_error,
            Some(true),
            "nested receipt dispatch_error ({dispatch}) must set is_error=true"
        );
        let body = reply.structured_content.expect("structured body");
        assert_eq!(body["code"], code);
        assert_eq!(body["message"], next_step);
        assert_eq!(body["receipt"]["dispatch"], dispatch);
    }

    let clean = DeviceResult::value(json!({
        "receipt": {
            "request_id": "req-nested-ok",
            "frame": "resize_window",
            "scope": {"window": "mac:w7", "pid": 0, "element": null},
            "dispatch": "returned",
            "dispatch_error": null,
            "goal_verified": false,
            "replay": "forbidden",
            "deduplicated": false
        },
        "deduplicated": false,
        "window_geometry": {"native_api": "AXSize"}
    }));
    let ok_reply = mcp_result(clean);
    assert_eq!(ok_reply.is_error, Some(false));

    // Read-only `computer.operation` historical lookups carrying a past receipt's
    // `dispatch_error` must stay `is_error == Some(false)`.
    let historical = DeviceResult::value(json!({
        "historical_lookup": true,
        "receipt": {
            "request_id": "req-past-1",
            "dispatch": "rejected_before_dispatch",
            "dispatch_error": {"code": "window_minimized", "next_step": "Restore first."}
        }
    }));
    let hist_reply = mcp_result(historical);
    assert_eq!(hist_reply.is_error, Some(false));

    // All 5 read-only query tools aligned with `hotkey_result` stay `is_error == false`
    // even when inspecting a cached/past receipt without `historical_lookup: true`.
    for tool in [
        "computer.operation",
        "computer.cancel",
        "computer.targets",
        "computer.result",
        "computer.lifecycle_receipt",
    ] {
        let cached = DeviceResult::value(json!({
            "receipt": {
                "request_id": "req-past-2",
                "dispatch": "rejected_before_dispatch",
                "dispatch_error": {"code": "window_minimized", "next_step": "Restore first."}
            }
        }));
        let reply = mcp_result_for_tool(tool, cached);
        assert_eq!(reply.is_error, Some(false), "readonly query {tool}");
    }
}

#[cfg(test)]
#[test]
fn mcp_result_classifies_transient_modal_and_policy_errors() {
    use serde_json::json;

    // 1. Transient held input is recoverable and never a policy denial.
    let held = mcp_result(DeviceResult::error(
        "native_input_resources_held",
        "Key held momentarily.",
    ));
    assert_eq!(held.is_error, Some(true));
    let held_body = held.structured_content.expect("structured body");
    assert_eq!(
        held_body["diagnostic"]["classification"],
        "transient_input_held"
    );
    assert_eq!(held_body["diagnostic"]["recoverable"], true);
    assert_eq!(
        held_body["diagnostic"]["retry_after_ms"],
        rwi_core::fault_class::TRANSIENT_INPUT_HELD_RETRY_AFTER_MS
    );
    assert_eq!(held_body["diagnostic"]["rwi_policy_denial"], false);

    // 2. External TCC / SecurityAgent modal during foreground error -> user_consent_dialog_required.
    let mut modal = DeviceResult::error(
        "foreground_identity_unavailable",
        "Foreground unavailable due to system dialog.",
    );
    modal.data["diagnostic"] = json!({
        "system_modal_present": true,
        "top_on_screen_windows": [{
            "owner_name": "UserNotificationCenter",
            "interruption_class": "protected_security_modal",
            "system_modal_likely": true,
            "requires_human_action": true
        }]
    });
    let modal_reply = mcp_result(modal);
    let modal_body = modal_reply.structured_content.expect("structured body");
    assert_eq!(
        modal_body["diagnostic"]["classification"],
        "user_consent_dialog_required"
    );
    assert_eq!(modal_body["diagnostic"]["recoverable"], true);
    assert_eq!(modal_body["diagnostic"]["rwi_policy_denial"], false);

    // 3. Dismissible external OS/installer dialog -> external_modal_detected.
    let mut ext = DeviceResult::error("foreground_changed", "Another dialog appeared.");
    ext.data["diagnostic"] = json!({
        "foreground_diagnostics": {
            "system_modal_present": true,
            "top_on_screen_windows": [{
                "owner_name": "CoreServicesUIAgent",
                "interruption_class": "dismissible_os_dialog",
                "system_modal_likely": true,
                "requires_human_action": false
            }]
        }
    });
    let ext_reply = mcp_result(ext);
    let ext_body = ext_reply.structured_content.expect("structured body");
    assert_eq!(
        ext_body["diagnostic"]["classification"],
        "external_modal_detected"
    );
    assert_eq!(ext_body["diagnostic"]["recoverable"], true);
    assert_eq!(ext_body["diagnostic"]["rwi_policy_denial"], false);

    // 4. Genuine policy denial stays non-recoverable and marks rwi_policy_denial=true.
    let denied = mcp_result(DeviceResult::error(
        "permission_denied",
        "Not authorized for this target.",
    ));
    let denied_body = denied.structured_content.expect("structured body");
    assert_eq!(denied_body["diagnostic"]["classification"], "policy_denied");
    assert_eq!(denied_body["diagnostic"]["recoverable"], false);
    assert_eq!(denied_body["diagnostic"]["rwi_policy_denial"], true);

    // 5. Nested dispatch_error diagnostic is preserved and classified too.
    let nested_modal = DeviceResult::value(json!({
        "receipt": {
            "dispatch": "rejected_before_dispatch",
            "dispatch_error": {
                "code": "user_active",
                "next_step": "Sustained input.",
                "diagnostic": {"debounce": {"fresh_events": 3}}
            }
        }
    }));
    let nested_reply = mcp_result(nested_modal);
    assert_eq!(nested_reply.is_error, Some(true));
    let nested_body = nested_reply.structured_content.expect("structured body");
    assert_eq!(nested_body["diagnostic"]["classification"], "user_active");
    assert_eq!(nested_body["diagnostic"]["debounce"]["fresh_events"], 3);
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::gateway::{Connection, Gateway};
    use rwi_core::device::{Call, DeviceResult, Reply};
    use rwi_link_trust::IdentityPaths;
    use rwi_native_link::device::{AdapterProfile, PairedDevice};
    use serde_json::json;
    use std::{
        os::unix::fs::DirBuilderExt,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };

    #[tokio::test]
    async fn eof_without_subscriber_rejects_buffered_and_future_invokes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap().join("private");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let pairing = rwi_link_trust::provision(&root.join("trust")).unwrap();
        let tls = IdentityPaths::in_profile(&root.join("trust/agent"))
            .load()
            .unwrap()
            .server_config(std::slice::from_ref(&pairing.model.certificate_sha256))
            .unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let profile = AdapterProfile {
            devices: vec![PairedDevice {
                device_id: "device".into(),
                endpoint: listener.local_addr().unwrap(),
                identity: IdentityPaths::in_profile(&root.join("trust/model")),
                agent_pin: pairing.agent.certificate_sha256,
            }],
            companion_live: None,
            tool_surface: None,
        };
        let invokes = Arc::new(AtomicUsize::new(0));
        let seen = invokes.clone();
        let (stop, rx) = tokio::sync::watch::channel(false);
        let server = tokio::spawn(rwi_native_link::device::serve(
            listener,
            tls,
            move |_peer, request| {
                if matches!(request.call, Call::Prepare { .. } | Call::Execute { .. }) {
                    seen.fetch_add(1, Ordering::SeqCst);
                }
                async move {
                    Reply {
                        version: rwi_core::device::PROTOCOL_VERSION,
                        id: request.id,
                        device: request.device,
                        instance: "synthetic-peer".into(),
                        result: DeviceResult::value(json!({"synthetic_rpc":true})),
                    }
                }
            },
            rx,
        ));
        let gateway = Gateway::new(Ok(profile));
        gateway.remember("device", &json!({"target":"target"}));
        *gateway.routes["device"].context.lock().await = Some(Connection {
            token: "context".into(),
            instance: "synthetic-peer".into(),
            targets: json!([]),
        });
        assert_eq!(gateway.shutdown.receiver_count(), 0);
        // Construct a queued future but deliberately do not poll/subscribe yet.
        let action = json!({"target":"target","frame":"frame","element":"element","lease":"lease","request_id":"never-forwarded","intent":"click"});
        let queued = gateway.invoke("computer.act_checked", action.clone(), None);
        drop(Stop(gateway.shutdown.clone()));
        assert_eq!(gateway.shutdown.receiver_count(), 0);
        assert!(*gateway.shutdown.borrow());
        assert_eq!(queued.await.data["code"], "host_disconnected");
        // Even a syntactically valid action must stop at admission, before
        // resolving its device/lease or forwarding anything to a native agent.
        assert_eq!(
            gateway
                .invoke("computer.act_checked", action, None)
                .await
                .data["code"],
            "host_disconnected"
        );
        assert_eq!(gateway.shutdown.receiver_count(), 0);
        drop(Stop(gateway.shutdown.clone()));
        assert!(*gateway.shutdown.subscribe().borrow());
        assert_eq!(
            invokes.load(Ordering::SeqCst),
            0,
            "neither the buffered nor later Invoke may reach the authenticated device peer"
        );
        let _ = stop.send(true);
        server.await.unwrap().unwrap();
    }
}
