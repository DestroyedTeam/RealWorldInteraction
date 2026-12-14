//! Explicit opt-in macOS foreground HID click (`CGEventPost(HID)`) for
//! cross-platform/custom canvases (e.g. LibreOffice, Qt, Electron) that ignore
//! `CGEventPostToPid` even when focused (`RWI-TICKET-20261213-029`, `hush#376`).
//!
//! Default click delivery remains non-stealing background `CGEventPostToPid`.
//! This path never activates windows, never falls back to background, runs slow
//! grounding/AX reads FIRST and `foreground_move::guard` IMMEDIATELY before
//! `CGEventPost(HID)`, posts paired down/up via `sequence.pair_with_final_guard`,
//! converts post-dispatch multi-click HID yields into `click_interrupted_user_active`
//! (never claiming `native_input_dispatched: false` or retryable `user_active`),
//! and keeps `goal_verified: false` / `receiver_effect: "unobserved"`.
use super::*;
use core_graphics::event::CGEventTapLocation;

pub(super) fn resolve_click_gesture(
    intent: &Intent,
    click_options: Option<&rwi_core::ClickDeliveryOptions>,
    click_gesture: Option<&rwi_core::ClickGestureOptions>,
) -> (u8, CGEventFlags) {
    let count = if matches!(intent, Intent::DoubleClick) {
        2
    } else if let Some(options) = click_options {
        options.click_count()
    } else {
        click_gesture.map_or(1, |g| g.click_count)
    };
    let flags = if let Some(options) = click_options {
        mouse_gesture::modifier_flags(options.modifiers())
    } else {
        click_gesture.map_or(CGEventFlags::empty(), |g| {
            mouse_gesture::modifier_flags(&g.modifiers)
        })
    };
    (count, flags)
}

pub(crate) fn capabilities(input_enabled: bool, semantic_only: bool) -> serde_json::Value {
    let has_tcc =
        unsafe { ffi::CGPreflightPostEventAccess() && ffi::CGPreflightListenEventAccess() };
    let available = input_enabled && !semantic_only && has_tcc;
    let reason = if !input_enabled {
        "input_not_enabled"
    } else if semantic_only {
        "semantic_only_window_requires_native_action"
    } else if !has_tcc {
        "post_or_listen_event_permission_missing"
    } else {
        "explicit_opt_in_available"
    };
    serde_json::json!({
        "implemented": true,
        "available": available,
        "opt_in_required": true,
        "route": "explicit CGEventPost(HID)",
        "moves_system_cursor": true,
        "activation_requested": false,
        "fallback": false,
        "native_acknowledgement": false,
        "application_effect_attested": false,
        "supports_click_count": [1, 2, 3],
        "supports_modifiers": true,
        "reason": reason,
    })
}

/// Honest post-dispatch fault when a multi-click (`click_count = 2|3`) yields
/// to HID activity *after* at least one balanced LeftMouseDown/LeftMouseUp pair
/// was already posted (`AUDIT-20261213-029` P1-2, matching `drag.rs`'s
/// `mid_drag_user_active_fault`). Never uses `code: "user_active"`, never
/// injects `FaultClass::UserActive` retry guidance, and never claims
/// `native_input_dispatched: false`.
pub(super) fn map_post_dispatch_user_active(
    completed_pairs: u64,
    error: rwi_core::Fault,
) -> rwi_core::Fault {
    if completed_pairs == 0 || error.code != "user_active" {
        return error;
    }
    let hid_seconds = error
        .diagnostic
        .as_deref()
        .and_then(|d| {
            d.get("hid_seconds_since_input")
                .or_else(|| d.get("seconds_since_input"))
        })
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let mut converted = fault(
        "click_interrupted_user_active",
        "Foreground HID multi-click stopped after posting at least one balanced LeftMouseDown/LeftMouseUp pair due to recent or unknown HID activity before the next click. Partial foreground pointer input was ALREADY dispatched; inspect fresh application state via computer.snapshot before deciding any follow-up, and NEVER replay this click.",
    );
    converted.diagnostic = Some(Box::new(serde_json::json!({
        "phase": "mid_multi_click_between_pairs",
        "completed_pairs": completed_pairs,
        "hid_seconds_since_input": hid_seconds,
        "human_attested": false,
        "event_source_class": "unknown",
        "native_input_dispatched": true,
        "partial_input_dispatched": true,
        "unpaired_downs": 0,
        "replay_allowed": false
    })));
    converted
}

