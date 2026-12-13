//! Adapter-local bounded retention cache for raw observations and delivered views.
//! Entries expire strictly after `TTL` without read-side lifetime renewal.
use super::*;

pub(super) struct Entry {
    pub(super) id: String,
    pub(super) expires_at: Instant,
    pub(super) tool: String,
    pub(super) target: Option<String>,
    pub(super) root_element: Option<String>,
    pub(super) projected_limit: Option<usize>,
    pub(super) diff_eligible: bool,
    pub(super) budget_truncated: bool,
    pub(super) preview_failed: bool,
    pub(super) data: Value,
    pub(super) bytes: usize,
    pub(super) sha: String,
}

pub(in crate::gateway) struct DiffObservation {
    pub data: Value,
    pub target: Option<String>,
    pub root_element: Option<String>,
    pub projected_limit: Option<usize>,
    pub budget_truncated: bool,
    pub preview_failed: bool,
}

pub(super) struct ViewEntry {
    pub(super) expires_at: Instant,
    pub(super) target: String,
    pub(super) view_id: String,
    pub(super) geometry: ViewGeometry,
}

impl Presentation {
    /// Retain nested-call metadata without projecting or treating it as native
    /// execution history. Same explicit adapter-local lifetime as observations.
    pub fn retain(&mut self, tool: &str, data: Value) -> Option<String> {
        self.retain_with_scope(tool, data, None, None, None)
    }

    /// Retain a raw `computer.observe` payload tagged with its owning target handle,
    /// caller-requested `root_element`, and caller-projected `limit` (all stored
    /// outside `data` so `computer.result` bytes and `metadata_sha256` stay untouched).
    pub(in crate::gateway) fn retain_observation(
        &mut self,
        data: Value,
        target: &str,
        root_element: Option<&str>,
        projected_limit: usize,
    ) -> Option<String> {
        self.retain_with_scope(
            "computer.observe",
            data,
            Some(target.to_owned()),
            root_element.map(str::to_owned),
            Some(projected_limit),
        )
    }

    fn retain_with_scope(
        &mut self,
        tool: &str,
        data: Value,
        target: Option<String>,
        root_element: Option<String>,
        projected_limit: Option<usize>,
    ) -> Option<String> {
        let (size, sha) = metadata_fingerprint(&data)?;
        self.make_room(size);
        // This is an adapter-local lookup token, not a native execution ID.
        // Keep all UUID entropy while dropping separators from the MCP surface.
        let id = uuid::Uuid::new_v4().simple().to_string();
        self.entries.push_back(Entry {
            id: id.clone(),
            expires_at: Instant::now() + TTL,
            tool: tool.into(),
            target,
            root_element,
            projected_limit,
            diff_eligible: false,
            budget_truncated: false,
            preview_failed: false,
            data,
            bytes: size,
            sha,
        });
        Some(id)
    }

