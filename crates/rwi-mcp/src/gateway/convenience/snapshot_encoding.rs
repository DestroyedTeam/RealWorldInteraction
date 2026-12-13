//! Pure read-only backward-compatibility fallback when `computer.snapshot`
//! forwards optional `format`/`quality` fields to an older `rwi-agent` predating
//! `snapshot_jpeg_q70_v1` (`RWI-TICKET-20261213-017`). Never retries mutations
//! or non-encoding errors, and annotates `encoding_fallback` transparently.
use super::*;

pub(super) fn is_legacy_unknown_encoding_field_error(
    args: &SnapshotArgs,
    result: &DeviceResult,
) -> bool {
    if !result.is_error || (args.format.is_none() && args.quality.is_none()) {
        return false;
    }
    if result.data["code"].as_str() != Some("invalid_arguments") {
        return false;
    }
    let text = ["message", "next_step", "error"]
        .into_iter()
        .filter_map(|key| result.data.get(key).and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    let lower = text.to_ascii_lowercase();
    if !lower.contains("unknown field") {
        return false;
    }
    let mentions_format = args.format.is_some() && lower.contains("`format`");
    let mentions_quality = args.quality.is_some() && lower.contains("`quality`");
    mentions_format || mentions_quality
}

pub(super) fn encoding_fallback_note(args: &SnapshotArgs) -> Value {
    let mut omitted = Vec::new();
    if args.format.is_some() {
        omitted.push("format");
    }
    if args.quality.is_some() {
        omitted.push("quality");
    }
    json!({
        "applied": true,
        "reason": "legacy_agent_unknown_encoding_field",
        "requested_format": args.format,
        "requested_quality": args.quality,
        "omitted_fields": omitted,
        "fallback_delivery": "device_default",
    })
}

fn is_readonly_preview_tool(tool: &str) -> bool {
    matches!(tool, "computer.image" | "computer.capture_visual")
}

/// Invoke a read-only preview RPC (`computer.image` or `computer.capture_visual`)
/// with caller-supplied `format`/`quality`, falling back at most once without
/// those fields ONLY when a legacy agent rejects them as unknown fields.
pub(super) async fn call_preview_with_legacy_encoding_fallback<F, Fut>(
    tool: &'static str,
    base_args: Value,
    args: &SnapshotArgs,
    mut call: F,
) -> (DeviceResult, Option<Value>)
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let first = call(tool, args.with_encoding(base_args.clone()), false).await;
    if !is_readonly_preview_tool(tool) || !is_legacy_unknown_encoding_field_error(args, &first) {
        return (first, None);
    }
    let retry = call(tool, base_args, false).await;
    let note = (!retry.is_error).then(|| encoding_fallback_note(args));
    (retry, note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn snap_args(format: Option<rwi_core::ImageFormat>, quality: Option<u8>) -> SnapshotArgs {
        SnapshotArgs {
            target: "win-phys-x64:w1".into(),
            root_element: None,
            diff_from: None,
            max_edge: 1280,
            limit: 64,
            max_element_bytes: 24576,
            format,
            quality,
        }
    }

    #[tokio::test]
    async fn legacy_agent_unknown_quality_or_format_retries_once_readonly_with_annotation() {
        let args = snap_args(None, Some(50));
        let calls = RefCell::new(Vec::<Value>::new());
        let (res, note) = call_preview_with_legacy_encoding_fallback(
            "computer.image",
            json!({"target":"win-phys-x64:w1","frame":"f1","artifact_id":"a1","max_edge":1280}),
            &args,
            |_, payload, _| {
                calls.borrow_mut().push(payload.clone());
                let reply = if payload.get("quality").is_some() {
                    DeviceResult::error(
                        "invalid_arguments",
                        "unknown field `quality`, expected one of `target`, `frame`, `artifact_id`, `max_edge`, `crop`",
                    )
                } else {
                    DeviceResult::value(json!({"view_id":"v1","mapping":{"scale":1.0}}))
                };
                std::future::ready(reply)
            },
        )
        .await;
        assert!(!res.is_error);
        let recorded = calls.into_inner();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0]["quality"], 50);
        assert!(recorded[1].get("quality").is_none());
        assert!(recorded[1].get("format").is_none());
        let note = note.expect("encoding_fallback note expected");
        assert_eq!(note["applied"], true);
        assert_eq!(note["reason"], "legacy_agent_unknown_encoding_field");
        assert_eq!(note["requested_quality"], 50);
        assert_eq!(note["omitted_fields"], json!(["quality"]));
    }

    #[tokio::test]
    async fn non_encoding_errors_and_default_requests_never_retry() {
        // 1. Caller supplied quality=50, but error is unrelated (unknown_artifact / other field).
        for err in [
            DeviceResult::error("unknown_artifact", "artifact expired"),
            DeviceResult::error("invalid_arguments", "unknown field `crop`"),
            DeviceResult::error("invalid_arguments", "quality must be 40..=95"),
        ] {
            let args = snap_args(None, Some(50));
            let count = RefCell::new(0usize);
            let (res, note) = call_preview_with_legacy_encoding_fallback(
                "computer.image",
                json!({"target":"t","frame":"f","artifact_id":"a","max_edge":1280}),
                &args,
                |_, _, _| {
                    *count.borrow_mut() += 1;
                    std::future::ready(err.clone())
                },
            )
            .await;
            assert!(res.is_error);
            assert!(note.is_none());
            assert_eq!(*count.borrow(), 1);
        }

        // 2. Caller omitted format/quality -> never retries even on unknown field `quality`.
        let default_args = snap_args(None, None);
        let count = RefCell::new(0usize);
        let (res, note) = call_preview_with_legacy_encoding_fallback(
            "computer.image",
            json!({"target":"t","frame":"f","artifact_id":"a","max_edge":1280}),
            &default_args,
            |_, _, _| {
                *count.borrow_mut() += 1;
                std::future::ready(DeviceResult::error(
                    "invalid_arguments",
                    "unknown field `quality`",
                ))
            },
        )
        .await;
        assert!(res.is_error);
        assert!(note.is_none());
        assert_eq!(*count.borrow(), 1);
    }

    #[tokio::test]
    async fn fallback_failure_stops_after_one_retry_without_annotation() {
        let args = snap_args(Some(rwi_core::ImageFormat::Png), None);
        let count = RefCell::new(0usize);
        let (res, note) = call_preview_with_legacy_encoding_fallback(
            "computer.capture_visual",
            json!({"target":"t","max_edge":1280,"feedback":"exclude"}),
            &args,
            |_, payload, _| {
                *count.borrow_mut() += 1;
                let reply = if payload.get("format").is_some() {
                    DeviceResult::error("invalid_arguments", "unknown field `format`")
                } else {
                    DeviceResult::error("capture_failed", "window closed")
                };
                std::future::ready(reply)
            },
        )
        .await;
        assert!(res.is_error);
        assert_eq!(res.data["code"], "capture_failed");
        assert!(note.is_none());
        assert_eq!(*count.borrow(), 2);

        // Non-allowlisted tool MUST NEVER retry even on unknown field `quality` (P3-2).
        let mutating_count = RefCell::new(0usize);
        let (mut_res, mut_note) = call_preview_with_legacy_encoding_fallback(
            "computer.act",
            json!({"target":"t"}),
            &snap_args(None, Some(50)),
            |_, _, _| {
                *mutating_count.borrow_mut() += 1;
                std::future::ready(DeviceResult::error(
                    "invalid_arguments",
                    "unknown field `quality`",
                ))
            },
        )
        .await;
        assert!(mut_res.is_error);
        assert!(mut_note.is_none());
        assert_eq!(*mutating_count.borrow(), 1);
    }
}