impl NativeMac {
    #[allow(clippy::type_complexity)]
    pub(super) fn dispatch_foreground_click(
        &mut self,
        ctx: (
            &Binding,
            &Resolved,
            &Intent,
            Kind,
            &rwi_core::ForegroundState,
        ),
        gesture_cfg: (u8, CGEventFlags, Instant),
        runtime: (
            &mut Sequence<AxObject>,
            &std::sync::Arc<std::sync::atomic::AtomicU64>,
            &mut Option<rwi_core::pointer_dispatch::PointerDispatch>,
        ),
    ) -> Result<()> {
        let (expected, target, intent, input_kind, expected_foreground) = ctx;
        let (click_count, click_flags, click_started) = gesture_cfg;
        let (sequence, counter, pointer_posts) = runtime;
        expected_foreground.validate()?;
        let mut gesture = MouseGesture::new(target.point, CGMouseButton::Left)?;
        let trace = pointer_posts
            .get_or_insert_with(rwi_core::pointer_dispatch::PointerDispatch::foreground_system);
        for n in 1..=i64::from(click_count) {
            let (press, release) = gesture.click_pair_with_flags(n, click_flags)?;
            sequence.pair_with_final_guard(
                expected,
                target,
                counter,
                (press, release),
                self,
                |native, continuing_hit| {
                    if continuing_hit.is_none() {
                        crate::activity::require_settled(
                            crate::activity::ActivitySource::Hid,
                            "macos_foreground_click_user_active_debounce",
                            "Foreground HID click yields to sustained or unknown HID activity.",
                        )?;
                    }
                    native.read_input_batch_for_kind(
                        continuing_hit,
                        expected,
                        target,
                        intent,
                        input_kind,
                        anchor_native::CanvasProofMode::ExplicitForegroundHid,
                    )
                },
                |native, completed_pairs| {
                    foreground_move::guard(native, expected_foreground, target.point)
                        .map_err(|err| map_post_dispatch_user_active(completed_pairs, err))
                },
                |e| {
                    let timing = post_evidence::timed(e, click_started, || {
                        crate::activity::record_cg_event_post(
                            crate::activity::PostScope::HidAndCombined,
                            e,
                            || e.post(CGEventTapLocation::HID),
                        )
                    });
                    trace.record_returned(pointer_dispatch::sample_with_timing(
                        e,
                        click_started,
                        Some(timing),
                    ));
                },
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_click_capability_gates_input_enabled_and_semantic_only() {
        let disabled = capabilities(false, false);
        assert_eq!(disabled["implemented"], true);
        assert_eq!(disabled["available"], false);
        assert_eq!(disabled["reason"], "input_not_enabled");
        assert_eq!(disabled["activation_requested"], false);
        assert_eq!(disabled["fallback"], false);
        assert_eq!(disabled["application_effect_attested"], false);

        let semantic = capabilities(true, true);
        assert_eq!(semantic["implemented"], true);
        assert_eq!(semantic["available"], false);
        assert_eq!(
            semantic["reason"],
            "semantic_only_window_requires_native_action"
        );
    }

    #[test]
    fn foreground_click_runs_slow_grounding_before_final_foreground_guard() {
        let input_src = include_str!("../input.rs");
        assert!(input_src.contains("ClickDeliveryOptions::requires_foreground"));
        assert!(input_src.contains("dispatch_foreground_click"));
        assert!(input_src.contains("pointer && !foreground_pointer"));
        assert!(input_src.contains("CGEventPost(HID)"));

        let click_src = include_str!("foreground_click.rs");
        let prod_src = click_src.split("#[cfg(test)]").next().unwrap();
        let read_pos = prod_src
            .find("native.read_input_batch_for_kind(")
            .expect("read_input_batch_for_kind missing");
        let guard_pos = prod_src
            .find("foreground_move::guard(native, expected_foreground, target.point)")
            .expect("foreground_move::guard missing");
        assert!(
            read_pos < guard_pos,
            "foreground_move::guard must execute AFTER slow read_input_batch_for_kind"
        );
        assert!(prod_src.contains("pair_with_final_guard"));
        assert!(prod_src.contains("PostScope::HidAndCombined"));
        assert!(prod_src.contains("CGEventTapLocation::HID"));
        assert!(prod_src.contains("PointerDispatch::foreground_system"));
        assert!(!prod_src.contains("activate_background_window"));
        assert!(!prod_src.contains("prepare_pointer_with_flags"));
    }

    #[test]
    fn post_dispatch_multi_click_user_active_never_claims_undispatched_or_retryable_or_pid_api() {
        let pre = crate::activity::user_active_fault("Recent HID activity.", None);
        // Click 1 (0 completed pairs): pre-dispatch user_active remains unchanged.
        let preserved = map_post_dispatch_user_active(0, pre.clone());
        assert_eq!(preserved.code, "user_active");

        // Click 2 / Click 3 (completed_pairs >= 1): converted to honest post-dispatch fault.
        for completed in [1u64, 2u64] {
            let converted = map_post_dispatch_user_active(completed, pre.clone());
            assert_eq!(converted.code, "click_interrupted_user_active");
            assert!(!converted.next_step.contains("without sending"));
            assert!(!converted.next_step.contains("retry"));
            let diag = converted.diagnostic.as_deref().unwrap();
            assert_eq!(diag["completed_pairs"], completed);
            assert_eq!(diag["native_input_dispatched"], true);
            assert_eq!(diag["partial_input_dispatched"], true);
            assert_eq!(diag["unpaired_downs"], 0);
            assert_eq!(diag["replay_allowed"], false);

            // Combined with route-aware balanced_sequence_stopped_failure, API stays CGEventPost(HID).
            let wrapped = dispatch::balanced_sequence_stopped_failure(
                converted,
                true,
                "CGEventPost(HID)",
                completed,
                10,
                10 + completed * 2,
            );
            assert_eq!(wrapped.code, "click_interrupted_user_active");
            let wrapped_diag = wrapped.diagnostic.unwrap();
            assert_eq!(wrapped_diag["native_input_dispatched"], true);
            assert_eq!(wrapped_diag["dispatch_evidence"]["api"], "CGEventPost(HID)");
            assert_ne!(wrapped_diag["dispatch_evidence"]["api"], "CGEventPostToPid");
        }

        // Non-user_active errors (e.g. foreground_changed) retain their exact code.
        let fg = fault("foreground_changed", "Receiver changed.");
        assert_eq!(
            map_post_dispatch_user_active(1, fg).code,
            "foreground_changed"
        );
    }
}

#[test]
fn explicit_foreground_click_uses_foreground_hid_proof_not_background_canvas_proof() {
    let click_src = include_str!("foreground_click.rs");
    let production = click_src.split("#[cfg(test)]").next().unwrap();
    assert!(production.contains("anchor_native::CanvasProofMode::ExplicitForegroundHid"));
    assert!(
        production.contains("foreground_move::guard(native, expected_foreground, target.point)")
    );

    let batch_src = include_str!("read_batch.rs");
    assert!(batch_src.contains("CanvasProofMode::Background"));
    assert!(batch_src.contains("canvas_mode"));

    let input_src = include_str!("../input.rs");
    assert!(input_src.contains("self.precheck_pixel_anchor("));
    assert!(input_src.contains("ClickDeliveryOptions::ForegroundSystem"));
}
