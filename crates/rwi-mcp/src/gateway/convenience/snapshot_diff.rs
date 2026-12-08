//! Platform-neutral semantic diff projection for `computer.snapshot` (`PROP-007`).
//!
//! Always runs against a fresh `computer.observe` result and never reuses stale
//! frames, views, or occlusion states. Falls back honestly to full `elements`
//! whenever the base reference is expired/unknown, targets a different window,
//! native epoch, subtree, or projection limit, contains unstable/duplicate
//! element IDs, or produces a diff that is not strictly smaller than the full
//! projected element list.
use super::*;
use crate::gateway::presentation::DiffObservation;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

fn json_len(v: &Value) -> usize {
    serde_json::to_vec(v).map_or(usize::MAX, |b| b.len())
}

fn fallback(base_ref: &str, reason: &'static str) -> Value {
    json!({
        "base_observation_ref": base_ref,
        "mode": "full_fallback",
        "fallback_reason": reason
    })
}

fn element_changes(prev: &Value, curr: &Value) -> Option<Value> {
    let (Some(pobj), Some(cobj)) = (prev.as_object(), curr.as_object()) else {
        return (prev != curr).then(|| curr.clone());
    };
    let mut changes = Map::new();
    for (k, v) in cobj {
        if k == "id" {
            continue;
        }
        if pobj.get(k) != Some(v) {
            changes.insert(k.clone(), v.clone());
        }
    }
    for k in pobj.keys() {
        if k != "id" && !cobj.contains_key(k) {
            changes.insert(k.clone(), Value::Null);
        }
    }
    (!changes.is_empty()).then_some(Value::Object(changes))
}

fn obs_root_element(obs: &Value) -> Option<&str> {
    obs["adapter_status"]["observation_consistency"]["ax_coverage_after"]["root_element"]
        .as_str()
        .or_else(|| obs["adapter_status"]["native_details"]["uia"]["walk"]["root_element"].as_str())
}

