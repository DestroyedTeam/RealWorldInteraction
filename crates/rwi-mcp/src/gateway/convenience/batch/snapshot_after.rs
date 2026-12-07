//! Post-batch snapshot projection, `Presentation` observation retention, and
//! inline semantic diff (`RWI-PROP-20261208-001`).
//!
//! Always runs against a fresh post-lease `computer.observe` result and reuses
//! `snapshot_diff::apply_snapshot_diff` (including all Rubric v1.7 fail-closed
//! target, window, `native_epoch`, `root_element`, `projected_limit`, and
//! unique-ID invariants).
use super::*;
use crate::gateway::presentation::{DiffObservation, Presentation};
use std::sync::{Arc, Mutex};

pub(super) const DEFAULT_BATCH_SNAPSHOT_LIMIT: usize = 64;

pub(in crate::gateway::convenience) trait BatchPresentation {
    fn remember_view(&mut self, target: &str, view_id: &str, mapping: &Value);
    fn retain_observation(
        &mut self,
        data: Value,
        target: &str,
        root_element: Option<&str>,
        projected_limit: usize,
    ) -> Option<String>;
    fn observation_for_diff(&mut self, reference: &str) -> Option<DiffObservation>;
}

impl BatchPresentation for Arc<Mutex<Presentation>> {
    fn remember_view(&mut self, target: &str, view_id: &str, mapping: &Value) {
        if let Ok(mut cache) = self.lock() {
            cache.remember_view(target, view_id, mapping);
        }
    }
    fn retain_observation(
        &mut self,
        data: Value,
        target: &str,
        root_element: Option<&str>,
        projected_limit: usize,
    ) -> Option<String> {
        self.lock()
            .ok()
            .and_then(|mut c| c.retain_observation(data, target, root_element, projected_limit))
    }
    fn observation_for_diff(&mut self, reference: &str) -> Option<DiffObservation> {
        self.lock()
            .ok()
            .and_then(|mut c| c.observation_for_diff(reference))
    }
}

impl BatchPresentation for Presentation {
    fn remember_view(&mut self, target: &str, view_id: &str, mapping: &Value) {
        Presentation::remember_view(self, target, view_id, mapping);
    }
    fn retain_observation(
        &mut self,
        data: Value,
        target: &str,
        root_element: Option<&str>,
        projected_limit: usize,
    ) -> Option<String> {
        Presentation::retain_observation(self, data, target, root_element, projected_limit)
    }
    fn observation_for_diff(&mut self, reference: &str) -> Option<DiffObservation> {
        Presentation::observation_for_diff(self, reference)
    }
}

#[cfg(test)]
pub(super) struct ViewOnlyHook<R>(pub R);

#[cfg(test)]
impl<R: FnMut(&str, &str, &Value)> BatchPresentation for ViewOnlyHook<R> {
    fn remember_view(&mut self, target: &str, view_id: &str, mapping: &Value) {
        (self.0)(target, view_id, mapping);
    }
    fn retain_observation(
        &mut self,
        _data: Value,
        _target: &str,
        _root_element: Option<&str>,
        _projected_limit: usize,
    ) -> Option<String> {
        None
    }
    fn observation_for_diff(&mut self, _reference: &str) -> Option<DiffObservation> {
        None
    }
}

