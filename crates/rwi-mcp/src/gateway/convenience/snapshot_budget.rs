//! Bounded text budget and automatic delta base for `computer.snapshot`.
//!
//! `limit` bounds the number of projected controls; `max_element_bytes`
//! additionally bounds their serialized JSON so long names/values cannot blow
//! up model context. `diff_from: "last"` resolves to the newest retained
//! snapshot of the same target handle and subtree root, so long sessions can
//! request deltas without threading observation_ref values by hand. Both are
//! deterministic, adapter-local and never contact the device.
use super::*;

/// Sentinel accepted by `SnapshotArgs.diff_from` for the newest same-window base.
pub(super) const LAST_SNAPSHOT: &str = "last";
pub(super) const MIN_ELEMENT_BYTES: usize = 1024;
pub(super) const MAX_ELEMENT_BYTES: usize = 256 * 1024;

pub(super) fn default_element_bytes() -> usize {
    24 * 1024
}

fn json_len(v: &Value) -> usize {
    serde_json::to_vec(v).map_or(usize::MAX, |b| b.len())
}

/// Keep the preferred-order prefix of `elements` whose serialized JSON array
/// fits `max_bytes`. Returns a report only when rows were dropped; the full
/// rows stay pageable through `computer.controls(observation_ref, frame)`.
pub(super) fn apply_element_budget(elements: &mut Vec<Value>, max_bytes: usize) -> Option<Value> {
    let sizes: Vec<usize> = elements.iter().map(json_len).collect();
    // `[` + `]` plus one comma between consecutive rows.
    let total = 2 + sizes.iter().sum::<usize>() + sizes.len().saturating_sub(1);
    if total <= max_bytes {
        return None;
    }
    let mut used = 2;
    let mut keep = 0;
    for (index, size) in sizes.iter().enumerate() {
        let next = size + usize::from(index > 0);
        if used + next > max_bytes {
            break;
        }
        used += next;
        keep += 1;
    }
    let dropped = elements.len() - keep;
    elements.truncate(keep);
    Some(json!({
        "max_bytes": max_bytes,
        "used_bytes": used,
        "original_bytes": total,
        "dropped_elements": dropped,
        "next_step": "Raise max_element_bytes, narrow root_element, use diff_from=\"last\", or page with computer.controls(observation_ref, frame, query, offset)."
    }))
}

/// Apply the byte budget to a finished snapshot response. Runs after any diff
/// so dropped rows are never misreported as removed controls; a delta (which
/// clears `elements`) is already bounded by `limit` and left untouched.
pub(super) fn budget_snapshot_elements(data: &mut Value, max_bytes: usize) {
    let Some(elements) = data["elements"].as_array_mut() else {
        return;
    };
    if let Some(report) = apply_element_budget(elements, max_bytes) {
        let dropped = report["dropped_elements"].as_u64().unwrap_or(0);
        if let Some(omitted) = data["omitted_controls"].as_u64() {
            data["omitted_controls"] = json!(omitted + dropped);
        }
        data["element_budget"] = report;
    }
}

pub(super) fn validate_element_budget(max_bytes: usize) -> Result<(), DeviceResult> {
    if (MIN_ELEMENT_BYTES..=MAX_ELEMENT_BYTES).contains(&max_bytes) {
        Ok(())
    } else {
        Err(DeviceResult::error(
            "invalid_arguments",
            "max_element_bytes must be 1024..=262144 (default 24576).",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize, name_len: usize) -> Vec<Value> {
        (0..n)
            .map(|i| json!({"id": format!("e{i}"), "role": "button", "name": "x".repeat(name_len)}))
            .collect()
    }

    #[test]
    fn budget_is_noop_when_projection_fits() {
        let mut elements = rows(4, 8);
        let before = elements.clone();
        assert!(apply_element_budget(&mut elements, 4096).is_none());
        assert_eq!(elements, before);
    }

    #[test]
    fn budget_keeps_preferred_prefix_deterministically_and_reports_drop() {
        let mut elements = rows(64, 200);
        let mut again = elements.clone();
        let report = apply_element_budget(&mut elements, 2048).unwrap();
        assert_eq!(apply_element_budget(&mut again, 2048).unwrap(), report);
        assert_eq!(elements, again);
        assert!(!elements.is_empty());
        assert_eq!(elements[0]["id"], "e0");
        assert!(json_len(&Value::Array(elements.clone())) <= 2048);
        assert_eq!(
            report["used_bytes"].as_u64().unwrap() as usize,
            json_len(&Value::Array(elements.clone()))
        );
        assert_eq!(
            report["dropped_elements"].as_u64().unwrap() as usize,
            64 - elements.len()
        );
        assert!(report["original_bytes"].as_u64().unwrap() > 2048);
    }

    #[test]
    fn snapshot_budget_updates_omitted_and_leaves_delta_untouched() {
        let mut data =
            json!({"elements": rows(40, 300), "omitted_controls": 3, "available_controls": 43});
        budget_snapshot_elements(&mut data, MIN_ELEMENT_BYTES);
        let kept = data["elements"].as_array().unwrap().len();
        assert!(kept < 40);
        assert_eq!(
            data["omitted_controls"].as_u64().unwrap() as usize,
            3 + 40 - kept
        );
        assert_eq!(data["element_budget"]["max_bytes"], MIN_ELEMENT_BYTES);
        let mut delta = json!({"elements": null, "diff": {"mode": "delta", "added": rows(2, 4)}});
        let before = delta.clone();
        budget_snapshot_elements(&mut delta, MIN_ELEMENT_BYTES);
        assert_eq!(delta, before);
        assert!(validate_element_budget(MIN_ELEMENT_BYTES - 1).is_err());
        assert!(validate_element_budget(MAX_ELEMENT_BYTES + 1).is_err());
        assert!(validate_element_budget(default_element_bytes()).is_ok());
    }
}
