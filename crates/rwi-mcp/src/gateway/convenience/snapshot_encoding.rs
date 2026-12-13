//! Pure read-only backward-compatibility fallback when `computer.snapshot`
//! forwards optional `format`/`quality` fields to an older `rwi-agent` predating
//! `snapshot_jpeg_q70_v1` (`RWI-TICKET-20261213-017`). Never retries mutations
//! or non-encoding errors, and annotates `encoding_fallback` transparently.
use super::*;

pub(super) fn validate_snapshot_request(
    a: &SnapshotArgs,
) -> Result<crate::gateway::image_delivery::ImageDeliveryRequest, DeviceResult> {
    if a.root_element
        .as_ref()
        .is_some_and(|root| root.trim().is_empty() || root.len() > 512)
    {
        return Err(invalid(
            "root_element must be nonempty and at most 512 bytes.",
        ));
    }
    if a.diff_from
        .as_ref()
        .is_some_and(|r| r.trim().is_empty() || r.len() > 128)
    {
        return Err(invalid("diff_from must be nonempty and at most 128 bytes."));
    }
    validate_element_budget(a.max_element_bytes)?;
    rwi_core::ImageEncoding::resolve(a.format, a.quality, rwi_core::ImageFormat::Jpeg)
        .map_err(|f| DeviceResult::error(&f.code, &f.next_step))?;
    crate::gateway::image_delivery::ImageDeliveryRequest::from_fields(
        a.include_image,
        a.save_path.as_deref(),
    )
}

