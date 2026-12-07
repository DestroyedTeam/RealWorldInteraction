//! Lease-managed convenience wrappers for `computer.resize_window` and
//! `computer.window_state` (`RWI-PROP-20261208-003`).
use super::*;
use rwi_core::window_geometry::{ResizeWindowRequest, WindowSize, WindowStateRequest};

pub(super) fn resize_window_tool() -> Tool {
    tool::<ResizeWindowRequest>(
        "computer.resize_window",
        "Explicitly resize the already selected window to bounded platform-native desktop units (width & height in 64..=16384: macOS logical desktop points or Windows PMv2 physical pixels, matching discover/observe) within its containing display work area. Short lease, durable no-replay request_id and release are handled internally. Never activates windows, sends keyboard/mouse input or replays a resize; inspect returned readback or re-observe afterward.",
    )
}

pub(super) fn window_state_tool() -> Tool {
    tool::<WindowStateRequest>(
        "computer.window_state",
        "Explicitly transition the already selected window state (minimize, maximize within containing display work area, or restore). Short lease, durable no-replay request_id and release are handled internally; works without a prior screenshot so minimized windows can be restored. macOS uses AX attributes without activation; Windows uses ShowWindowAsync, which is OS-managed and may affect foreground focus (sampled via foreground_before/foreground_after). Never replays.",
    )
}

/// Read-only capability preflight so mixed-deployment older device agents
/// (lacking `computer.resize_window`/`computer.window_state`) fail closed with
/// `capability_unavailable` before claiming a lease instead of failing later
/// with `prepare_not_supported`.
async fn preflight_window_geometry<F, Fut>(
    target: &str,
    device_id: Option<&str>,
    tool: &'static str,
    call: &mut F,
) -> Result<(), DeviceResult>
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let query = match device_id {
        Some(id) => json!({"device_id": id}),
        None => json!({}),
    };
    let inspected = call("computer.targets", query, false).await;
    if inspected.is_error {
        return Err(inspected);
    }
    let unavailable = || {
        DeviceResult::error(
            "capability_unavailable",
            "The target device agent does not implement this window geometry tool; upgrade the device agent or check platform capabilities. No lease or mutation was issued.",
        )
    };
    let devices = inspected.data["devices"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let matched_devices: Vec<&Value> = match device_id {
        Some(id) => devices.iter().filter(|d| d["device_id"] == id).collect(),
        None if devices.len() == 1 => devices.iter().collect(),
        None => {
            // Match the device owning `target` via real `devices[*].state.targets[*].target`
            // (the exact production `computer.targets` shape).
            devices
                .iter()
                .filter(|d| {
                    d["state"]["targets"]
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|row| row["target"] == target))
                })
                .collect()
        }
    };
    if matched_devices.len() != 1 {
        return Err(unavailable());
    }
    let device = matched_devices[0];
    if device["is_error"] == true {
        return Err(DeviceResult {
            is_error: true,
            data: device["state"].clone(),
            images: vec![],
        });
    }
    let caps = device["state"]["capabilities"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let tool_implemented = caps
        .iter()
        .any(|row| row["id"] == tool && row["implemented"] == true);
    if !tool_implemented {
        return Err(unavailable());
    }
    if let Some(target_row) = inspected.data["targets"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["target"] == target))
        && target_row["capabilities"]["window_geometry"]["implemented"] == false
    {
        return Err(unavailable());
    }
    Ok(())
}

pub(super) async fn resize_window<F, Fut>(
    args: ResizeWindowRequest,
    device_id: Option<String>,
    mut call: F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    if args.target.is_empty() || !device::valid_id(&args.request_id) || args.request_id.len() > 128
    {
        return invalid("Supply exact target and stable request_id (1..=128 safe ASCII chars).");
    }
    if let Err(err) = (WindowSize {
        width: args.width,
        height: args.height,
    })
    .validate()
    {
        return DeviceResult::error(&err.code, &err.next_step);
    }
    if let Err(error) = preflight_window_geometry(
        &args.target,
        device_id.as_deref(),
        "computer.resize_window",
        &mut call,
    )
    .await
    {
        return error;
    }
    leased(
        &args.target,
        &args.request_id,
        "computer.resize_window",
        json!({"width": args.width, "height": args.height}),
        call,
    )
    .await
}

