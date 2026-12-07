//! Lease-managed convenience wrappers for `computer.resize_window` and
//! `computer.window_state` (`RWI-PROP-20261208-003`).
use super::*;
use rwi_core::window_geometry::{ResizeWindowRequest, WindowSize, WindowStateRequest};

pub(super) fn resize_window_tool() -> Tool {
    tool::<ResizeWindowRequest>(
        "computer.resize_window",
        "Explicitly resize the already selected window to bounded logical display points (width & height in 64..=16384) within its containing display. Short lease, durable no-replay request_id and release are handled internally. Never activates windows, sends keyboard/mouse input or replays a resize; inspect returned readback or re-observe afterward.",
    )
}

pub(super) fn window_state_tool() -> Tool {
    tool::<WindowStateRequest>(
        "computer.window_state",
        "Explicitly transition the already selected window state (minimize, maximize within containing display, or restore). Short lease, durable no-replay request_id and release are handled internally; works without a prior screenshot so minimized windows can be restored. Never steals focus or replays.",
    )
}

pub(super) async fn resize_window<F, Fut>(args: ResizeWindowRequest, call: F) -> DeviceResult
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
    leased(
        &args.target,
        &args.request_id,
        "computer.resize_window",
        json!({"width": args.width, "height": args.height}),
        call,
    )
    .await
}

pub(super) async fn window_state<F, Fut>(args: WindowStateRequest, call: F) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    if args.target.is_empty() || !device::valid_id(&args.request_id) || args.request_id.len() > 128
    {
        return invalid("Supply exact target and stable request_id (1..=128 safe ASCII chars).");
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
    use rwi_core::WindowStateAction;
    use std::{collections::VecDeque, future::ready};

    #[tokio::test]
    async fn resize_window_validates_bounds_and_dispatches_under_lease() {
        let bad = resize_window(
            ResizeWindowRequest {
                target: "mac:w7".into(),
                request_id: "rs-bad".into(),
                width: 32,
                height: 400,
            },
            |_t, _a, _c| ready(DeviceResult::value(json!({}))),
        )
        .await;
        assert!(bad.is_error);
        assert_eq!(bad.data["code"], "invalid_window_size");

        let mut replies = VecDeque::from([
            DeviceResult::value(json!({"lease": "lease-rs-1"})),
            DeviceResult::value(json!({
                "receipt": {
                    "request_id": "rs-ok-1",
                    "target": "mac:w7",
                    "reference": "resize_window",
                    "dispatch": "returned",
                    "dispatch_error": null,
                    "deduplicated": false,
                    "goal_verified": false,
                    "replay": "forbidden",
                    "input_authority": true
                },
                "deduplicated": false,
                "window_geometry": {"native_api": "AXSize"}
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
                "computer.claim",
                "computer.resize_window",
                "computer.release"
            ]
        );
        assert_eq!(seen[1].1["width"], 900);
        assert_eq!(seen[1].1["height"], 600);
    }

    #[tokio::test]
    async fn window_state_dispatches_without_prior_observe_under_lease() {
        let mut replies = VecDeque::from([
            DeviceResult::value(json!({"lease": "lease-ws-1"})),
            DeviceResult::value(json!({
                "receipt": {
                    "request_id": "ws-ok-1",
                    "target": "mac:w7",
                    "reference": "window_state",
                    "dispatch": "returned",
                    "dispatch_error": null,
                    "deduplicated": false,
                    "goal_verified": false,
                    "replay": "forbidden",
                    "input_authority": true
                },
                "deduplicated": false,
                "window_geometry": {"requested": "restore", "minimized_after": false}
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
                "computer.claim",
                "computer.window_state",
                "computer.release"
            ]
        );
        assert_eq!(seen[1].1["state"], "restore");
    }
}
