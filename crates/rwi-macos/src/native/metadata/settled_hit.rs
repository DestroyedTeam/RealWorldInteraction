//! Exact-target-only convergence for asynchronous accessibility hit providers.
//! Full snapshot walks retain single-sample visibility and their existing budget.
use super::*;
use crate::native::hit_settle::{self, Sample, Verdict};

/// Determine `same_window` for an exact-target hit sample (`AUDIT-20261214-001` P1-5):
/// when `hosted_panel_window_verified` attested host-window enclosure for an Apple-signed
/// `openAndSavePanelService` XPC hit, BOTH exact XPC controls (`exact == true`) AND their
/// passive `AXStaticText` button labels (`equivalent && !exact`) with `hit_owner == Some(expected_owner)`
/// resolve to `Some(true)` instead of falling through to host-window `CFEqual` (`ForeignWindow`).
fn resolve_settled_same_window(
    hosted_panel_window_verified: bool,
    equivalent: bool,
    hit_owner: Option<u32>,
    expected_owner: u32,
    fallback: impl FnOnce() -> Option<bool>,
) -> Option<bool> {
    if hosted_panel_window_verified && equivalent && hit_owner == Some(expected_owner) {
        Some(true)
    } else {
        fallback()
    }
}

pub(super) fn observed(
    native: &NativeMac,
    node: &Cf,
    window: &Cf,
    application: &Cf,
    bounds: Rect,
    blocked: Option<bool>,
    diagnostics: &mut Vec<serde_json::Value>,
) -> Result<AxElement> {
    let mut element = objects::describe(node, window, &native.objects)?;
    let point = element.element.point;
    // Keep ordinary bounds/modal refusal behavior, including unknown modality.
    if !bounds.contains(point) || blocked != Some(false) {
        return observed_element(
            node,
            window,
            application,
            bounds,
            blocked,
            diagnostics,
            &native.objects,
        );
    }
    let expected_owner = node.pid()?;
    let expected_owner_epoch = process_epoch(expected_owner)?;
    let started = Instant::now();
    let mut records = Vec::with_capacity(3);
    let mut outcome = hit_settle::settle(
        point,
        |same_point, budget| {
            operation::checkpoint("macos_exact_hit_sample_guard")?;
            if console_identity()? != native.identity
                || process_epoch(native.pid)? != native.process
                || process_epoch(expected_owner)? != expected_owner_epoch
            {
                return Err(fault(
                    "session_or_process_changed",
                    "Exact hit sampling lost its pinned context/process; no input.",
                ));
            }
            let current = native.window_record()?;
            if !current.rect.same(bounds) || !ax_rect(window)?.same(bounds) {
                return Err(fault(
                    "window_binding_changed",
                    "Exact hit sampling lost its original window geometry; no input.",
                ));
            }
            let remaining = hit_settle::BUDGET.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(fault(
                    "ax_hit_settle_deadline",
                    "No budget remains for a native hit read; no input.",
                ));
            }
            let budget = budget.min(remaining);
            let code =
                unsafe { ffi::AXUIElementSetMessagingTimeout(application.0, budget.as_secs_f32()) };
            if code != 0 {
                return Err(fault(
                    "ax_hit_probe_timeout_configuration",
                    "Cannot bound this exact hit read; no input.",
                ));
            }
            let _call = operation::native_call("macos_exact_hit_sample")?;
            let probe_deadline = (Instant::now() + budget).min(started + hit_settle::BUDGET);
            let (hit, hosted_panel_verified, verified_label_window) =
                match delegation::hosted_panel_hit_test(
                    application,
                    window,
                    node,
                    same_point,
                    probe_deadline,
                ) {
                    Some(result) => {
                        let hosted = result?;
                        (
                            hosted.hit,
                            hosted.hosted_panel_verified,
                            hosted.verified_label_window,
                        )
                    }
                    None => (hit_test(application, same_point)?, false, None),
                };
            let hit_owner = hit.pid().ok();
            let exact = unsafe { ffi::CFEqual(hit.0, node.0) != 0 };
            let label_window =
                delegation::label_window_for_hit(window, verified_label_window.as_ref());
            let equivalent = label_hit::equivalent(
                node,
                &hit,
                label_window,
                same_point,
                element.element.role.as_deref(),
                hit_settle::BUDGET.saturating_sub(started.elapsed()),
            )?;
            let same_window = resolve_settled_same_window(
                hosted_panel_verified,
                equivalent,
                hit_owner,
                expected_owner,
                || super::same_owning_window(&hit, window, expected_owner),
            );
            let rect = ax_rect(&hit).ok();
            let geometry = rect.is_some_and(|rect| rect.contains(same_point));
            let hit_window = super::owning_window(&hit, expected_owner)
                .ok()
                .as_ref()
                .and_then(ffi::window_number_for_ax_element);
            let record = serde_json::json!({
                "sample":records.len()+1,"elapsed_ms":started.elapsed().as_millis(),
                "point":same_point,"node_pid":expected_owner,
                "node_window":ffi::window_number_for_ax_element(window),
                "hit_pid":hit_owner,"hit_window":hit_window,
                "hit_role":hit.attr("AXRole").ok().and_then(|role|role.string().ok()).map(|role|role.chars().take(64).collect::<String>()),
                "hit_rect":rect.map(|rect|[rect.x,rect.y,rect.w,rect.h]),
                "equal":exact,"equivalent":equivalent,"label_equivalent":equivalent && !exact,
                "same_native_window":same_window,"point_inside_hit":geometry,
                "native_input_dispatched":false
            });
            records.push(record.clone());
            if hit_owner != Some(expected_owner) {
                return Err(fault(
                    "ax_hit_provider_changed",
                    "Hit provider differs from the retained native target; no input or cross-PID replacement.",
                ));
            }
            let verdict = match (equivalent, same_window, geometry) {
                (true, Some(true), true) => Verdict::Exact,
                (_, Some(false), _) => Verdict::ForeignWindow,
                (false, Some(true), true) => Verdict::SameWindowMismatch,
                _ => Verdict::Unknown,
            };
            Ok(Sample {
                verdict,
                detail: record,
            })
        },
        || started.elapsed(),
        std::thread::sleep,
        || operation::checkpoint("macos_exact_hit_settle"),
    );
    // metadata_read constructed this scope-local application with 50 ms reads.
    // Restore that caller budget before its remaining metadata work, including
    // on cancellation/refusal; no global AX object or getter is involved.
    let restore_code = unsafe { ffi::AXUIElementSetMessagingTimeout(application.0, 0.05) };
    if restore_code != 0 && outcome.is_ok() {
        outcome = Err(fault(
            "ax_hit_probe_timeout_restore",
            "Cannot restore the caller's scope-local AX read budget; no input.",
        ));
    }
    match outcome {
        Ok(outcome) if outcome.accepted => {
            debug_assert!(outcome.samples.len() <= 3);
            debug_assert!(outcome.elapsed < hit_settle::BUDGET);
            debug_assert!(
                outcome
                    .samples
                    .last()
                    .is_some_and(|sample| sample.detail["equivalent"] == true)
            );
            element.element.visible = Some(true);
            element.element.occluded = Some(false);
            Ok(element)
        }
        result => {
            diagnostics.extend(
                records
                    .iter()
                    .take(8usize.saturating_sub(diagnostics.len()))
                    .cloned(),
            );
            if let Ok(mut saved) = native.hit_diagnostics.lock() {
                *saved = diagnostics.clone();
            }
            let mut error = result.err().unwrap_or_else(|| fault("ax_hit_not_stable", "Same-point native hits did not converge twice on the original target; no input or focus fallback."));
            error.diagnostic = Some(Box::new(serde_json::json!({
                "stage":"macos_exact_target_hit_settle","budget_ms":120,"max_samples":3,
                "samples":records,"timeout_restore_code":restore_code,
                "native_input_dispatched":false,"replay_allowed":false
            })));
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosted_panel_accepts_both_exact_and_label_equivalent_xpc_hits_for_same_owner() {
        // Exact or passive-label-equivalent XPC hit on verified host window -> Some(true).
        assert_eq!(
            resolve_settled_same_window(true, true, Some(500), 500, || Some(false)),
            Some(true)
        );
        // Foreign PID hit MUST NOT be promoted to Some(true).
        assert_eq!(
            resolve_settled_same_window(true, true, Some(600), 500, || Some(false)),
            Some(false)
        );
        // Non-equivalent hit falls back to owning-window check.
        assert_eq!(
            resolve_settled_same_window(true, false, Some(500), 500, || Some(false)),
            Some(false)
        );
        // Non-hosted ordinary hit always uses owning-window check.
        assert_eq!(
            resolve_settled_same_window(false, true, Some(500), 500, || Some(false)),
            Some(false)
        );
    }

    #[test]
    fn hosted_panel_threads_verified_xpc_window_into_label_equivalence_chain() {
        // End-to-end production chain check (`AUDIT-20261214-003` P1-R3):
        // XPC AXButton (id=1, window=200) + passive AXStaticText label (id=2, window=200)
        // hosted inside host window=100.
        let host_window = 100u32;
        let xpc_window = 200u32;
        let foreign_xpc_window = 300u32;

        // 1. Without threading verified_xpc_window (comparing against host_window=100),
        //    label equivalence rejects because node/hit belong to xpc_window=200 != 100.
        let unthreaded_win = *delegation::label_window_for_hit(&host_window, None);
        let unthreaded_eq = label_hit::eval_button_label_for_window(
            &1u8,
            2u8,
            unthreaded_win,
            &[(1, xpc_window), (2, xpc_window)],
            &[(2, 1)],
        );
        assert!(!unthreaded_eq);

        // 2. Threading verified_xpc_window=200 through label_window_for_hit -> label_ancestor
        //    -> resolve_settled_same_window succeeds end-to-end for XPC button passive label.
        let threaded_win = *delegation::label_window_for_hit(&host_window, Some(&xpc_window));
        let threaded_eq = label_hit::eval_button_label_for_window(
            &1u8,
            2u8,
            threaded_win,
            &[(1, xpc_window), (2, xpc_window)],
            &[(2, 1)],
        );
        assert!(threaded_eq);
        assert_eq!(
            resolve_settled_same_window(true, threaded_eq, Some(500), 500, || Some(false)),
            Some(true)
        );

        // 3. A hit belonging to a different XPC window (300 != 200) MUST still fail closed!
        let foreign_eq = label_hit::eval_button_label_for_window(
            &1u8,
            2u8,
            threaded_win,
            &[(1, xpc_window), (2, foreign_xpc_window)],
            &[(2, 1)],
        );
        assert!(!foreign_eq);
        assert_eq!(
            resolve_settled_same_window(true, foreign_eq, Some(500), 500, || Some(false)),
            Some(false)
        );

        // 4. Verify BOTH settled_hit.rs and native.rs::observed_element_inner thread
        //    label_window_for_hit into label_hit::equivalent.
        let settled_prod = include_str!("settled_hit.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(settled_prod.contains("delegation::label_window_for_hit("));
        assert!(settled_prod.contains("label_hit::equivalent("));
        let native_obs = include_str!("../../native.rs")
            .split("fn observed_element_inner(")
            .nth(1)
            .unwrap()
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(native_obs.contains("delegation::label_window_for_hit("));
        assert!(native_obs.contains("label_hit::equivalent("));
    }
}
