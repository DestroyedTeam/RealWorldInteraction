//! Platform-neutral semantic diff projection for `computer.snapshot` (`PROP-007`).
//!
//! Always runs against a fresh `computer.observe` result and never reuses stale
//! frames, views, or occlusion states. Falls back honestly to full `elements`
//! whenever the base reference is expired/unknown, targets a different window
//! or subtree, or produces a diff that is not strictly smaller than the full
//! projected element list.
use super::*;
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

/// Apply optional `SnapshotArgs.diff_from` onto the fresh snapshot response.
/// On `mode == "delta"`, clears redundant `elements` (full rows remain in
/// `observation_ref` for `computer.controls`) and attaches `diff`.
/// On `mode == "full_fallback"`, leaves `elements` intact and attaches `diff`.
pub(super) fn apply_snapshot_diff(
    result_data: &mut Value,
    base_ref: &str,
    prev: Option<&(Value, Option<String>)>,
    current_target: &str,
    current_obs: &Value,
    limit: usize,
) {
    let Some((prev_obs, prev_target)) = prev else {
        result_data["diff"] = fallback(base_ref, "base_observation_expired_or_unknown");
        return;
    };
    if prev_target.as_deref() != Some(current_target) {
        result_data["diff"] = fallback(base_ref, "target_changed");
        return;
    }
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
    if obs_root_element(prev_obs) != obs_root_element(current_obs) {
        result_data["diff"] = fallback(base_ref, "root_element_changed");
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
        if let Some(id) = el["id"].as_str() {
            prev_by_id.insert(id, el);
        } else {
            result_data["diff"] = fallback(base_ref, "unstable_element_ids");
            return;
        }
    }

    let mut curr_ids: HashSet<&str> = HashSet::with_capacity(current_elements.len());
    let mut added: Vec<Value> = Vec::new();
    let mut changed: Vec<Value> = Vec::new();
    let mut unchanged_count: usize = 0;

    for curr in current_elements {
        let Some(id) = curr["id"].as_str() else {
            result_data["diff"] = fallback(base_ref, "unstable_element_ids");
            return;
        };
        curr_ids.insert(id);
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
        json!({
            "frame": frame,
            "scene": {
                "binding": {
                    "scope": {"pid": pid, "window": window},
                    "mutation_context": {"window_title": "Test"}
                },
                "elements": elements
            },
            "adapter_status": {
                "observation_consistency": {
                    "ax_coverage_after": {"complete": true}
                }
            }
        })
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

    #[test]
    fn single_control_change_emits_compact_delta_and_preserves_fresh_frame() {
        let prev_rows: Vec<Value> = (0..20)
            .map(|i| mk_btn(i, &format!("Item {i}"), "idle"))
            .collect();
        let mut curr_rows = prev_rows.clone();
        curr_rows[3] = mk_btn(3, "Item 3", "selected");
        curr_rows.remove(18);
        curr_rows.push(mk_btn(99, "New Item", "fresh"));

        let prev_obs = mk_obs("f1", 42, "cgwindow:7", prev_rows);
        let curr_obs = mk_obs("f2", 42, "cgwindow:7", curr_rows.clone());
        let (curr_els, _) =
            compact_controls_with_candidates(&curr_rows, 64, &std::collections::BTreeSet::new());
        let mut out = json!({"frame": "f2", "view_id": "v2", "elements": curr_els.clone()});

        apply_snapshot_diff(
            &mut out,
            "obs-ref-1",
            Some(&(prev_obs, Some("mac:w7".into()))),
            "mac:w7",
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
        apply_snapshot_diff(&mut out_exp, "expired", None, "mac:w7", &curr_obs, 64);
        assert_eq!(out_exp["diff"]["mode"], "full_fallback");
        assert_eq!(
            out_exp["diff"]["fallback_reason"],
            "base_observation_expired_or_unknown"
        );
        assert_eq!(out_exp["elements"].as_array().unwrap().len(), 3);

        // 2. Different window / PID
        let other_obs = mk_obs("f1", 42, "cgwindow:999", rows.clone());
        let mut out_win = json!({"elements": curr_els.clone()});
        apply_snapshot_diff(
            &mut out_win,
            "ref-other",
            Some(&(other_obs, Some("mac:w7".into()))),
            "mac:w7",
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
        let old_obs = mk_obs("f1", 42, "cgwindow:7", old_rows);
        let mut out_big = json!({"elements": curr_els.clone()});
        apply_snapshot_diff(
            &mut out_big,
            "ref-big",
            Some(&(old_obs, Some("mac:w7".into()))),
            "mac:w7",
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
    fn presentation_cache_roundtrip_enforces_target_and_root_element_identity() {
        let mut cache = crate::gateway::presentation::Presentation::default();
        let rows: Vec<Value> = (0..12)
            .map(|i| mk_btn(i, &format!("Row {i}"), "v1"))
            .collect();
        let mut base_obs = mk_obs("f1", 7, "cgwindow:55", rows.clone());
        base_obs["adapter_status"]["observation_consistency"]["ax_coverage_after"]["root_element"] =
            json!("table-root");
        let base_ref = cache
            .retain_observation(base_obs, "mac:w55")
            .expect("retained");

        // Different target string must trigger `target_changed` fallback.
        let prev = cache.observation_for_diff(&base_ref);
        let curr_obs = mk_obs("f2", 7, "cgwindow:55", rows.clone());
        let (curr_els, _) =
            compact_controls_with_candidates(&rows, 64, &std::collections::BTreeSet::new());
        let mut out_target = json!({"elements": curr_els.clone()});
        apply_snapshot_diff(
            &mut out_target,
            &base_ref,
            prev.as_ref(),
            "mac:other-target",
            &curr_obs,
            64,
        );
        assert_eq!(out_target["diff"]["mode"], "full_fallback");
        assert_eq!(out_target["diff"]["fallback_reason"], "target_changed");

        // Same target & window, but changed root_element scope triggers `root_element_changed`.
        let mut out_root = json!({"elements": curr_els});
        apply_snapshot_diff(
            &mut out_root,
            &base_ref,
            prev.as_ref(),
            "mac:w55",
            &curr_obs,
            64,
        );
        assert_eq!(out_root["diff"]["mode"], "full_fallback");
        assert_eq!(out_root["diff"]["fallback_reason"], "root_element_changed");
    }
}