pub(super) async fn window_state<F, Fut>(
    args: WindowStateRequest,
    device_id: Option<String>,
    mut call: F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    if args.target.is_empty() || !device::valid_id(&args.request_id) || args.request_id.len() > 128
    {
        return invalid("Supply exact target and stable request_id (1..=128 safe ASCII chars).");
    }
    if let Err(error) = preflight_window_geometry(
        &args.target,
        device_id.as_deref(),
        "computer.window_state",
        &mut call,
    )
    .await
    {
        return error;
    }
    leased(
        &args.target,
        &args.request_id,
        "computer.window_state",
        json!({"state": args.state}),
        call,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::shutdown::mcp_result;
    use rwi_core::{Fault, Receipt, Scope, WindowStateAction};
    use std::{collections::VecDeque, future::ready};

    fn targets_with_window_geometry(implemented: bool) -> DeviceResult {
        let caps = if implemented {
            json!([
                {"id": "computer.resize_window", "implemented": true, "authorized": true},
                {"id": "computer.window_state", "implemented": true, "authorized": true}
            ])
        } else {
            json!([{"id": "computer.observe", "implemented": true, "authorized": true}])
        };
        DeviceResult::value(json!({
            "devices": [{
                "device_id": "mac-host",
                "is_error": false,
                "state": {
                    "platform": "macos",
                    "capabilities": caps,
                    "targets": [{"target": "mac:w7"}]
                }
            }],
            "targets": [{
                "target": "mac:w7",
                "capabilities": {
                    "window_selected": true,
                    "window_geometry": {"implemented": implemented, "available": implemented}
                }
            }]
        }))
    }

    fn real_receipt(
        request_id: &str,
        frame: &str,
        dispatch: &str,
        error: Option<Fault>,
    ) -> Receipt {
        Receipt {
            request_id: request_id.into(),
            frame: frame.into(),
            scope: Scope {
                window: "mac:w7".into(),
                pid: 0,
                element: None,
            },
            dispatch: dispatch.into(),
            dispatch_error: error,
            system_accepted: None,
            text_effect: None,
            pointer_dispatch: None,
            keyboard_dispatch: None,
            goal_verified: false,
            replay: "forbidden".into(),
            deduplicated: false,
        }
    }

    #[tokio::test]
    async fn resize_window_validates_bounds_preflights_and_dispatches_under_lease() {
        let bad = resize_window(
            ResizeWindowRequest {
                target: "mac:w7".into(),
                request_id: "rs-bad".into(),
                width: 32,
                height: 400,
            },
            Some("mac-host".into()),
            |_t, _a, _c| ready(DeviceResult::value(json!({}))),
        )
        .await;
        assert!(bad.is_error);
        assert_eq!(bad.data["code"], "invalid_window_size");

        // Older agent lacking window geometry capability fails closed BEFORE claiming a lease.
        let mut old_seen = Vec::new();
        let old = resize_window(
            ResizeWindowRequest {
                target: "mac:w7".into(),
                request_id: "rs-old-agent".into(),
                width: 900,
                height: 600,
            },
            Some("mac-host".into()),
            |tool, _args, _c| {
                old_seen.push(tool);
                ready(targets_with_window_geometry(false))
            },
        )
        .await;
        assert!(old.is_error);
        assert_eq!(old.data["code"], "capability_unavailable");
        assert_eq!(
            old_seen,
            vec!["computer.targets"],
            "older agent must fail closed before claiming a lease"
        );

        let receipt = real_receipt("rs-ok-1", "resize_window", "returned", None);
        let mut replies = VecDeque::from([
            targets_with_window_geometry(true),
            DeviceResult::value(json!({"lease": "lease-rs-1"})),
            DeviceResult::value(json!({
                "receipt": receipt,
                "deduplicated": false,
                "window_geometry": {
                    "native_api": "AXSize",
                    "coordinate_space": "macos_desktop_points"
                }
            })),
            DeviceResult::value(json!({"released": true})),
        ]);
        let mut seen = Vec::new();
        let ok = resize_window(
            ResizeWindowRequest {
                target: "mac:w7".into(),
                request_id: "rs-ok-1".into(),
                width: 900,
                height: 600,
            },
            Some("mac-host".into()),
            |tool, args, _c| {
                seen.push((tool, args));
                ready(replies.pop_front().expect("reply"))
            },
        )
        .await;
        assert!(!ok.is_error, "unexpected error: {}", ok.data);
        assert_eq!(
            seen.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
            vec![
                "computer.targets",
                "computer.claim",
                "computer.resize_window",
                "computer.release"
            ]
        );
        assert_eq!(seen[2].1["width"], 900);
        assert_eq!(seen[2].1["height"], 600);
    }

    #[tokio::test]
    async fn window_state_dispatches_and_propagates_nested_dispatch_error_via_mcp_result() {
        let receipt = real_receipt("ws-ok-1", "window_state", "returned", None);
        let mut replies = VecDeque::from([
            targets_with_window_geometry(true),
            DeviceResult::value(json!({"lease": "lease-ws-1"})),
            DeviceResult::value(json!({
                "receipt": receipt,
                "deduplicated": false,
                "window_geometry": {"requested": "restore", "minimized_after": false, "settled": true}
            })),
            DeviceResult::value(json!({"released": true})),
        ]);
        let mut seen = Vec::new();
        let ok = window_state(
            WindowStateRequest {
                target: "mac:w7".into(),
                request_id: "ws-ok-1".into(),
                state: WindowStateAction::Restore,
            },
            Some("mac-host".into()),
            |tool, args, _c| {
                seen.push((tool, args));
                ready(replies.pop_front().expect("reply"))
            },
        )
        .await;
        assert!(!ok.is_error, "unexpected error: {}", ok.data);
        assert_eq!(
            seen.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
            vec![
                "computer.targets",
                "computer.claim",
                "computer.window_state",
                "computer.release"
            ]
        );
        assert_eq!(seen[2].1["state"], "restore");

        // Device-side nested `receipt.dispatch_error` (envelope is_error == false) must
        // become `is_error == Some(true)` with top-level `code` & `message` via `mcp_result`.
        let err_receipt = real_receipt(
            "ws-min-1",
            "window_state",
            "rejected_before_dispatch",
            Some(rwi_core::fault(
                "window_minimized",
                "Restore minimized window before maximizing.",
            )),
        );
        let mut err_replies = VecDeque::from([
            targets_with_window_geometry(true),
            DeviceResult::value(json!({"lease": "lease-ws-2"})),
            DeviceResult::value(json!({
                "receipt": err_receipt,
                "deduplicated": false
            })),
            DeviceResult::value(json!({"released": true})),
        ]);
        let raw = window_state(
            WindowStateRequest {
                target: "mac:w7".into(),
                request_id: "ws-min-1".into(),
                state: WindowStateAction::Maximize,
            },
            Some("mac-host".into()),
            |_tool, _args, _c| ready(err_replies.pop_front().expect("reply")),
        )
        .await;
        let surfaced = mcp_result(raw);
        assert_eq!(surfaced.is_error, Some(true));
        let body = surfaced.structured_content.expect("structured body");
        assert_eq!(body["code"], "window_minimized");
        assert_eq!(
            body["message"],
            "Restore minimized window before maximizing."
        );
    }

    #[test]
    fn window_geometry_tools_expose_dedicated_titles_and_schema_bounds() {
        let resize = resize_window_tool();
        assert_eq!(resize.title.as_deref(), Some("Resize selected window"));
        let props = &resize.input_schema["properties"];
        assert_eq!(props["width"]["minimum"], 64);
        assert_eq!(props["width"]["maximum"], 16384);
        assert_eq!(props["height"]["minimum"], 64);
        assert_eq!(props["height"]["maximum"], 16384);

        let state = window_state_tool();
        assert_eq!(state.title.as_deref(), Some("Change selected window state"));
    }

    #[tokio::test]
    async fn preflight_resolves_target_owner_across_multiple_devices_without_device_id() {
        let multi = DeviceResult::value(json!({
            "devices": [
                {
                    "device_id": "mac-host",
                    "is_error": false,
                    "state": {
                        "platform": "macos",
                        "capabilities": [{"id": "computer.resize_window", "implemented": true}],
                        "targets": [{"target": "mac:w7"}]
                    }
                },
                {
                    "device_id": "win11-vm",
                    "is_error": false,
                    "state": {
                        "platform": "windows",
                        "capabilities": [{"id": "computer.observe", "implemented": true}],
                        "targets": [{"target": "win:w9"}]
                    }
                }
            ],
            "targets": [
                {"target": "mac:w7", "capabilities": {"window_geometry": {"implemented": true}}},
                {"target": "win:w9", "capabilities": {"window_geometry": {"implemented": false}}}
            ]
        }));
        let err = resize_window(
            ResizeWindowRequest {
                target: "win:w9".into(),
                request_id: "rs-multi-1".into(),
                width: 800,
                height: 600,
            },
            None,
            |_t, _a, _c| ready(multi.clone()),
        )
        .await;
        assert!(err.is_error);
        assert_eq!(err.data["code"], "capability_unavailable");
    }
}
