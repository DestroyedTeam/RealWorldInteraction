//! Exact engine observation methods, separated by responsibility.
use super::*;

fn is_valid_snake_case_error_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 || !bytes[0].is_ascii_lowercase() {
        return false;
    }
    let last = bytes[bytes.len() - 1];
    if !(last.is_ascii_lowercase() || last.is_ascii_digit()) {
        return false;
    }
    let mut prev_underscore = false;
    for &b in bytes {
        match b {
            b'a'..=b'z' | b'0'..=b'9' => prev_underscore = false,
            b'_' if !prev_underscore => prev_underscore = true,
            _ => return false,
        }
    }
    true
}

fn is_reserved_visual_fallback_code(code: &str) -> bool {
    crate::fault_class::class_for_code(code) == Some(crate::fault_class::FaultClass::PolicyDenied)
        || matches!(
            code,
            "unauthorized"
                | "unauthenticated"
                | "authentication_required"
                | "authentication_failed"
                | "forbidden"
                | "access_denied"
                | "policy_denied"
                | "lease_required"
                | "lease_error"
                | "lease_expired"
                | "lease_expired_during_dispatch"
                | "lease_conflict"
                | "desktop_busy"
                | "target_leased"
                | "invalid_lease_ttl"
                | "uncertain_journal"
                | "idempotency_conflict"
                | "receipt_error"
                | "journal_error"
                | "journal_corrupt"
                | "cancelled"
                | "canceled"
                | "operation_cancelled"
                | "operation_deadline"
                | "operation_finishing"
                | "operation_id_reused"
                | "operation_registry_unavailable"
                | "unknown_operation"
                | "invalid_operation_id"
                | "resource_release_uncertain"
        )
        || code.starts_with("auth_")
        || code.starts_with("authorization_")
        || code.starts_with("permission_")
        || code.starts_with("principal_")
        || code.starts_with("lease_")
        || code.starts_with("journal_")
        || code.starts_with("receipt_")
        || code.starts_with("idempotency_")
        || code.starts_with("operation_")
        || code.ends_with("_journal")
}

fn sanitize_visual_fallback_code(raw: Option<&str>) -> &str {
    raw.filter(|code| {
        is_valid_snake_case_error_code(code) && !is_reserved_visual_fallback_code(code)
    })
    .unwrap_or("ax_binding_unavailable")
}

pub(super) fn missing_binding_fault(snapshot: &Snapshot) -> Fault {
    if let Some(ctx) = &snapshot.visual_fallback {
        let code = sanitize_visual_fallback_code(
            ctx.ax_error.get("code").and_then(serde_json::Value::as_str),
        );
        let ax_code = ctx
            .ax_error
            .get("diagnostic")
            .and_then(|d| d.get("ax_error"))
            .and_then(serde_json::Value::as_i64);
        let detail = match ax_code {
            Some(n) => format!("{code} (AXError {n})"),
            None => code.to_owned(),
        };
        let mut error = fault(
            code,
            &format!(
                "The bound window observation degraded to visual-only because native accessibility failed ({detail}); no AX window binding frame is available. Retry observation or inspect ax_error diagnostic."
            ),
        );
        error.diagnostic = Some(Box::new(serde_json::json!({
            "reason": "visual_only_frame_missing_ax_binding",
            "visual_only": true,
            "fixed_binding": ctx.fixed_binding,
            "window_selected": ctx.window_selected,
            "ax_error": ctx.ax_error,
            "input_authority": false,
            "replay_allowed": false,
        })));
        return error;
    }
    fault(
        "target_binding_unknown",
        "Native window/PID binding is required.",
    )
}

