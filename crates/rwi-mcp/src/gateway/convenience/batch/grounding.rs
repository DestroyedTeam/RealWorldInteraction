//! Post-mutation coordinate grounding and authoritative baseline identity checks for `computer.batch`.
use super::BatchArgs;
use crate::gateway::{DeviceResult, presentation::ViewGeometry};
use serde_json::{Value, json};
use std::future::Future;

pub(super) struct Baseline {
    pub(super) pid: u64,
    pub(super) window: String,
    pub(super) geometry: ViewGeometry,
}

/// Verify `view_id` against the device agent before any text/key mutation runs so
/// subsequent coordinate steps inherit an authoritative pre-mutation `(pid, window)`
/// baseline and expired/mismatched views fail closed before any input is sent.
pub(super) async fn prevalidate_view_baseline<F, Fut>(
    args: &BatchArgs,
    view_id: &str,
    anchor_view: [f64; 2],
    geometry: &ViewGeometry,
    call: &mut F,
) -> Result<Baseline, DeviceResult>
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let r = call(
        "computer.resolve_view",
        json!({"target":args.target,"view_id":view_id,"x":anchor_view[0],"y":anchor_view[1]}),
        false,
    )
    .await;
    if r.is_error {
        return Err(r);
    }
    let (Some(pid), Some(window)) = (
        r.data["scope"]["pid"].as_u64(),
        r.data["scope"]["window"].as_str(),
    ) else {
        return Err(DeviceResult::error(
            "batch_view_mapping_unavailable",
            "Pre-batch resolve_view returned no authoritative window identity scope.",
        ));
    };
    Ok(Baseline {
        pid,
        window: window.to_owned(),
        geometry: geometry.clone(),
    })
}

pub(super) async fn resolve_post_mutation<F, Fut>(
    args: &BatchArgs,
    anchor_view: [f64; 2],
    baseline: Option<&Baseline>,
    call: &mut F,
) -> DeviceResult
where
    F: FnMut(&'static str, Value, bool) -> Fut,
    Fut: Future<Output = DeviceResult>,
{
    let Some(base) = baseline else {
        return DeviceResult::error(
            "batch_view_mapping_unavailable",
            "Missing authoritative pre-mutation view baseline for subsequent coordinate step.",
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
    let same_scope = scene["binding"]["scope"]["pid"].as_u64() == Some(base.pid)
        && scene["binding"]["scope"]["window"].as_str() == Some(base.window.as_str());
    let same_geom = base.geometry.matches_scene(scene);
    if !same_scope || !same_geom {
        return DeviceResult::error(
            "batch_window_geometry_changed",
            "Window identity, size, or position changed mid-batch; aborted before dispatching further input.",
        );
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
    match base.geometry.original_point(anchor_view) {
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