    /// Record whether a retained snapshot was delivered cleanly to the caller
    /// and whether `max_element_bytes` truncated its projected `elements`.
    /// Stored outside `entry.data` so `computer.result` & SHA-256 stay intact.
    pub(in crate::gateway) fn mark_snapshot_delivered(
        &mut self,
        reference: &str,
        diff_eligible: bool,
        budget_truncated: bool,
    ) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.id == reference && e.tool == "computer.observe")
        {
            entry.diff_eligible = diff_eligible;
            entry.budget_truncated = budget_truncated;
        }
    }

    /// Mark an observation whose snapshot preview failed (`snapshot_preview_failed`)
    /// so it is never selected as `diff_from: "last"` or used for a delta.
    pub(in crate::gateway) fn mark_snapshot_preview_failed(&mut self, reference: &str) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|e| e.id == reference && e.tool == "computer.observe")
        {
            entry.diff_eligible = false;
            entry.preview_failed = true;
        }
    }

    pub(super) fn prune(&mut self) {
        let now = Instant::now();
        self.entries.retain(|e| now < e.expires_at);
        self.views.retain(|v| now < v.expires_at);
    }

    /// Remember the read-only affine mapping of a delivered view_id for
    /// multi-waypoint drag/batch geometry checks. Never grants input authority.
    pub(in crate::gateway) fn remember_view(
        &mut self,
        target: &str,
        view_id: &str,
        mapping: &Value,
    ) {
        self.prune();
        let Some(geometry) = ViewGeometry::from_mapping(mapping) else {
            return;
        };
        self.views
            .retain(|v| !(v.target == target && v.view_id == view_id));
        while self.views.len() >= CACHE_ENTRIES {
            self.views.pop_front();
        }
        self.views.push_back(ViewEntry {
            expires_at: Instant::now() + TTL,
            target: target.to_owned(),
            view_id: view_id.to_owned(),
            geometry,
        });
    }

    pub(in crate::gateway) fn view_geometry(
        &mut self,
        target: &str,
        view_id: &str,
    ) -> Option<ViewGeometry> {
        self.prune();
        self.views
            .iter()
            .rev()
            .find(|v| v.target == target && v.view_id == view_id)
            .map(|v| v.geometry.clone())
    }

    pub(super) fn make_room(&mut self, incoming_bytes: usize) {
        debug_assert!(incoming_bytes <= CACHE_BYTES);
        self.prune();
        while self.entries.len() >= CACHE_ENTRIES
            || self.entries.iter().map(|e| e.bytes).sum::<usize>() + incoming_bytes > CACHE_BYTES
        {
            self.entries.pop_front();
        }
    }

    /// Borrow the retained original rows without capture, RPC or lifetime renewal.
    #[cfg(test)]
    pub(in crate::gateway) fn observation_rows(
        &mut self,
        reference: &str,
        frame: &str,
    ) -> Result<&[Value], DeviceResult> {
        self.observation_data(reference, frame)?["scene"]["elements"]
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| {
                error(
                    "observation_shape_unknown",
                    "Retained data has no native element array.",
                )
            })
    }

    /// Same original observation/ref/frame/TTL, with no projection or renewal.
    pub(in crate::gateway) fn observation_data(
        &mut self,
        reference: &str,
        frame: &str,
    ) -> Result<&Value, DeviceResult> {
        self.prune();
        let entry = self.entries.iter().find(|e| e.id == reference).ok_or_else(|| {
            error(
                "observation_expired",
                "Retained observation is unavailable; obtain a new snapshot, never replay input.",
            )
        })?;
        if entry.tool != "computer.observe" || entry.data["frame"] != frame {
            return Err(error(
                "observation_frame_mismatch",
                "Use observation_ref and frame from the same snapshot.",
            ));
        }
        if !entry.data["scene"]["elements"].is_array() {
            return Err(error(
                "observation_shape_unknown",
                "Retained data has no native element array.",
            ));
        }
        Ok(&entry.data)
    }

    /// Non-renewing lookup of a prior `computer.observe` entry for `SnapshotArgs.diff_from`.
    /// Returns `None` on expiry, eviction, or non-observation handle so the caller
    /// falls back cleanly to a full snapshot rather than failing.
    /// Newest unexpired snapshot observation_ref of the same target handle and
    /// requested subtree root, for `diff_from: "last"`. Window/epoch/limit
    /// compatibility is still verified by the diff itself.
    pub(in crate::gateway) fn last_observation_ref(
        &mut self,
        target: &str,
        root_element: Option<&str>,
    ) -> Option<String> {
        self.prune();
        self.entries
            .iter()
            .rev()
            .find(|e| {
                e.tool == "computer.observe"
                    && e.diff_eligible
                    && !e.preview_failed
                    && e.target.as_deref() == Some(target)
                    && e.root_element.as_deref() == root_element
            })
            .map(|e| e.id.clone())
    }

    pub(in crate::gateway) fn observation_for_diff(
        &mut self,
        reference: &str,
    ) -> Option<DiffObservation> {
        self.prune();
        let entry = self
            .entries
            .iter()
            .find(|e| e.id == reference && e.tool == "computer.observe")?;
        Some(DiffObservation {
            data: entry.data.clone(),
            target: entry.target.clone(),
            root_element: entry.root_element.clone(),
            projected_limit: entry.projected_limit,
            budget_truncated: entry.budget_truncated,
            preview_failed: entry.preview_failed,
        })
    }

    /// Single-phase read-only check for `computer.click` (`RWI-TICKET-20261213-023(a)`,
    /// `AUDIT-20261213-020` P0-1 & P2-2): returns `true` iff the retained observation
    /// for `(target, frame)` is a `semantic_only` logical AX dialog AND its elements
    /// contain a unique element matching `element` that advertises `"AXPress"`.
    pub(in crate::gateway) fn semantic_only_press_available(
        &mut self,
        target: &str,
        frame: &str,
        element: &str,
    ) -> bool {
        self.prune();
        let Some(entry) = self.entries.iter().rev().find(|e| {
            e.tool == "computer.observe"
                && e.target.as_deref() == Some(target)
                && e.data["frame"].as_str() == Some(frame)
        }) else {
            return false;
        };
        let semantic_only =
            match entry.data["adapter_status"]["observation_consistency"]["semantic_only"].as_bool()
            {
                Some(flag) => flag,
                None => {
                    entry.data["artifact_id"].is_null()
                        && entry.data["scene"]["image_size"] == json!([0, 0])
                        && entry.data["scene"]["pixel_to_desktop"].is_null()
                }
            };
        if !semantic_only {
            return false;
        }
        let Some(elements) = entry.data["scene"]["elements"].as_array() else {
            return false;
        };
        let mut matches = elements
            .iter()
            .filter(|e| e.get("id").and_then(Value::as_str) == Some(element));
        let (Some(matched), None) = (matches.next(), matches.next()) else {
            return false;
        };
        matched
            .get("actions")
            .and_then(Value::as_array)
            .is_some_and(|actions| actions.iter().any(|a| a.as_str() == Some("AXPress")))
    }
}