pub(super) async fn capture_snapshot_after<F, Fut, P>(
    args: &BatchArgs,
    prev_for_diff: Option<&DiffObservation>,
    call: &mut F,
    presentation: &mut P,
) -> (Value, Vec<rwi_core::device::DeviceImage>)
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
    P: BatchPresentation,
{
    let obs = call(
        "computer.observe",
        json!({"target": args.target, "inline_image": false}),
        false,
    )
    .await;
    if obs.is_error {
        return (json!({"error": obs.data}), Vec::new());
    }
    let d = &obs.data;
    let limit = args.snapshot_limit.unwrap_or(DEFAULT_BATCH_SNAPSHOT_LIMIT);
    let obs_ref = presentation.retain_observation(d.clone(), &args.target, None, limit);
    let img = if d["artifact_id"].is_null() && d["scene"]["image_size"] == json!([0, 0]) {
        DeviceResult::value(
            json!({"view_id": null, "mapping": null, "input_reference_available": false}),
        )
    } else {
        call(
            "computer.image",
            json!({
                "target": args.target,
                "frame": d["frame"],
                "artifact_id": d["artifact_id"],
                "max_edge": args.max_edge
            }),
            false,
        )
        .await
    };
    if img.is_error {
        return (
            json!({"error": img.data, "observation_ref": obs_ref, "frame": d["frame"]}),
            Vec::new(),
        );
    }
    let (view_id, input_ref) = snapshot_input_view(&d["scene"], &img.data);
    if let Some(vid) = view_id.as_str() {
        presentation.remember_view(&args.target, vid, &img.data["mapping"]);
    }
    let rows = d["scene"]["elements"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let candidates = native_plain_display_candidates(d);
    let (elements, total) = compact_controls_with_candidates(&rows, limit, &candidates);
    let omitted = total.saturating_sub(elements.len());
    let mut snap = json!({
        "frame": d["frame"],
        "view_id": view_id,
        "window": snapshot_window(d),
        "mapping": img.data["mapping"],
        "input_reference_available": input_ref,
        "elements": elements,
        "available_controls": total,
        "omitted_controls": omitted,
        "native_complete": snapshot_native_complete(d),
        "observation_ref": obs_ref,
        "blocked": d["scene"]["blocked"],
        "mutation_ready": snapshot_mutation_ready(d),
    });
    promote_snapshot_occlusion(&mut snap, d);
    if let Some(base_ref) = args.diff_from.as_deref() {
        apply_snapshot_diff(
            &mut snap,
            base_ref,
            prev_for_diff,
            &args.target,
            None,
            d,
            limit,
        );
    }
    (snap, img.images)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::VecDeque, future::ready};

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

    fn mk_obs(frame: &str, epoch: &str, elements: Vec<Value>) -> Value {
        json!({
            "frame": frame,
            "artifact_id": null,
            "scene": {
                "binding": {
                    "scope": {"pid": 42, "window": "cgwindow:7"},
                    "native_epoch": epoch,
                    "mutation_context": {"window_title": "Test"}
                },
                "image_size": [0, 0],
                "blocked": false,
                "mutation_ready": true,
                "elements": elements
            },
            "adapter_status": {
                "observation_consistency": {
                    "ax_coverage_after": {"complete": true},
                    "window_occluded": false
                }
            }
        })
    }

    #[tokio::test]
    async fn batch_snapshot_after_retains_observation_ref_and_emits_inline_delta() {
        let mut cache = Presentation::default();
        let prev_rows: Vec<Value> = (0..16)
            .map(|i| mk_btn(i, &format!("Btn {i}"), "idle"))
            .collect();
        let mut next_rows = prev_rows.clone();
        next_rows[2] = mk_btn(2, "Btn 2", "active");

        let base_ref = cache
            .retain_observation(mk_obs("f0", "ep-1", prev_rows), "mac:w7", None, 64)
            .expect("retained base");

        let mut replies = VecDeque::from([DeviceResult::value(mk_obs("f1", "ep-1", next_rows))]);
        let args = BatchArgs {
            target: "mac:w7".into(),
            request_id: "batch-diff-1".into(),
            view_id: None,
            frame: None,
            actions: vec![BatchAction::Wait { ms: 10 }],
            stop_on_error: true,
            snapshot_after: true,
            max_edge: 1280,
            step_settle_ms: 0,
            diff_from: Some(base_ref.clone()),
            snapshot_limit: None,
        };
        let out = execute_with_presentation(
            args,
            None,
            |_tool, _args, _cleanup| ready(replies.pop_front().expect("reply")),
            |_d| ready(true),
            &mut cache,
        )
        .await;
        assert!(!out.is_error, "unexpected error: {}", out.data);
        let snap = &out.data["snapshot"];
        assert_eq!(snap["native_complete"], true);
        assert_eq!(snap["diff"]["mode"], "delta");
        assert_eq!(snap["diff"]["base_observation_ref"], base_ref);
        assert_eq!(snap["diff"]["unchanged_count"], 15);
        assert_eq!(snap["diff"]["changed"][0]["id"], "el-2");
        assert_eq!(snap["diff"]["changed"][0]["changes"]["value"], "active");
        assert!(snap["elements"].as_array().unwrap().is_empty());

        // Returned observation_ref is retained and readable via observation_data (`computer.controls`).
        let new_ref = snap["observation_ref"]
            .as_str()
            .expect("observation_ref present");
        let retained = cache
            .observation_data(new_ref, "f1")
            .expect("new batch observation retained");
        assert_eq!(retained["scene"]["elements"].as_array().unwrap().len(), 16);
    }

    #[tokio::test]
    async fn batch_diff_from_enforces_limit_change_and_rejects_snapshot_after_false() {
        let mut cache = Presentation::default();
        let rows: Vec<Value> = (0..10)
            .map(|i| mk_btn(i, &format!("Item {i}"), "v1"))
            .collect();
        let base_ref = cache
            .retain_observation(mk_obs("f0", "ep-1", rows.clone()), "mac:w7", None, 2)
            .expect("retained base");

        // 1. diff_from with snapshot_after=false must fail closed at validation.
        let bad = BatchArgs {
            target: "mac:w7".into(),
            request_id: "batch-bad-1".into(),
            view_id: None,
            frame: None,
            actions: vec![BatchAction::Wait { ms: 10 }],
            stop_on_error: true,
            snapshot_after: false,
            max_edge: 1280,
            step_settle_ms: 0,
            diff_from: Some(base_ref.clone()),
            snapshot_limit: None,
        };
        let err = execute_with_presentation(
            bad,
            None,
            |_t, _a, _c| ready(DeviceResult::value(json!({}))),
            |_d| ready(true),
            &mut cache,
        )
        .await;
        assert!(err.is_error);
        assert_eq!(err.data["code"], "invalid_arguments");

        // 2. Limit widening (2 -> 64) falls back honestly to full_fallback("limit_changed").
        let mut replies = VecDeque::from([DeviceResult::value(mk_obs("f1", "ep-1", rows))]);
        let wide = BatchArgs {
            target: "mac:w7".into(),
            request_id: "batch-wide-1".into(),
            view_id: None,
            frame: None,
            actions: vec![BatchAction::Wait { ms: 10 }],
            stop_on_error: true,
            snapshot_after: true,
            max_edge: 1280,
            step_settle_ms: 0,
            diff_from: Some(base_ref),
            snapshot_limit: Some(64),
        };
        let out = execute_with_presentation(
            wide,
            None,
            |_t, _a, _c| ready(replies.pop_front().expect("reply")),
            |_d| ready(true),
            &mut cache,
        )
        .await;
        assert!(!out.is_error);
        assert_eq!(out.data["snapshot"]["diff"]["mode"], "full_fallback");
        assert_eq!(
            out.data["snapshot"]["diff"]["fallback_reason"],
            "limit_changed"
        );
        assert_eq!(
            out.data["snapshot"]["elements"].as_array().unwrap().len(),
            10
        );
    }

    #[tokio::test]
    async fn batch_diff_from_falls_back_on_epoch_root_and_duplicate_id_and_propagates_errors() {
        let mut cache = Presentation::default();
        let rows: Vec<Value> = (0..6)
            .map(|i| mk_btn(i, &format!("Item {i}"), "v1"))
            .collect();
        let base_ref = cache
            .retain_observation(mk_obs("f0", "ep-1", rows.clone()), "mac:w7", None, 64)
            .expect("retained base");
        let scoped_ref = cache
            .retain_observation(
                mk_obs("f0s", "ep-1", rows.clone()),
                "mac:w7",
                Some("panel-alpha"),
                64,
            )
            .expect("retained scoped");

        let make_args = |req: &str, diff_from: Option<String>| BatchArgs {
            target: "mac:w7".into(),
            request_id: req.into(),
            view_id: None,
            frame: None,
            actions: vec![BatchAction::Wait { ms: 10 }],
            stop_on_error: true,
            snapshot_after: true,
            max_edge: 1280,
            step_settle_ms: 0,
            diff_from,
            snapshot_limit: Some(64),
        };

        // 1. window_epoch_changed -> full_fallback
        let mut r_epoch = VecDeque::from([DeviceResult::value(mk_obs("f1", "ep-2", rows.clone()))]);
        let out_epoch = execute_with_presentation(
            make_args("batch-ep-1", Some(base_ref.clone())),
            None,
            |_t, _a, _c| ready(r_epoch.pop_front().expect("reply")),
            |_d| ready(true),
            &mut cache,
        )
        .await;
        assert!(!out_epoch.is_error);
        assert_eq!(out_epoch.data["snapshot"]["diff"]["mode"], "full_fallback");
        assert_eq!(
            out_epoch.data["snapshot"]["diff"]["fallback_reason"],
            "window_epoch_changed"
        );

        // 2. root_element_changed (cached scoped panel vs full-window batch observe) -> full_fallback
        let mut r_root = VecDeque::from([DeviceResult::value(mk_obs("f2", "ep-1", rows.clone()))]);
        let out_root = execute_with_presentation(
            make_args("batch-root-1", Some(scoped_ref)),
            None,
            |_t, _a, _c| ready(r_root.pop_front().expect("reply")),
            |_d| ready(true),
            &mut cache,
        )
        .await;
        assert!(!out_root.is_error);
        assert_eq!(out_root.data["snapshot"]["diff"]["mode"], "full_fallback");
        assert_eq!(
            out_root.data["snapshot"]["diff"]["fallback_reason"],
            "root_element_changed"
        );

        // 3. Duplicate element IDs -> unstable_element_ids full_fallback
        let dup_rows = vec![
            mk_btn(1, "Dup A", "v1"),
            mk_btn(1, "Dup B", "v2"),
            mk_btn(2, "C", "v3"),
        ];
        let mut r_dup = VecDeque::from([DeviceResult::value(mk_obs("f3", "ep-1", dup_rows))]);
        let out_dup = execute_with_presentation(
            make_args("batch-dup-1", Some(base_ref)),
            None,
            |_t, _a, _c| ready(r_dup.pop_front().expect("reply")),
            |_d| ready(true),
            &mut cache,
        )
        .await;
        assert!(!out_dup.is_error);
        assert_eq!(out_dup.data["snapshot"]["diff"]["mode"], "full_fallback");
        assert_eq!(
            out_dup.data["snapshot"]["diff"]["fallback_reason"],
            "unstable_element_ids"
        );

        // 4. observe failure surfaced in snapshot.error without crashing batch
        let mut r_obs_err = VecDeque::from([DeviceResult::error(
            "window_not_found",
            "Rebind target window.",
        )]);
        let out_obs_err = execute_with_presentation(
            make_args("batch-obs-err", None),
            None,
            |_t, _a, _c| ready(r_obs_err.pop_front().expect("reply")),
            |_d| ready(true),
            &mut cache,
        )
        .await;
        assert!(!out_obs_err.is_error);
        assert_eq!(
            out_obs_err.data["snapshot"]["error"]["code"],
            "window_not_found"
        );

        // 5. image failure surfaced cleanly in snapshot.error while retaining observation_ref
        let mut obs_with_art = mk_obs("f4", "ep-1", rows);
        obs_with_art["artifact_id"] = json!("art-4");
        let mut r_img_err = VecDeque::from([
            DeviceResult::value(obs_with_art),
            DeviceResult::error("artifact_expired", "Re-observe target."),
        ]);
        let out_img_err = execute_with_presentation(
            make_args("batch-img-err", None),
            None,
            |_t, _a, _c| ready(r_img_err.pop_front().expect("reply")),
            |_d| ready(true),
            &mut cache,
        )
        .await;
        assert!(!out_img_err.is_error);
        assert_eq!(
            out_img_err.data["snapshot"]["error"]["code"],
            "artifact_expired"
        );
        assert!(out_img_err.data["snapshot"]["observation_ref"].is_string());
    }
}
