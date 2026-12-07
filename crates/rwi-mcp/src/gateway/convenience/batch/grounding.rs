//! Post-mutation coordinate grounding and baseline window identity tracking for `computer.batch`.
use super::BatchArgs;
use crate::gateway::{DeviceResult, presentation::ViewGeometry};
use serde_json::{Value, json};
use std::future::Future;

pub(super) struct Baseline {
    pub(super) pid: u64,
    pub(super) window: String,
    pub(super) geometry: ViewGeometry,
}

pub(super) async fn resolve_post_mutation<F, Fut>(
    args: &BatchArgs,
    anchor_view: [f64; 2],
    geometry: Option<&ViewGeometry>,
    baseline: &mut Option<Baseline>,
    call: &mut F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let Some(geom) = baseline.as_ref().map(|b| &b.geometry).or(geometry).cloned() else {
        return DeviceResult::error(
            "batch_view_mapping_unavailable",
            "Missing cached view geometry for post-mutation coordinate step; take a fresh computer.snapshot first.",
        );
    };
    let observed = call(
        "computer.observe",
        json!({"target":args.target,"inline_image":false}),
        false,
    )
    .await;
    if observed.is_error {
        return observed;
    }
    let scene = &observed.data["scene"];
    if !geom.matches_scene(scene) {
        return DeviceResult::error(
            "batch_window_geometry_changed",
            "Window identity, size, or position changed mid-batch; aborted before dispatching further input.",
        );
    }
    let scope_pid = scene["binding"]["scope"]["pid"].as_u64();
    let scope_window = scene["binding"]["scope"]["window"].as_str();
    match baseline.as_ref() {
        Some(base) => {
            if scope_pid != Some(base.pid) || scope_window != Some(base.window.as_str()) {
                return DeviceResult::error(
                    "batch_window_geometry_changed",
                    "Window identity, size, or position changed mid-batch; aborted before dispatching further input.",
                );
            }
        }
        None => {
            let (Some(pid), Some(window)) = (scope_pid, scope_window) else {
                return DeviceResult::error(
                    "batch_view_mapping_unavailable",
                    "Fresh observation returned no window identity scope for post-mutation coordinate step.",
                );
            };
            *baseline = Some(Baseline {
                pid,
                window: window.to_owned(),
                geometry: geom.clone(),
            });
        }
    }
    if scene["blocked"] != false {
        return DeviceResult::error(
            "target_blocked",
            "Target became blocked or modal mid-batch; aborted before dispatching further input.",
        );
    }
    if scene["mutation_ready"] != true {
        return DeviceResult::error(
            "capability_unavailable",
            "Target is no longer mutation_ready mid-batch; aborted.",
        );
    }
    match geom.original_point(anchor_view) {
        Ok([ox, oy]) => {
            let frame = observed.data["frame"].as_str().unwrap_or("");
            call(
                "computer.resolve",
                json!({"target":args.target,"frame":frame,"locator":{"kind":"pixel","x":ox,"y":oy}}),
                false,
            )
            .await
        }
        Err(error) => error,
    }
}