#[cfg(test)]
mod semantic_only_click_tests {
    use super::*;

    fn semantic_obs(frame: &str, actions: Value) -> Value {
        json!({
            "frame": frame,
            "artifact_id": null,
            "adapter_status": {
                "observation_consistency": {
                    "semantic_only": true,
                    "window_context_stable": true
                }
            },
            "scene": {
                "image_size": [0, 0],
                "pixel_to_desktop": null,
                "elements": [
                    {"id": "ax-open", "name": "Open", "actions": actions},
                    {"id": "ax-label", "name": "Verify", "actions": []}
                ]
            }
        })
    }

    #[test]
    fn detects_axpress_only_for_matching_semantic_only_target_frame_and_element() {
        let mut p = Presentation::default();
        p.retain_observation(
            semantic_obs("f-gk", json!(["AXPress"])),
            "mac-host:gatekeeper",
            None,
            64,
        );
        assert!(p.semantic_only_press_available("mac-host:gatekeeper", "f-gk", "ax-open"));
        assert!(!p.semantic_only_press_available("mac-host:gatekeeper", "f-gk", "ax-label"));
        assert!(!p.semantic_only_press_available("mac-host:other", "f-gk", "ax-open"));
        assert!(!p.semantic_only_press_available("mac-host:gatekeeper", "f-other", "ax-open"));

        // Visual window (non-semantic-only) MUST return false.
        let mut visual = semantic_obs("f-vis", json!(["AXPress"]));
        visual["artifact_id"] = json!("art-1");
        visual["adapter_status"]["observation_consistency"]["semantic_only"] = json!(false);
        visual["scene"]["image_size"] = json!([800, 600]);
        p.retain_observation(visual, "mac-host:desktop", None, 64);
        assert!(!p.semantic_only_press_available("mac-host:desktop", "f-vis", "ax-open"));
    }
}
