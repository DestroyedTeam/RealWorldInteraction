use super::*;

impl Gateway {
    pub(in crate::gateway) async fn convenience(
        &self,
        name: &str,
        mut args: Value,
        context: RequestContext<RoleServer>,
    ) -> DeviceResult {
        let started = Instant::now();
        let include_timings = match convenience_timing_option(name, &mut args) {
            Ok(value) => value,
            Err(error) => return error,
        };
        let progress = progress::Progress::new(context.clone());
        let timings = CallTimings::default();
        progress.emit("Request accepted").await;
        let mut result = self
            .convenience_inner(name, args, context, &progress, &timings)
            .await;
        progress
            .emit(if result.is_error {
                "Request ended with an error; inspect receipt"
            } else {
                "Request returned; verify application state"
            })
            .await;
        let timing_rows = timings.rows();
        result.data["stage_timings"] = timing_rows;
        result.data["elapsed_ms"] = json!(started.elapsed().as_millis() as u64);
        let include_timing_output = expose_timings(name, &result, include_timings);
        // Retain full diagnostics before shaping the default reply. Successful
        // callers can request inline timing; errors/uncertainty keep it by default.
        if let Ok(mut cache) = self.presentation.lock() {
            let reference = cache.retain(name, result.data.clone());
            if name == "computer.set_text" {
                result.data = compact_set_text_reply(&result.data, reference);
            } else if name == "computer.focus_element" {
                result.data = compact_focus_reply(&result.data, reference);
            } else if name == "computer.select_window_local" {
                result.data = compact_window_local_reply(&result.data, reference);
            } else if name == "computer.bring_to_front" {
                result.data = compact_bring_to_front_reply(&result, reference);
            } else if name == "computer.press_hotkey" {
                result.data = compact_press_hotkey_reply(&result, reference);
            } else if compactable_receipt(&result)
                && !matches!(
                    name,
                    "computer.snapshot"
                        | "computer.controls"
                        | "computer.wait_for"
                        | "computer.batch"
                )
            {
                result.data = compact_action_reply(&result.data, reference);
            } else {
                result.data["details_ref"] = json!(reference);
            }
        }
        // Equal snapshot coverage is one fact even when inline timings are requested.
        // The full original reply above remains in the retained details cache.
        compact_snapshot_reply_diagnostics(name, &mut result);
        if !include_timing_output {
            trim_timing_fields(&mut result.data);
        }
        result
    }
    async fn convenience_inner(
        &self,
        name: &str,
        args: Value,
        context: RequestContext<RoleServer>,
        progress: &progress::Progress,
        timings: &CallTimings,
    ) -> DeviceResult {
        let call = |tool, args, cleanup: bool| {
            let context = context.clone();
            async move {
                if !cleanup {
                    progress.emit(progress::stage(tool)).await;
                }
                let began = Instant::now();
                let result = self
                    .invoke(tool, args, if cleanup { None } else { Some(context) })
                    .await;
                timings.record(tool, began.elapsed());
                if cleanup {
                    progress
                        .emit("Lease release request returned; inspect receipt")
                        .await;
                }
                result
            }
        };
        match name {
            "computer.set_text" => {
                let args = match serde_json::from_value::<rwi_core::set_text::SetTextRequest>(args)
                {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                set_text(args, call).await
            }
            "computer.focus_element" => {
                let args = match serde_json::from_value::<
                    rwi_core::semantic_focus::FocusElementRequest,
                >(args)
                {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                focus_element(args, call).await
            }
            "computer.select_window_local" => {
                let args = match serde_json::from_value::<rwi_core::window_local::WindowLocalRequest>(
                    args,
                ) {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                select_window_local(args, call).await
            }
            "computer.hover" => {
                let args = match serde_json::from_value::<HoverArgs>(args) {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                hover(args, call).await
            }
            "computer.scroll" => {
                let args = match serde_json::from_value::<ScrollArgs>(args) {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                scroll(args, call).await
            }
            "computer.place_window" => {
                let args = match serde_json::from_value::<PlaceWindowArgs>(args) {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                place_window(args, call).await
            }
            "computer.resize_window" => {
                let args = match serde_json::from_value::<
                    rwi_core::window_geometry::ResizeWindowRequest,
                >(args)
                {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                let device_id = match self
                    .route_id("computer.resize_window", &json!({"target": args.target}))
                {
                    Ok(device_id) => Some(device_id),
                    Err(error) => return error,
                };
                resize_window(args, device_id, call).await
            }
            "computer.window_state" => {
                let args = match serde_json::from_value::<
                    rwi_core::window_geometry::WindowStateRequest,
                >(args)
                {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                let device_id =
                    match self.route_id("computer.window_state", &json!({"target": args.target})) {
                        Ok(device_id) => Some(device_id),
                        Err(error) => return error,
                    };
                window_state(args, device_id, call).await
            }
            "computer.bring_to_front" => {
                let args = match serde_json::from_value::<BringToFrontArgs>(args) {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                bring_to_front(args, call).await
            }
            "computer.press_hotkey" => {
                let args = match serde_json::from_value::<PressHotkeyArgs>(args) {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                if let Err(error) = validate_press_hotkey(&args) {
                    return error;
                }
                let device_id = if args.expected_foreground.is_none() {
                    match self.route_id("computer.hotkey", &json!({"target": args.target})) {
                        Ok(device_id) => Some(device_id),
                        Err(error) => return error,
                    }
                } else {
                    None
                };
                press_hotkey(args, device_id, call).await
            }
            "computer.wait_for" => {
                let args = match serde_json::from_value::<WaitForArgs>(args) {
                    Ok(args) => args,
                    Err(error) => return invalid(&error.to_string()),
                };
                if let Err(error) = validate_wait_for(&args) {
                    return error;
                }
                let resolved_device_id = match (&args.device_id, &args.target, &args.condition) {
                    (None, Some(target), WaitCondition::Foreground { .. })
                        if !target.is_empty() =>
                    {
                        match self.route_id("computer.observe", &json!({"target": target})) {
                            Ok(device_id) => Some(device_id),
                            Err(error) => return error,
                        }
                    }
                    _ => None,
                };
                let cancel = context.ct.clone();
                let sleep = move |delay: std::time::Duration| {
                    let cancel = cancel.clone();
                    async move {
                        tokio::select! {
                            _ = cancel.cancelled() => false,
                            _ = tokio::time::sleep(delay) => true,
                        }
                    }
                };
                wait_for(args, resolved_device_id, call, sleep).await
            }
            "computer.controls" => {
                let a = match serde_json::from_value::<ControlsArgs>(args) {
                    Ok(a)
                        if a.query.len() <= 512
                            && (1..=128).contains(&a.limit)
                            && a.offset <= 65536 =>
                    {
                        a
                    }
                    _ => return invalid("Use query <=512 bytes, limit 1..128 and bounded offset."),
                };
                let mut cache = match self.presentation.lock() {
                    Ok(cache) => cache,
                    Err(_) => {
                        return DeviceResult::error(
                            "presentation_unavailable",
                            "Retained observation cache unavailable.",
                        );
                    }
                };
                let observation = match cache.observation_data(&a.observation_ref, &a.frame) {
                    Ok(data) => data,
                    Err(error) => return error,
                };
                let candidates = native_plain_display_candidates(observation);
                let native_complete = snapshot_native_complete(observation);
                let rows = observation["scene"]["elements"]
                    .as_array()
                    .expect("validated original observation rows");
                control_page_with_candidates_and_complete(rows, &a, &candidates, native_complete)
            }
            "computer.snapshot" => {
                let a = match serde_json::from_value::<SnapshotArgs>(args) {
                    Ok(a) if (64..=2048).contains(&a.max_edge) && (1..=128).contains(&a.limit) => a,
                    Ok(_) => return invalid("Use max_edge 64..2048 and limit 1..128."),
                    Err(error) => return invalid(&error.to_string()),
                };
                if a.root_element
                    .as_ref()
                    .is_some_and(|root| root.trim().is_empty() || root.len() > 512)
                {
                    return invalid("root_element must be nonempty and at most 512 bytes.");
                }
                if a.diff_from
                    .as_ref()
                    .is_some_and(|r| r.trim().is_empty() || r.len() > 128)
                {
                    return invalid("diff_from must be nonempty and at most 128 bytes.");
                }
                if let Err(error) = validate_element_budget(a.max_element_bytes).and_then(|()| {
                    rwi_core::ImageEncoding::resolve(
                        a.format,
                        a.quality,
                        rwi_core::ImageFormat::Jpeg,
                    )
                    .map(drop)
                    .map_err(|f| DeviceResult::error(&f.code, &f.next_step))
                }) {
                    return error;
                }
                // "last" resolves before this observation is retained, so the
                // base is the previous snapshot of the same target and subtree.
                let diff_base = a.diff_from.as_deref().map(|base| {
                    (base == LAST_SNAPSHOT)
                        .then(|| {
                            self.presentation.lock().ok().and_then(|mut c| {
                                c.last_observation_ref(&a.target, a.root_element.as_deref())
                            })
                        })
                        .flatten()
                        .unwrap_or_else(|| base.to_owned())
                });
                let prev_for_diff = diff_base.as_deref().and_then(|base| {
                    self.presentation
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
                    // A separate exact-current-binding visual read. It neither
                    // repairs AX, retries input, nor creates a usable input frame.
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
                    return degraded;
                }
                let d = &observed.data;
                let details = self.presentation.lock().ok().and_then(|mut c| {
                    c.retain_observation(d.clone(), &a.target, a.root_element.as_deref(), a.limit)
                });
                let (image, encoding_fallback) = if d["artifact_id"].is_null()
                    && d["scene"]["image_size"] == json!([0, 0])
                {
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
                        && let Ok(mut cache) = self.presentation.lock()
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
                let (elements, total) =
                    compact_controls_with_candidates(&rows, a.limit, &candidates);
                let omitted = total.saturating_sub(elements.len());
                let (view_id, input_reference_available) =
                    snapshot_input_view(&d["scene"], &image.data);
                if let Some(vid) = view_id.as_str()
                    && let Ok(mut cache) = self.presentation.lock()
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
                let budget_truncated = result.data.get("element_budget").is_some();
                let diff_eligible = result.data["blocked"] != json!(true)
                    && result.data["input_domain_fenced"] != json!(true)
                    && result.data["visual_only"] != json!(true);
                if let Some(ref_id) = details.as_deref()
                    && let Ok(mut cache) = self.presentation.lock()
                {
                    cache.mark_snapshot_delivered(ref_id, diff_eligible, budget_truncated);
                }
                result
            }
            "computer.click" => {
                let a = match serde_json::from_value::<ClickArgs>(args) {
                    Ok(a) => a,
                    Err(e) => return invalid(&e.to_string()),
                };
                if let Err(error) = validate_click_delivery(&a) {
                    return error;
                }
                let device_id = if a.delivery.is_some() {
                    match self.route_id("computer.act", &json!({"target":a.target})) {
                        Ok(device_id) => Some(device_id),
                        Err(error) => return error,
                    }
                } else {
                    None
                };
                let auto_semantic_action = if a.delivery.is_none()
                    && a.click_count == 1
                    && a.modifiers.is_empty()
                    && let ClickTarget::Element {
                        frame,
                        element,
                        action: None,
                    } = &a.at
                    && self.presentation.lock().ok().is_some_and(|mut cache| {
                        cache.semantic_only_press_available(&a.target, frame, element)
                    }) {
                    Some("AXPress")
                } else {
                    None
                };
                click_with_semantic_action(a, device_id, auto_semantic_action, call).await
            }
            "computer.reveal" => {
                let a = match serde_json::from_value::<RevealArgs>(args) {
                    Ok(a) => a,
                    Err(e) => return invalid(&e.to_string()),
                };
                reveal(a, call).await
            }
            "computer.type_text" => {
                let a = match serde_json::from_value::<TextArgs>(args) {
                    Ok(a) => a,
                    Err(e) => return invalid(&e.to_string()),
                };
                let args = match keyboard_action(a.frame, a.element, a.text, "text", 4096) {
                    Ok(args) => args,
                    Err(e) => return e,
                };
                leased(&a.target, &a.request_id, "computer.act_checked", args, call).await
            }
            "computer.press_key" => {
                let a = match serde_json::from_value::<KeyArgs>(args) {
                    Ok(a) => a,
                    Err(e) => return invalid(&e.to_string()),
                };
                let preparation = a.preparation;
                let value = match rwi_core::KeyChordPayload::encode(a.key, preparation) {
                    Ok(value) => value,
                    Err(e) => return invalid(&e.to_string()),
                };
                let limit = if preparation.is_some() { 512 } else { 128 };
                let args = match keyboard_action(a.frame, a.element, value, "key_chord", limit) {
                    Ok(args) => args,
                    Err(e) => return e,
                };
                let mut result =
                    leased(&a.target, &a.request_id, "computer.act_checked", args, call).await;
                if let Some(p) = preparation {
                    result.data["requested_preparation"] = json!(p);
                }
                result
            }
            "computer.drag" => {
                let a = match serde_json::from_value::<DragArgs>(args) {
                    Ok(a) => a,
                    Err(e) => return invalid(&e.to_string()),
                };
                let geometry = self
                    .presentation
                    .lock()
                    .ok()
                    .and_then(|mut cache| cache.view_geometry(&a.target, &a.view_id));
                drag(a, geometry, call).await
            }
            "computer.batch" => {
                let a = match serde_json::from_value::<BatchArgs>(args) {
                    Ok(a) => a,
                    Err(e) => return invalid(&e.to_string()),
                };
                let geometry = a.view_id.as_deref().and_then(|vid| {
                    self.presentation
                        .lock()
                        .ok()
                        .and_then(|mut cache| cache.view_geometry(&a.target, vid))
                });
                let cancel = context.ct.clone();
                let sleep = move |delay: std::time::Duration| {
                    let cancel = cancel.clone();
                    async move {
                        tokio::select! {
                            _ = cancel.cancelled() => false,
                            _ = tokio::time::sleep(delay) => true,
                        }
                    }
                };
                let mut presentation = self.presentation.clone();
                execute_with_presentation(a, geometry, call, sleep, &mut presentation).await
            }
            "computer.drag_between" => {
                let a: DragBetweenArgs = match serde_json::from_value(args) {
                    Ok(a) => a,
                    Err(_) => return invalid("Use the advertised paired endpoint schema."),
                };
                if let Err(error) = validate_drag_between(&a) {
                    return error;
                }
                if let Err(error) = self.paired_device(&a) {
                    return error;
                }
                paired_drag(a, call).await
            }
            _ => invalid("Unknown convenience tool."),
        }
    }
}

// Invocation-local bounded labels, never arguments/text or a global history.
// This is adapter wall time around invoke, not native CPU/capture time.
#[derive(Default)]
pub(super) struct CallTimings(Mutex<Vec<(&'static str, u64, std::time::Duration)>>);
impl CallTimings {
    pub(super) fn record(&self, tool: &'static str, elapsed: std::time::Duration) {
        if let Ok(mut rows) = self.0.lock() {
            if let Some(row) = rows.iter_mut().find(|r| r.0 == tool) {
                row.1 += 1;
                row.2 += elapsed;
            } else {
                rows.push((tool, 1, elapsed));
            }
        }
    }
    pub(super) fn rows(&self) -> Value {
        match self.0.lock() {
            Ok(rows) => {
                json!(rows.iter().map(|(tool, calls, elapsed)| {
                json!({"tool":tool,"calls":calls,"elapsed_ms":elapsed.as_millis() as u64})
            }).collect::<Vec<_>>())
            }
            Err(_) => Value::Null,
        }
    }
}