pub(super) async fn execute_snapshot<F, Fut>(
    presentation: &Mutex<presentation::Presentation>,
    args: Value,
    mut call: F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let a = match serde_json::from_value::<SnapshotArgs>(args) {
        Ok(a) if (64..=2048).contains(&a.max_edge) && (1..=128).contains(&a.limit) => a,
        Ok(_) => return invalid("Use max_edge 64..2048 and limit 1..128."),
        Err(error) => return invalid(&error.to_string()),
    };
    let image_delivery = match validate_snapshot_request(&a) {
        Ok(req) => req,
        Err(error) => return error,
    };
    let diff_base = a.diff_from.as_deref().map(|base| {
        (base == LAST_SNAPSHOT)
            .then(|| {
                presentation
                    .lock()
                    .ok()
                    .and_then(|mut c| c.last_observation_ref(&a.target, a.root_element.as_deref()))
            })
            .flatten()
            .unwrap_or_else(|| base.to_owned())
    });
    let prev_for_diff = diff_base.as_deref().and_then(|base| {
        presentation
            .lock()
            .ok()
            .and_then(|mut c| c.observation_for_diff(base))
    });
    let mut observe_args = json!({"target":a.target,"inline_image":false});
    if let Some(root) = a.root_element.as_ref() {
        observe_args["root_element"] = json!(root);
    }
    let observed = call("computer.observe", observe_args, false).await;
    if observed.is_error {
        if !read_only_ax_visual_candidate(&observed) {
            return observed;
        }
        let (visual, encoding_fallback) = call_preview_with_legacy_encoding_fallback(
            "computer.capture_visual",
            json!({"target":a.target,"max_edge":a.max_edge,"feedback":"exclude"}),
            &a,
            call,
        )
        .await;
        let mut degraded = degraded_ax_snapshot(&a.target, observed, visual);
        if let Some(root) = a.root_element.as_ref() {
            degraded.data["root_element"] = json!(root);
        }
        if let Some(fallback) = encoding_fallback {
            degraded.data["encoding_fallback"] = fallback;
        }
        image_delivery.apply_degraded(&mut degraded);
        return degraded;
    }
    let d = &observed.data;
    let details = presentation.lock().ok().and_then(|mut c| {
        c.retain_observation(d.clone(), &a.target, a.root_element.as_deref(), a.limit)
    });
    let semantic_only_no_image =
        d["artifact_id"].is_null() && d["scene"]["image_size"] == json!([0, 0]);
    if semantic_only_no_image && image_delivery.has_save_path() {
        return DeviceResult::error(
            "no_image_available",
            "This window produced a semantic-only observation without visual pixels; save_path was not written.",
        );
    }
    let skipped_preview = !semantic_only_no_image && image_delivery.skip_preview_image();
    let (image, encoding_fallback) = if semantic_only_no_image || skipped_preview {
        (
            DeviceResult::value(
                json!({"view_id":null,"mapping":null,"input_reference_available":false}),
            ),
            None,
        )
    } else {
        call_preview_with_legacy_encoding_fallback(
            "computer.image",
            json!({"target":a.target,"frame":d["frame"],"artifact_id":d["artifact_id"],"max_edge":a.max_edge}),
            &a,
            call,
        )
        .await
    };
    if image.is_error {
        if let Some(ref_id) = details.as_deref()
            && let Ok(mut cache) = presentation.lock()
        {
            cache.mark_snapshot_preview_failed(ref_id);
        }
        return DeviceResult {
            is_error: true,
            data: json!({"code":"snapshot_preview_failed","observation_ref":details,"frame":d["frame"],"preview_error":image.data,"goal_verified":false}),
            images: vec![],
        };
    }
    let rows = d["scene"]["elements"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let candidates = native_plain_display_candidates(d);
    let (elements, total) = compact_controls_with_candidates(&rows, a.limit, &candidates);
    let omitted = total.saturating_sub(elements.len());
    let (view_id, input_reference_available) = snapshot_input_view(&d["scene"], &image.data);
    if let Some(vid) = view_id.as_str()
        && let Ok(mut cache) = presentation.lock()
    {
        cache.remember_view(&a.target, vid, &image.data["mapping"]);
    }
    let mut result = DeviceResult {
        is_error: false,
        data: json!({"target":a.target,"window":snapshot_window(d),"consistency":d["adapter_status"]["observation_consistency"],"frame":d["frame"],"view_id":view_id,"mapping":image.data["mapping"],"visual_available":!d["artifact_id"].is_null(),"visual_only":d["scene"]["binding"].is_null() && !d["artifact_id"].is_null(),"assurance":d["scene"]["assurance"],"input_reference_available":input_reference_available,"elements":elements,"available_controls":total,"omitted_controls":omitted,"control_projection":"preferred controls; unnamed unavailable containers may be collapsed; computer.controls keeps full original pages","coverage":d["adapter_status"]["observation_consistency"]["ax_coverage_after"],"native_complete":snapshot_native_complete(d),"reference_max_age_ms":d["adapter_status"]["input_proposal_max_age_ms"],"observation_ref":details,"blocked":d["scene"]["blocked"],"mutation_ready":snapshot_mutation_ready(d),"input_domain_fenced":d["input_domain_fenced"]}),
        images: image.images,
    };
    promote_snapshot_occlusion(&mut result.data, d);
    if let Some(reference) = snapshot_native_details_ref(d, details.as_deref()) {
        result.data["native_details"] = reference;
    }
    if let Some(root) = a.root_element.as_ref() {
        result.data["root_element"] = json!(root);
    }
    if let Some(fallback) = encoding_fallback {
        result.data["encoding_fallback"] = fallback;
    }
    if let Some(base_ref) = diff_base.as_deref() {
        apply_snapshot_diff(
            &mut result.data,
            base_ref,
            prev_for_diff.as_ref(),
            &a.target,
            a.root_element.as_deref(),
            d,
            a.limit,
        );
    }
    budget_snapshot_elements(&mut result.data, a.max_element_bytes);
    if skipped_preview && !d["artifact_id"].is_null() {
        result.data["artifact_id"] = d["artifact_id"].clone();
    }
    image_delivery.apply(&mut result);
    if result.is_error {
        if let Some(ref_id) = details.as_deref()
            && let Ok(mut cache) = presentation.lock()
        {
            cache.mark_snapshot_preview_failed(ref_id);
        }
        return result;
    }
    let budget_truncated = result.data.get("element_budget").is_some();
    let diff_eligible = result.data["blocked"] != json!(true)
        && result.data["input_domain_fenced"] != json!(true)
        && result.data["visual_only"] != json!(true);
    if let Some(ref_id) = details.as_deref()
        && let Ok(mut cache) = presentation.lock()
    {
        cache.mark_snapshot_delivered(ref_id, diff_eligible, budget_truncated);
    }
    result
}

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
            include_image: None,
            save_path: None,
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
