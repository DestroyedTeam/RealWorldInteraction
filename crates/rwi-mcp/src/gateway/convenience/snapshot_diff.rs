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
    if prev.preview_failed {
        result_data["diff"] = fallback(base_ref, "base_preview_failed");
        return;
    }
    if prev.budget_truncated {
        result_data["diff"] = fallback(base_ref, "base_budget_truncated");
        return;
    }
    if prev.data["scene"]["blocked"] == json!(true)
        || prev.data["input_domain_fenced"] == json!(true)
    {
        result_data["diff"] = fallback(base_ref, "base_blocked_or_fenced");
        return;
    }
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
#[path = "snapshot_diff_tests.rs"]
mod tests;
