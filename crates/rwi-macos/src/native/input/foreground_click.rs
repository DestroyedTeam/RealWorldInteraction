//! Explicit opt-in macOS foreground HID click (`CGEventPost(HID)`) for
//! cross-platform/custom canvases (e.g. LibreOffice, Qt, Electron) that ignore
//! `CGEventPostToPid` even when focused (`RWI-TICKET-20261213-029`, `hush#376`).
//!
//! Default click delivery remains non-stealing background `CGEventPostToPid`.
//! This path never activates windows, never falls back to background, enforces
//! `foreground_move::guard` + idle HID debounce, posts paired down/up via
//! `sequence.pair` (guaranteeing `LeftMouseUp` cleanup for every `LeftMouseDown`
//! and zero spurious releases on pre-down guard failure), and keeps
//! `goal_verified: false` / `receiver_effect: "unobserved"`.
use super::*;
use core_graphics::event::CGEventTapLocation;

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
            sequence.pair(
                expected,
                target,
                counter,
                (press, release),
                |first| {
                    if first {
                        crate::activity::require_settled(
                            crate::activity::ActivitySource::Hid,
                            "macos_foreground_click_user_active_debounce",
                            "Foreground HID click yields to sustained or unknown HID activity.",
                        )?;
                    }
                    foreground_move::guard(self, expected_foreground, target.point)?;
                    self.read_input_batch_for_kind(first, expected, target, intent, input_kind)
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
    fn foreground_click_wiring_reuses_guard_hid_scope_and_honest_pointer_dispatch() {
        let input_src = include_str!("../input.rs");
        assert!(input_src.contains("ClickDeliveryOptions::requires_foreground"));
        assert!(input_src.contains("dispatch_foreground_click"));
        assert!(input_src.contains("pointer && !foreground_pointer"));

        let click_src = include_str!("foreground_click.rs");
        let prod_src = click_src.split("#[cfg(test)]").next().unwrap();
        assert!(
            prod_src.contains("foreground_move::guard(self, expected_foreground, target.point)")
        );
        assert!(prod_src.contains("PostScope::HidAndCombined"));
        assert!(prod_src.contains("CGEventTapLocation::HID"));
        assert!(prod_src.contains("PointerDispatch::foreground_system"));
        assert!(!prod_src.contains("activate_background_window"));
        assert!(!prod_src.contains("prepare_pointer_with_flags"));
    }
}