fn extract_visual_fallback_ax_error(
    adapter_status: &serde_json::Value,
) -> Option<VisualFallbackContext> {
    let consistency = [
        adapter_status.get("observation_consistency"),
        adapter_status.get("consistency"),
        adapter_status.get("native_details").and_then(|d| {
            d.get("observation_consistency")
                .or_else(|| d.get("consistency"))
        }),
    ]
    .into_iter()
    .flatten()
    .find(|c| c.get("visual_only").and_then(serde_json::Value::as_bool) == Some(true))?;
    let ax_error = consistency
        .get("ax_error")
        .filter(|v| !v.is_null())?
        .clone();
    let fixed_binding = adapter_status
        .get("window_attachment")
        .and_then(|w| w.get("fixed_binding"))
        .and_then(serde_json::Value::as_bool);
    let window_selected = adapter_status
        .get("window_selected")
        .and_then(serde_json::Value::as_bool);
    if fixed_binding != Some(true) && window_selected != Some(true) {
        return None;
    }
    Some(VisualFallbackContext {
        ax_error,
        fixed_binding,
        window_selected,
    })
}

impl Engine {
    pub fn observe(&mut self, target: &str) -> Result<Observation> {
        self.observe_with_region(target, None)
    }
    pub fn observe_with_region(
        &mut self,
        target: &str,
        region: Option<[u32; 4]>,
    ) -> Result<Observation> {
        self.observe_with_options(target, region, None)
    }
    pub fn observe_with_options(
        &mut self,
        target: &str,
        region: Option<[u32; 4]>,
        root_element: Option<&str>,
    ) -> Result<Observation> {
        // Monotonic wall diagnostics only: no new native read or input authority.
        let observation_started = Instant::now();
        let wall_ms = |start: Instant| start.elapsed().as_secs_f64() * 1000.0;
        if let Some(root) = root_element
            && (root.trim().is_empty() || root.len() > 512)
        {
            return Err(fault(
                "invalid_arguments",
                "root_element must be 1..=512 non-blank characters.",
            ));
        }
        operation::checkpoint("observe")?;
        let phase = Instant::now();
        let mut scene = self.scene(target, region, root_element)?;
        let scene_ms = wall_ms(phase);
        operation::checkpoint("capture_returned")?;
        let frame = id();
        let mut artifact = None;
        let mut hash = None;
        let phase = Instant::now();
        if scene.png.len() > MAX_FRAME_BYTES {
            return Err(fault(
                "screenshot_size_limit",
                "Native PNG exceeds the 32 MiB original-artifact limit; distinguish capture from encoding/transport. Do not change desktop resolution.",
            ));
        }
        if !scene.png.is_empty() {
            let bytes = std::mem::take(&mut scene.png);
            let h = digest(&bytes);
            let aid = id();
            while self.artifact_bytes() + bytes.len() > ARTIFACT_BUDGET
                || self.artifacts.len() >= SNAPSHOT_LIMIT
            {
                self.artifacts.pop_front();
            }
            self.artifacts.push_back(Artifact {
                id: aid.clone(),
                bytes,
                hash: h.clone(),
            });
            artifact = Some(aid);
            hash = Some(h);
        }
        let artifact_retention_ms = wall_ms(phase);
        let phase = Instant::now();
        if serde_json::to_vec(&scene)
            .map_err(|_| fault("invalid_scene", "Inspect adapter metadata."))?
            .len()
            > 256 * 1024
        {
            return Err(fault(
                "observation_budget",
                "Narrow the accessibility tree.",
            ));
        }
        let scene_budget_serialization_ms = wall_ms(phase);
        let phase = Instant::now();
        let popups = match &scene.binding {
            Some(binding) => self
                .backend(target)?
                .popups(&binding.scope)
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let popups_ms = wall_ms(phase);
        let phase = Instant::now();
        let mut adapter_status = self.backend(target)?.capabilities();
        let capabilities_ms = wall_ms(phase);
        let phase = Instant::now();
        let sensitive_element_ids: Vec<String> =
            adapter_status["native_details"]["uia"]["walk"]["details"]
                .as_array()
                .or_else(|| adapter_status["uia"]["walk"]["details"].as_array())
                .into_iter()
                .flatten()
                .filter(|r| r["password"] == true)
                .filter_map(|r| r["element_id"].as_str().map(str::to_owned))
                .collect();
        let visual_fallback = if scene.binding.is_none() {
            extract_visual_fallback_ax_error(&adapter_status)
        } else {
            None
        };
        self.snapshots.push_back((
            frame.clone(),
            Snapshot {
                target: target.into(),
                at: Instant::now(),
                scene: scene.clone(),
                artifact_id: artifact.clone(),
                source_region: region,
                sensitive_element_ids,
                visual_fallback,
            },
        ));
        while self.snapshots.len() > SNAPSHOT_LIMIT {
            self.snapshots.pop_front();
        }
        let snapshot_retention_ms = wall_ms(phase);
        if let Some(capabilities) = adapter_status.as_object_mut() {
            capabilities.insert(
                "input_proposal_max_age_ms".into(),
                serde_json::json!(INPUT_PROPOSAL_MAX_AGE_SECS * 1000),
            );
            // Snapshot's default projection does not include this field. The
            // original observation/details cache retains it for explicit reads.
            capabilities.entry("observation_wall_timings".to_owned()).or_insert_with(|| {
                serde_json::json!({
                    "units":"ms",
                    "clock":"monotonic_wall",
                    "source_scope":"core_engine_observe_only",
                    "excludes":["Agent_admission_queue","Agent_serialization","device_RPC","MCP","Host"],
                    "cpu_measured":false,
                    "phase_accounting_complete":false,
                    "success_only":true,
                    "input_authority_created":false,
                    "scene_ms":scene_ms,
                    "artifact_retention_ms":artifact_retention_ms,
                    "scene_budget_serialization_ms":scene_budget_serialization_ms,
                    "snapshot_retention_ms":snapshot_retention_ms,
                    "popups_ms":popups_ms,
                    "capabilities_ms":capabilities_ms,
                    "total_ms":wall_ms(observation_started)
                })
            });
        }
        Ok(Observation {
            frame,
            artifact_id: artifact,
            png_sha256: hash,
            scene,
            popups,
            adapter_status,
        })
    }
    pub fn artifact_bytes(&self) -> usize {
        self.artifacts.iter().map(|a| a.bytes.len()).sum()
    }
    pub fn snapshot_count(&self) -> usize {
        self.snapshots.len()
    }
    pub fn artifact(
        &self,
        aid: &str,
        offset: usize,
        length: usize,
    ) -> Result<(Vec<u8>, String, usize)> {
        let a = self.artifacts.iter().find(|a| a.id == aid).ok_or_else(|| {
            fault(
                "artifact_expired",
                "Capture again; artifacts are held under a 64 MiB total budget.",
            )
        })?;
        if length == 0 || length > INLINE_BYTES || offset > a.bytes.len() {
            return Err(fault(
                "invalid_range",
                "Use a bounded byte range within the raw PNG.",
            ));
        }
        let end = offset.saturating_add(length).min(a.bytes.len());
        Ok((a.bytes[offset..end].to_vec(), a.hash.clone(), a.bytes.len()))
    }
    /// Internal full-original access for bounded view encoding; not a raw transport chunk.
    pub fn original(&self, target: &str, frame: &str, aid: &str) -> Result<(&[u8], &Scene)> {
        let s = self.snapshot(target, frame)?;
        let a = self
            .artifacts
            .iter()
            .find(|a| a.id == aid)
            .ok_or_else(|| fault("artifact_expired", "Observe again."))?;
        if s.artifact_id.as_deref() != Some(aid) {
            return Err(fault(
                "artifact_frame_mismatch",
                "Use the original artifact from this exact frame.",
            ));
        }
        Ok((&a.bytes, &s.scene))
    }
    pub(super) fn snapshot(&self, target: &str, frame: &str) -> Result<&Snapshot> {
        self.snapshots
            .iter()
            .find(|(id, s)| id == frame && s.target == target)
            .map(|(_, s)| s)
            .ok_or_else(|| fault("unknown_frame", "Observe this exact target again."))
    }
    pub fn resolve(&mut self, target: &str, frame: &str, locator: Locator) -> Result<Resolved> {
        self.resolve_action(target, frame, locator, None)
    }
    pub(super) fn resolve_action(
        &mut self,
        target: &str,
        frame: &str,
        locator: Locator,
        native_action: Option<&str>,
    ) -> Result<Resolved> {
        let use_local_anchor = self.backend(target)?.local_pixel_anchor();
        let snapshot = self.snapshot(target, frame)?;
        let scene = &snapshot.scene;
        let binding = scene
            .binding
            .as_ref()
            .ok_or_else(|| missing_binding_fault(snapshot))?;
        let mut scope = binding.scope.clone();
        let mut element_revision = None;
        let placement_only = matches!(locator, Locator::Window);
        let mut pixel = None;
        let mut red_marker_cluster = false;
        let point = match locator {
            locator @ (Locator::Semantic { .. } | Locator::Element { .. }) => {
                let matches = scene
                    .elements
                    .iter()
                    .filter(|e| match &locator {
                        Locator::Semantic { name } => e.name == *name,
                        Locator::Element { id } => e.id == *id,
                        _ => false,
                    })
                    .collect::<Vec<_>>();
                if matches.is_empty() {
                    return Err(fault(
                        "element_not_found",
                        "Element not found in this frame (a click/act receipt frame retains only its revalidated element; use a full computer.snapshot frame).",
                    ));
                }
                if matches.len() > 1 {
                    return Err(fault(
                        "ambiguous_target",
                        "Choose one grounded visible element.",
                    ));
                }
                let e = matches[0];
                if let Some(action) = native_action {
                    if !e.actions.iter().any(|a| a == action) {
                        return Err(fault(
                            "unsupported_action",
                            "The exact element does not advertise this native action; no input sent. Use its observed actions, not a pointer fallback.",
                        ));
                    }
                    if e.enabled == Some(false) {
                        return Err(fault(
                            "element_disabled",
                            "The exact observed element is disabled; no native action sent.",
                        ));
                    }
                } else if e.visible != Some(true) || e.occluded != Some(false) {
                    if snapshot.sensitive_element_ids.iter().any(|id| id == &e.id) {
                        return Err(fault(
                            "sensitive_target_refused",
                            "Password or sensitive control is excluded from automation; no input sent.",
                        ));
                    }
                    let unavailable = e.visible == Some(false) || e.occluded == Some(true);
                    let mut error = fault(
                        "visibility_unknown",
                        if unavailable {
                            "Control is not positively visible and unobstructed. Inspect retained native visibility metadata; no input sent, never replay."
                        } else {
                            "Native hit visibility is unproven, not confirmed occlusion. Inspect retained native hit metadata; no input sent, never replay."
                        },
                    );
                    let mut diag = serde_json::json!({
                        "reason": if unavailable { "native_visibility_unavailable" } else { "native_hit_visibility_unproven" },
                        "visible": e.visible, "occluded": e.occluded,
                        "input_authority": false, "native_input_dispatched": false, "replay_allowed": false,
                    });
                    if scope.window.starts_with("cgwindow:") {
                        diag["retained_metadata_pointer"] =
                            serde_json::json!("/adapter_status/ax_hit_diagnostics");
                    } else if scope.window.starts_with("hwnd:") {
                        diag["retained_metadata_pointer"] =
                            serde_json::json!("/adapter_status/native_details/uia/walk/details");
                    }
                    error.diagnostic = Some(Box::new(diag));
                    return Err(error);
                }
                scope.element = Some(e.id.clone());
                element_revision = Some(e.action_revision(native_action));
                e.point
            }
            Locator::Window => {
                scope.element = None;
                // This reference is rejected by every input intent. A logical
                // AX dialog has no bitmap or pixel mapping, yet an exact native
                // backend may still place its window. Never invent a mapping:
                // the finite zero is only a non-input placeholder in Resolved.
                scene
                    .pixel_to_desktop
                    .map_or([0.0, 0.0], |[a, b, c, d, e, f]| {
                        let (x, y) = (
                            scene.image_size[0] as f64 / 2.0,
                            scene.image_size[1] as f64 / 2.0,
                        );
                        [a * x + c * y + e, b * x + d * y + f]
                    })
            }
            Locator::Pixel { x, y } => {
                if !x.is_finite()
                    || !y.is_finite()
                    || x < 0.0
                    || y < 0.0
                    || x >= scene.image_size[0] as f64
                    || y >= scene.image_size[1] as f64
                {
                    return Err(fault(
                        "outside_frame",
                        "Use coordinates inside the original image.",
                    ));
                }
                let [a, b, c, d, e, f] = scene.pixel_to_desktop.ok_or_else(|| {
                    fault(
                        "coordinate_mapping_unknown",
                        "Do not assume scale=1 or host coordinates for a guest.",
                    )
                })?;
                scope.element = None;
                pixel = Some([x, y]);
                [a * x + c * y + e, b * x + d * y + f]
            }
            Locator::RedMarkerCluster { x, y } => {
                if !use_local_anchor {
                    return Err(fault(
                        "red_marker_anchor_unavailable",
                        "This native backend cannot revalidate a local marker cluster; no reference created.",
                    ));
                }
                if !x.is_finite()
                    || !y.is_finite()
                    || x < 0.0
                    || y < 0.0
                    || x >= scene.image_size[0] as f64
                    || y >= scene.image_size[1] as f64
                {
                    return Err(fault(
                        "outside_frame",
                        "Use coordinates inside the original image.",
                    ));
                }
                let [a, b, c, d, e, f] = scene.pixel_to_desktop.ok_or_else(|| {
                    fault(
                        "coordinate_mapping_unknown",
                        "Do not assume scale=1 or host coordinates for a guest.",
                    )
                })?;
                scope.element = None;
                pixel = Some([x, y]);
                red_marker_cluster = true;
                [a * x + c * y + e, b * x + d * y + f]
            }
        };
        if !point.iter().all(|p| p.is_finite()) {
            return Err(fault(
                "invalid_transform",
                "Inspect native layout metadata.",
            ));
        }
        let (pixel_anchor, pixel_anchor_creation_reason) = if let Some(pixel) = pixel
            && !red_marker_cluster
        {
            if !use_local_anchor {
                (None, Some("backend_not_opted_in"))
            } else if let Some(artifact_id) = &snapshot.artifact_id {
                if let Some(artifact) = self.artifacts.iter().find(|entry| &entry.id == artifact_id)
                {
                    match PixelAnchor::from_png_diagnosed(
                        &artifact.bytes,
                        scene.image_size,
                        pixel,
                        point,
                    ) {
                        Ok(anchor) => (Some(anchor), None),
                        Err(reason) => (None, Some(reason.as_str())),
                    }
                } else {
                    // The original frame still exists, but its identified bytes
                    // are no longer retained. Do not recreate from a new frame.
                    (None, Some("source_artifact_evicted"))
                }
            } else {
                (None, Some("source_artifact_absent"))
            }
        } else {
            // Semantic, placement and explicit red-marker references are not
            // ordinary pixel-anchor construction failures.
            (None, None)
        };
        let red_marker_anchor = if red_marker_cluster {
            let (pixel, artifact) = pixel.and_then(|pixel| {
                snapshot.artifact_id.as_ref().and_then(|id| {
                    self.artifacts
                        .iter()
                        .find(|artifact| &artifact.id == id)
                        .map(|artifact| (pixel, artifact))
                })
            }).ok_or_else(|| fault(
                "red_marker_anchor_unavailable",
                "A preserved native screenshot is required to anchor a red marker cluster; no reference created.",
            ))?;
            Some(RedMarkerAnchor::from_png(&artifact.bytes, scene.image_size, pixel, point).ok_or_else(|| fault(
                "red_marker_cluster_not_found",
                "The exact point must fall on one compact red marker in a local cluster; no reference created and no fallback was attempted.",
            ))?)
        } else {
            None
        };
        let r = Resolved {
            native_action: native_action.map(str::to_owned),
            reference: id(),
            target: target.into(),
            frame: frame.into(),
            point,
            scope,
            element_revision,
            placement_only,
            source_region: snapshot.source_region,
            pixel_anchor,
            pixel_anchor_used: false,
            red_marker_anchor,
        };
        self.refs.push_back(StoredReference {
            value: r.clone(),
            pixel_anchor_creation_reason,
        });
        while self.refs.len() > 256 {
            self.refs.pop_front();
        }
        Ok(r)
    }
}

#[cfg(all(test, feature = "fixture"))]
#[path = "engine_observation_tests.rs"]
mod observation_wall_tests;
#[cfg(test)]
mod visibility_tests;
