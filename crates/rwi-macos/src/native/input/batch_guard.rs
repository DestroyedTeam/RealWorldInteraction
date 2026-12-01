use super::*;

pub(super) fn require_surface_action(
    semantic_only: bool,
    intent: &Intent,
    native_action: Option<&str>,
) -> Result<()> {
    if semantic_only && (!matches!(intent, Intent::Click) || native_action.is_none()) {
        return Err(fault(
            "semantic_action_required",
            "A logical AX dialog accepts only an explicit advertised native action; no pixel, keyboard or synthetic-window substitution.",
        ));
    }
    Ok(())
}

// The capture fingerprint excludes the compositor's bottom one-point fringe.
// Keep synthetic clicks/scrolls and the entire drag path out of that region;
// exact advertised AX actions retain their separate native-element grounding.
pub(super) fn validate_capture_fringe(frame: Rect, point: [f64; 2], intent: &Intent) -> Result<()> {
    let allowed = |p: [f64; 2]| frame.contains(p) && p[1] < frame.y + frame.h - 1.0;
    let valid = allowed(point)
        && match intent {
            Intent::Drag(path) => path
                .waypoints
                .iter()
                .all(|w| allowed([point[0] + w.offset[0], point[1] + w.offset[1]])),
            _ => true,
        };
    if valid {
        Ok(())
    } else {
        Err(fault(
            "capture_fringe_not_grounded",
            "Synthetic pointer input must stay inside the window and above its excluded one-point compositor border; no input sent.",
        ))
    }
}

pub(super) fn validate_batch_scene(
    identity: &Identity,
    expected: &Binding,
    target: &Resolved,
    now: &Scene,
) -> Result<()> {
    // Native identity is outside Binding. Do not compare pixel anchors in a
    // replaced native session merely to build a diagnostic. Semantic grounding
    // retains its prior diagnostic value while the identity guard still rejects.
    let pixel_identity_changed = &now.identity != identity && target.scope.element.is_none();
    let (grounded, local_pixel_diagnostic, red_marker_diagnostic) = if pixel_identity_changed {
        (false, None, None)
    } else {
        rwi_core::evaluate_grounding(expected, now, target)
    };
    if &now.identity != identity || !grounded || !now.mutation_ready || now.blocked != Some(false) {
        let mut error = fault(
            "stale_reference",
            "The first requested input batch failed its final native recheck; inspect fresh state, never replay.",
        );
        let mut diagnostic = match &now.binding {
            Some(binding) => serde_json::json!({
                "scope_changed": expected.scope != binding.scope,
                "focus_changed": expected.focus_window != binding.focus_window,
                "layout_changed": expected.layout != binding.layout,
                "native_epoch_changed": expected.native_epoch != binding.native_epoch,
                "mutation_context_changed": expected.mutation_context != binding.mutation_context,
                "content_changed": expected.content != binding.content
            }),
            None => serde_json::json!({"binding_missing": true}),
        };
        diagnostic["stage"] = serde_json::json!("macos_first_input_batch");
        diagnostic["identity_changed"] = serde_json::json!(&now.identity != identity);
        diagnostic["grounding_matches"] = serde_json::json!(grounded);
        diagnostic["reference_kind"] = serde_json::json!(if target.scope.element.is_some() {
            "element"
        } else {
            "pixel"
        });
        diagnostic["local_pixel_anchor_available"] =
            serde_json::json!(target.pixel_anchor.is_some());
        diagnostic["mutation_ready"] = serde_json::json!(now.mutation_ready);
        diagnostic["blocked"] = serde_json::json!(now.blocked);
        if !grounded && target.scope.element.is_none() {
            // Reuse the comparator result for this exact fresh scene. A missing
            // comparison is unknown/skipped, never a local-pixel match or ticket.
            let anchor_comparison_skipped = local_pixel_diagnostic.is_none()
                && red_marker_diagnostic.is_none()
                && (target.pixel_anchor.is_some() || target.red_marker_anchor.is_some());
            if let Some(local) = local_pixel_diagnostic {
                diagnostic["local_pixel_anchor"] = local;
            }
            if let Some(marker) = red_marker_diagnostic {
                diagnostic["red_marker_cluster_anchor"] = marker;
            }
            if pixel_identity_changed {
                diagnostic["pixel_comparison_skipped"] = serde_json::json!("identity_changed");
            } else if anchor_comparison_skipped {
                diagnostic["pixel_comparison_skipped"] =
                    serde_json::json!("native_binding_changed");
            }
        }
        error.diagnostic = Some(Box::new(diagnostic));
        return Err(error);
    }
    Ok(())
}
