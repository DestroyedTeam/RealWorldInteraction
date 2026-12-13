use super::*;

fn text_effect_desktop() -> NativeMacDesktop {
    NativeMacDesktop::from_identity(
        Identity {
            host: "fixture".into(),
            guest: None,
            session: "fixture".into(),
            seat: "fixture".into(),
            desktop: "fixture".into(),
        },
        0,
        false,
        None,
    )
}

#[test]
fn f21_text_effect_desktop_unselected_has_no_sample_and_no_input() {
    let mut desktop = text_effect_desktop();
    assert_eq!(desktop.take_text_effect(), None);
    assert_eq!(desktop.input_dispatch_count(), Some(0));
    assert!(desktop.selected.is_none());
}

#[test]
fn f21_text_effect_desktop_drains_exact_selected_native_sample_once() {
    use rwi_core::text_effect::{TextEffect, UnknownReason};
    let sample = TextEffect::unknown(UnknownReason::SelectionUnknown);
    let mut desktop = text_effect_desktop();
    desktop.selected = Some(NativeMac::fixture_with_text_effect(sample.clone()));
    assert_eq!(desktop.take_text_effect(), Some(sample));
    assert_eq!(desktop.take_text_effect(), None);
    assert_eq!(desktop.input_dispatch_count(), Some(0));
}

#[test]
fn f21_text_effect_desktop_attachments_never_borrow_another_selection_sample() {
    use rwi_core::text_effect::{TextEffect, UnknownReason};
    let first = TextEffect::unknown(UnknownReason::ReadbackBudgetExpired);
    let second = TextEffect::unknown(UnknownReason::NativeIdentityChanged);
    let mut a = text_effect_desktop();
    let mut b = text_effect_desktop();
    a.fixed_attachment = true;
    b.fixed_attachment = true;
    a.selected = Some(NativeMac::fixture_with_text_effect(first.clone()));
    b.selected = Some(NativeMac::fixture_with_text_effect(second.clone()));
    assert_eq!(a.take_text_effect(), Some(first));
    assert_eq!(a.take_text_effect(), None);
    assert_eq!(b.take_text_effect(), Some(second));
    assert_eq!(b.take_text_effect(), None);
}

#[test]
fn r92_exact_desktop_selection_advertises_the_pinned_native_click_shape() {
    for input_enabled in [false, true] {
        let mut caps = json!({"window_selected":true,"pointer_move":{"sentinel":"unchanged"}});
        apply_selected_click_capabilities(&mut caps, input_enabled, Some(false));
        assert_eq!(
            caps["pointer_click"],
            NativeMac::pointer_click_capabilities(input_enabled, false)
        );
        assert_eq!(caps["pointer_click"]["implemented"], true);
        assert_eq!(
            caps["pointer_click"]["default_delivery"],
            "background_window"
        );
        let route = &caps["pointer_click"]["background_skylight_experimental"];
        assert_eq!(
            route["available"],
            input_enabled && crate::background::skylight::available()
        );
        assert_eq!(route["fallback"], false);
        assert_eq!(route["activation_requested"], false);
        assert_eq!(route["application_effect_attested"], false);
        let fg = &caps["pointer_click"]["foreground_system"];
        assert_eq!(fg["implemented"], true);
        assert_eq!(fg["fallback"], false);
        assert_eq!(fg["activation_requested"], false);
        assert_eq!(fg["application_effect_attested"], false);
        if !input_enabled {
            assert_eq!(fg["available"], false);
        }
        assert_eq!(caps["pointer_move"]["sentinel"], "unchanged");
    }
}

#[test]
fn r92_semantic_only_desktop_selection_never_advertises_synthetic_click_availability() {
    for input_enabled in [false, true] {
        let mut caps = json!({"window_selected":true,"semantic_only":true});
        apply_selected_click_capabilities(&mut caps, input_enabled, Some(true));
        assert_eq!(
            caps["pointer_click"],
            NativeMac::pointer_click_capabilities(input_enabled, true)
        );
        let route = &caps["pointer_click"]["background_skylight_experimental"];
        assert_eq!(route["implemented"], true);
        assert_eq!(route["available"], false);
        assert_eq!(route["fallback"], false);
        let fg = &caps["pointer_click"]["foreground_system"];
        assert_eq!(fg["implemented"], true);
        assert_eq!(fg["available"], false);
        assert_eq!(fg["fallback"], false);
    }
}

#[test]
fn r92_unselected_desktop_cannot_borrow_click_authority_from_pointer_move() {
    let mut caps = json!({"window_selected":false,"pointer_move":{"background_skylight_experimental":{"available":true}}});
    apply_selected_click_capabilities(&mut caps, true, None);
    assert!(caps.get("pointer_click").is_none());
    assert_eq!(caps["window_selected"], false);
    assert_eq!(
        caps["pointer_move"]["background_skylight_experimental"]["available"],
        true
    );
}

#[test]
fn f402_capability_matches_exact_context_and_system_window_hit_without_input_authority() {
    let cap = crate::desktop::native_capabilities(false, json!({}), None);
    let local = &cap["local_pixel_grounding"];
    assert_eq!(
        local["blank_patch"],
        "exact_textured_context_or_full_frame_match_required"
    );
    assert_eq!(local["exact_context_extents_px"], json!([192, 384]));
    assert_eq!(local["context_translation_search"], false);
    assert_eq!(
        local["window_canvas_requires_exact_pid_object_and_window_number"],
        true
    );
    assert_eq!(local["visual_only_input"], false);
    assert!(
        local["native_surfaces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "exact SystemWide-hit AXWindow")
    );
    assert_eq!(cap["input_opt_in"], false);
}