fn obs_native_epoch(obs: &Value) -> Option<&str> {
    obs["scene"]["binding"]["native_epoch"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
}

/// Apply optional `SnapshotArgs.diff_from` onto the fresh snapshot response.
/// On `mode == "delta"`, clears redundant `elements` (full rows remain in
/// `observation_ref` for `computer.controls`) and attaches `diff`.
/// On `mode == "full_fallback"`, leaves `elements` intact and attaches `diff`.
pub(super) fn apply_snapshot_diff(
    result_data: &mut Value,
    base_ref: &str,
    prev: Option<&DiffObservation>,
    current_target: &str,
    current_root_element: Option<&str>,
    current_obs: &Value,
    limit: usize,
) {
    let Some(prev) = prev else {
        result_data["diff"] = fallback(base_ref, "base_observation_expired_or_unknown");
        return;
    };
    if prev.target.as_deref() != Some(current_target) {
        result_data["diff"] = fallback(base_ref, "target_changed");
        return;
    }
    let prev_obs = &prev.data;
    let prev_win = snapshot_window(prev_obs);
    let curr_win = snapshot_window(current_obs);
    if prev_win.is_null() || curr_win.is_null() {
        result_data["diff"] = fallback(base_ref, "window_identity_unavailable");
        return;
    }
    if prev_win["window"] != curr_win["window"] || prev_win["pid"] != curr_win["pid"] {
        result_data["diff"] = fallback(base_ref, "window_changed");
        return;
    }
    match (obs_native_epoch(prev_obs), obs_native_epoch(current_obs)) {
        (Some(prev_epoch), Some(curr_epoch)) if prev_epoch == curr_epoch => {}
        _ => {
            result_data["diff"] = fallback(base_ref, "window_epoch_changed");
            return;
        }
    }
    if prev.root_element.as_deref() != current_root_element
        || obs_root_element(prev_obs) != obs_root_element(current_obs)
    {
        result_data["diff"] = fallback(base_ref, "root_element_changed");
        return;
    }
    if prev.projected_limit != Some(limit) {
        result_data["diff"] = fallback(base_ref, "limit_changed");
        return;
    }
    let Some(prev_rows) = prev_obs["scene"]["elements"].as_array() else {
        result_data["diff"] = fallback(base_ref, "base_elements_unavailable");
        return;
    };
    let Some(current_elements) = result_data["elements"].as_array() else {
        result_data["diff"] = fallback(base_ref, "current_elements_unavailable");
        return;
    };
    let prev_candidates = native_plain_display_candidates(prev_obs);
    let (prev_elements, _) = compact_controls_with_candidates(prev_rows, limit, &prev_candidates);

    let mut prev_by_id: HashMap<&str, &Value> = HashMap::with_capacity(prev_elements.len());
    for el in &prev_elements {
        let Some(id) = el["id"].as_str().filter(|s| !s.is_empty()) else {
            result_data["diff"] = fallback(base_ref, "unstable_element_ids");
            return;
        };
        if prev_by_id.insert(id, el).is_some() {
            result_data["diff"] = fallback(base_ref, "unstable_element_ids");
            return;
        }
    }

    let mut curr_ids: HashSet<&str> = HashSet::with_capacity(current_elements.len());
    let mut added: Vec<Value> = Vec::new();
    let mut changed: Vec<Value> = Vec::new();
    let mut unchanged_count: usize = 0;

    for curr in current_elements {
        let Some(id) = curr["id"].as_str().filter(|s| !s.is_empty()) else {
            result_data["diff"] = fallback(base_ref, "unstable_element_ids");
            return;
        };
        if !curr_ids.insert(id) {
            result_data["diff"] = fallback(base_ref, "unstable_element_ids");
            return;
        }
        match prev_by_id.get(id) {
            None => added.push(curr.clone()),
            Some(prev_el) => match element_changes(prev_el, curr) {
                None => unchanged_count += 1,
                Some(changes) => changed.push(json!({"id": id, "changes": changes})),
            },
        }
    }

    let removed: Vec<Value> = prev_elements
        .iter()
        .filter_map(|el| el["id"].as_str())
        .filter(|id| !curr_ids.contains(id))
        .map(|id| Value::String(id.to_owned()))
        .collect();

    let delta = json!({
        "base_observation_ref": base_ref,
        "mode": "delta",
        "added": added,
        "removed": removed,
        "changed": changed,
        "unchanged_count": unchanged_count
    });
    let full_bytes = json_len(&result_data["elements"]);
    let delta_bytes = json_len(&delta);
    if delta_bytes >= full_bytes {
        result_data["diff"] = json!({
            "base_observation_ref": base_ref,
            "mode": "full_fallback",
            "fallback_reason": "delta_not_smaller_than_full",
            "added_count": delta["added"].as_array().map_or(0, Vec::len),
            "removed_count": delta["removed"].as_array().map_or(0, Vec::len),
            "changed_count": delta["changed"].as_array().map_or(0, Vec::len),
            "unchanged_count": unchanged_count
        });
        return;
    }
    result_data["elements"] = Value::Array(Vec::new());
    result_data["diff"] = delta;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_obs(frame: &str, pid: u64, window: &str, elements: Vec<Value>) -> Value {
        mk_obs_with_epoch(frame, pid, window, Some("epoch-1"), elements)
    }

    fn mk_obs_with_epoch(
        frame: &str,
        pid: u64,
        window: &str,
        native_epoch: Option<&str>,
        elements: Vec<Value>,
    ) -> Value {
        let mut binding = json!({
            "scope": {"pid": pid, "window": window},
            "mutation_context": {"window_title": "Test"}
        });
        if let Some(ep) = native_epoch {
            binding["native_epoch"] = json!(ep);
        }
        json!({
            "frame": frame,
            "scene": {
                "binding": binding,
                "elements": elements
            },
            "adapter_status": {
                "observation_consistency": {
                    "ax_coverage_after": {"complete": true}
                }
            }
        })
    }

    fn mk_diff_obs(
        data: Value,
        target: &str,
        root_element: Option<&str>,
        projected_limit: Option<usize>,
    ) -> DiffObservation {
        DiffObservation {
            data,
            target: Some(target.to_owned()),
            root_element: root_element.map(str::to_owned),
            projected_limit,
        }
    }

    fn mk_btn(i: usize, name: &str, value: &str) -> Value {
        json!({
            "id": format!("el-{i}"),
            "role": "AXButton",
            "name": name,
            "value": value,
            "enabled": true,
            "bounds": {"x": (i * 20) as f64, "y": 10.0, "width": 80.0, "height": 28.0},
            "actions": ["AXPress"]
        })
    }

    fn mk_el(id: &str, name: &str, value: Option<&str>) -> Value {
        let mut element = json!({
            "id": id,
            "role": "AXButton",
            "name": name,
            "actions": ["AXPress"]
        });
        if let Some(value) = value {
            element["value"] = json!(value);
        }
        element
    }

    #[test]
    fn single_control_change_emits_compact_delta_and_preserves_fresh_frame() {
        let prev_rows: Vec<Value> = (0..20)
            .map(|i| mk_btn(i, &format!("Item {i}"), "idle"))
            .collect();
        let mut curr_rows = prev_rows.clone();
        curr_rows[3] = mk_btn(3, "Item 3", "selected");
        curr_rows.remove(18);
        curr_rows.push(mk_btn(99, "New Item", "fresh"));

        let prev_obs = mk_diff_obs(
            mk_obs("f1", 42, "cgwindow:7", prev_rows),
            "mac:w7",
            None,
            Some(64),
        );
        let curr_obs = mk_obs("f2", 42, "cgwindow:7", curr_rows.clone());
        let (curr_els, _) =
            compact_controls_with_candidates(&curr_rows, 64, &std::collections::BTreeSet::new());
        let mut out = json!({"frame": "f2", "view_id": "v2", "elements": curr_els});

        apply_snapshot_diff(
            &mut out,
            "obs-ref-1",
            Some(&prev_obs),
            "mac:w7",
            None,
            &curr_obs,
            64,
        );
        assert_eq!(out["frame"], "f2");
        assert_eq!(out["view_id"], "v2");
        assert_eq!(out["diff"]["mode"], "delta");
        assert_eq!(out["diff"]["base_observation_ref"], "obs-ref-1");
        assert_eq!(out["diff"]["unchanged_count"], 18);
        assert_eq!(out["diff"]["removed"], json!(["el-18"]));
        assert_eq!(out["diff"]["added"].as_array().unwrap().len(), 1);
        assert_eq!(out["diff"]["added"][0]["id"], "el-99");
        assert_eq!(out["diff"]["changed"].as_array().unwrap().len(), 1);
        assert_eq!(out["diff"]["changed"][0]["id"], "el-3");
        assert_eq!(out["diff"]["changed"][0]["changes"]["value"], "selected");
        assert!(out["elements"].as_array().unwrap().is_empty());
    }

    #[test]
    fn expired_cross_window_and_cost_exceeding_diffs_fall_back_honestly_to_full() {
        let rows: Vec<Value> = (0..3)
            .map(|i| mk_btn(i, &format!("Btn {i}"), "v1"))
            .collect();
        let curr_obs = mk_obs("f2", 42, "cgwindow:7", rows.clone());
        let (curr_els, _) =
            compact_controls_with_candidates(&rows, 64, &std::collections::BTreeSet::new());

        // 1. Expired / unknown base reference
        let mut out_exp = json!({"elements": curr_els.clone()});
        apply_snapshot_diff(&mut out_exp, "expired", None, "mac:w7", None, &curr_obs, 64);
        assert_eq!(out_exp["diff"]["mode"], "full_fallback");
        assert_eq!(
            out_exp["diff"]["fallback_reason"],
            "base_observation_expired_or_unknown"
        );
        assert_eq!(out_exp["elements"].as_array().unwrap().len(), 3);

        // 2. Different window / PID
        let other_obs = mk_diff_obs(
            mk_obs("f1", 42, "cgwindow:999", rows.clone()),
            "mac:w7",
            None,
            Some(64),
        );
        let mut out_win = json!({"elements": curr_els.clone()});
        apply_snapshot_diff(
            &mut out_win,
            "ref-other",
            Some(&other_obs),
            "mac:w7",
            None,
            &curr_obs,
            64,
        );
        assert_eq!(out_win["diff"]["mode"], "full_fallback");
        assert_eq!(out_win["diff"]["fallback_reason"], "window_changed");
        assert_eq!(out_win["elements"].as_array().unwrap().len(), 3);

        // 3. Complete replacement where delta >= full triggers cost-adaptive fallback
        let old_rows: Vec<Value> = (10..13)
            .map(|i| mk_btn(i, &format!("Old {i}"), "v0"))
            .collect();
        let old_obs = mk_diff_obs(
            mk_obs("f1", 42, "cgwindow:7", old_rows),
            "mac:w7",
            None,
            Some(64),
        );
        let mut out_big = json!({"elements": curr_els});
        apply_snapshot_diff(
            &mut out_big,
            "ref-big",
            Some(&old_obs),
            "mac:w7",
            None,
            &curr_obs,
            64,
        );
        assert_eq!(out_big["diff"]["mode"], "full_fallback");
        assert_eq!(
            out_big["diff"]["fallback_reason"],
            "delta_not_smaller_than_full"
        );
        assert_eq!(out_big["elements"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn presentation_cache_roundtrip_enforces_target_root_element_and_limit_without_mutating_sha() {
        let mut cache = crate::gateway::presentation::Presentation::default();
        let rows: Vec<Value> = (0..12)
            .map(|i| mk_btn(i, &format!("Row {i}"), "v1"))
            .collect();
        // Windows/legacy shape: `adapter_status` omits `root_element` entirely.
        let base_obs = mk_obs("f1", 7, "hwnd:55", rows.clone());
        let expected_sha = rwi_core::digest(&serde_json::to_vec(&base_obs).unwrap());
        let base_ref = cache
            .retain_observation(base_obs, "win:w55", Some("sub-table"), 2)
            .expect("retained");

        // Adapter-side metadata stays outside `entry.data` so `computer.result` & sha256 match verbatim.
        let read_back = cache.read(crate::gateway::presentation::ResultArgs {
            result_ref: base_ref.clone(),
            pointer: "/frame".into(),
            offset: 0,
            limit: 16,
            byte_offset: None,
        });
        assert!(!read_back.is_error);
        assert_eq!(read_back.data["metadata_sha256"], expected_sha);

        let prev = cache.observation_for_diff(&base_ref);
        let curr_obs = mk_obs("f2", 7, "hwnd:55", rows.clone());
        let (curr_els_2, _) =
            compact_controls_with_candidates(&rows, 2, &std::collections::BTreeSet::new());
        let (curr_els_64, _) =
            compact_controls_with_candidates(&rows, 64, &std::collections::BTreeSet::new());

        // 1. Different target string triggers `target_changed`.
        let mut out_target = json!({"elements": curr_els_2.clone()});
        apply_snapshot_diff(
            &mut out_target,
            &base_ref,
            prev.as_ref(),
            "win:other-target",
            Some("sub-table"),
            &curr_obs,
            2,
        );
        assert_eq!(out_target["diff"]["mode"], "full_fallback");
        assert_eq!(out_target["diff"]["fallback_reason"], "target_changed");

        // 2. Windows/legacy cross-subtree (even without `adapter_status.root_element`) triggers `root_element_changed`.
        let mut out_root = json!({"elements": curr_els_2});
        apply_snapshot_diff(
            &mut out_root,
            &base_ref,
            prev.as_ref(),
            "win:w55",
            None,
            &curr_obs,
            2,
        );
        assert_eq!(out_root["diff"]["mode"], "full_fallback");
        assert_eq!(out_root["diff"]["fallback_reason"], "root_element_changed");

        // 3. Projection limit widening (`limit=2 -> limit=64`) MUST fail closed so unseen controls never vanish.
        let mut out_limit = json!({"elements": curr_els_64});
        apply_snapshot_diff(
            &mut out_limit,
            &base_ref,
            prev.as_ref(),
            "win:w55",
            Some("sub-table"),
            &curr_obs,
            64,
        );
        assert_eq!(out_limit["diff"]["mode"], "full_fallback");
        assert_eq!(out_limit["diff"]["fallback_reason"], "limit_changed");
        assert_eq!(out_limit["elements"].as_array().unwrap().len(), 12);
    }

    #[test]
    fn epoch_change_missing_epoch_and_duplicate_ids_fail_closed_to_full_fallback() {
        let rows: Vec<Value> = (0..10)
            .map(|i| mk_btn(i, &format!("Btn {i}"), "v1"))
            .collect();
        let (curr_els, _) =
            compact_controls_with_candidates(&rows, 64, &std::collections::BTreeSet::new());
        // 1. Changed native_epoch (same PID & window handle) triggers `window_epoch_changed`.
        let prev_ep1 = mk_diff_obs(
            mk_obs_with_epoch("f1", 42, "cgwindow:7", Some("epoch-1"), rows.clone()),
            "mac:w7",
            None,
            Some(64),
        );
        let curr_ep2 = mk_obs_with_epoch("f2", 42, "cgwindow:7", Some("epoch-2"), rows.clone());
        let mut out_ep = json!({"elements": curr_els.clone()});
        apply_snapshot_diff(
            &mut out_ep,
            "ref-ep1",
            Some(&prev_ep1),
            "mac:w7",
            None,
            &curr_ep2,
            64,
        );
        assert_eq!(out_ep["diff"]["mode"], "full_fallback");
        assert_eq!(out_ep["diff"]["fallback_reason"], "window_epoch_changed");
        assert_eq!(out_ep["elements"].as_array().unwrap().len(), 10);
        // 2. Missing or blank native_epoch fails closed as `window_epoch_changed`.
        let curr_no_ep = mk_obs_with_epoch("f2", 42, "cgwindow:7", Some("   "), rows.clone());
        let mut out_no_ep = json!({"elements": curr_els.clone()});
        apply_snapshot_diff(
            &mut out_no_ep,
            "ref-ep1",
            Some(&prev_ep1),
            "mac:w7",
            None,
            &curr_no_ep,
            64,
        );
        assert_eq!(out_no_ep["diff"]["mode"], "full_fallback");
        assert_eq!(out_no_ep["diff"]["fallback_reason"], "window_epoch_changed");
        // 3. Duplicate element ID in `prev` triggers `unstable_element_ids`.
        let mut dup_prev_rows = rows.clone();
        dup_prev_rows[4]["id"] = json!("el-3");
        let prev_dup = mk_diff_obs(
            mk_obs("f1", 42, "cgwindow:7", dup_prev_rows),
            "mac:w7",
            None,
            Some(64),
        );
        let curr_clean = mk_obs("f2", 42, "cgwindow:7", rows.clone());
        let mut out_dup_prev = json!({"elements": curr_els});
        apply_snapshot_diff(
            &mut out_dup_prev,
            "ref-dup-prev",
            Some(&prev_dup),
            "mac:w7",
            None,
            &curr_clean,
            64,
        );
        assert_eq!(out_dup_prev["diff"]["mode"], "full_fallback");
        assert_eq!(
            out_dup_prev["diff"]["fallback_reason"],
            "unstable_element_ids"
        );
        assert_eq!(out_dup_prev["elements"].as_array().unwrap().len(), 10);
        // 4. Duplicate element ID in `current` triggers `unstable_element_ids`.
        let mut dup_curr_rows = rows;
        dup_curr_rows[5]["id"] = json!("el-2");
        let curr_dup = mk_obs("f2", 42, "cgwindow:7", dup_curr_rows.clone());
        let (dup_curr_els, _) = compact_controls_with_candidates(
            &dup_curr_rows,
            64,
            &std::collections::BTreeSet::new(),
        );
        let mut out_dup_curr = json!({"elements": dup_curr_els});
        apply_snapshot_diff(
            &mut out_dup_curr,
            "ref-ep1",
            Some(&prev_ep1),
            "mac:w7",
            None,
            &curr_dup,
            64,
        );
        assert_eq!(out_dup_curr["diff"]["mode"], "full_fallback");
        assert_eq!(
            out_dup_curr["diff"]["fallback_reason"],
            "unstable_element_ids"
        );
        assert_eq!(out_dup_curr["elements"].as_array().unwrap().len(), 10);
    }
    #[test]
    fn expanded_and_focused_transitions_emit_compact_delta_without_false_fallback() {
        let mut prev_rows: Vec<Value> = (0..8)
            .map(|i| mk_el(&format!("el-{i}"), &format!("Btn {i}"), None))
            .collect();
        prev_rows.push(json!({
            "id": "disc-1",
            "name": "Details",
            "role": "AXDisclosureTriangle",
            "actions": ["AXPress"],
            "expanded": false,
            "point": [40.0, 20.0],
            "visible": true,
            "occluded": false
        }));
        prev_rows.push(json!({
            "id": "input-1",
            "name": "Search",
            "role": "AXTextField",
            "actions": ["AXConfirm"],
            "focused": true,
            "point": [80.0, 20.0],
            "visible": true,
            "occluded": false
        }));
        let mut curr_rows = prev_rows.clone();
        curr_rows[8]["expanded"] = json!(true);
        curr_rows[8]["focused"] = json!(true);
        curr_rows[9].as_object_mut().unwrap().remove("focused");
        let prev = mk_diff_obs(
            mk_obs("f1", 42, "cgwindow:7", prev_rows),
            "mac:w7",
            None,
            Some(64),
        );
        let curr_obs = mk_obs("f2", 42, "cgwindow:7", curr_rows.clone());
        let (curr_els, _) =
            compact_controls_with_candidates(&curr_rows, 64, &std::collections::BTreeSet::new());
        let mut out = json!({"elements": curr_els});
        apply_snapshot_diff(
            &mut out,
            "ref-exp",
            Some(&prev),
            "mac:w7",
            None,
            &curr_obs,
            64,
        );
        assert_eq!(out["diff"]["mode"], "delta");
        assert_eq!(out["diff"]["unchanged_count"], 8);
        let changed = out["diff"]["changed"].as_array().unwrap();
        let disc = changed.iter().find(|c| c["id"] == "disc-1").unwrap();
        assert_eq!(disc["changes"]["expanded"], json!(true));
        assert_eq!(disc["changes"]["focused"], json!(true));
        let input = changed.iter().find(|c| c["id"] == "input-1").unwrap();
        assert_eq!(input["changes"]["focused"], Value::Null);
    }
}
