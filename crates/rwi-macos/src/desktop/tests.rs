use super::*;

fn backend() -> NativeMacDesktop {
    NativeMacDesktop::from_identity(
        Identity {
            host: "synthetic".into(),
            guest: None,
            session: "uid:501:security:100:boot:1".into(),
            seat: "console:1".into(),
            desktop: "quartz-console".into(),
        },
        501,
        false,
        None,
    )
}

#[test]
fn unselected_backend_constructs_and_rejects_observation_without_reading_native_ui() {
    let mut backend = backend();
    assert_eq!(backend.input_dispatch_count(), Some(0));
    assert_eq!(
        backend.observe().unwrap_err().code,
        "window_selection_required"
    );
    assert!(!backend.allow_input);
    assert!(backend.selected.is_none());
    assert_eq!(
        backend.live(LiveAction::Status, None).unwrap()["status"],
        "stopped"
    );
}

#[test]
fn placement_needs_two_matching_target_samples_and_resets_on_gap_or_animation() {
    let first = Rect {
        x: 1536.0,
        y: 24.0,
        w: 586.0,
        h: 488.0,
    };
    let shifted = Rect { x: 1537.0, ..first };
    let mut previous = None;
    assert!(!placement_stable(&mut previous, Some(first)));
    assert!(!placement_stable(&mut previous, Some(shifted)));
    assert!(placement_stable(&mut previous, Some(shifted)));
    assert!(!placement_stable(&mut previous, None));
    assert!(!placement_stable(&mut previous, Some(first)));
    assert!(placement_stable(&mut previous, Some(first)));
}

#[test]
fn placement_on_target_display_is_not_confirmation_if_ax_ignored_the_origin() {
    let requested = [1536.0, 24.0];
    let unchanged_sheet = Rect {
        x: 2016.0,
        y: 158.0,
        w: 260.0,
        h: 258.0,
    };
    assert!(!placement_at_requested_origin(unchanged_sheet, requested));
    assert!(placement_at_requested_origin(
        Rect {
            x: 1536.5,
            y: 24.5,
            ..unchanged_sheet
        },
        requested
    ));
}

#[test]
fn background_claim_does_not_attest_appkit_key_or_window_order_preservation() {
    let cap = native_capabilities(false, json!({}), None);
    assert_eq!(
        cap["background_input"]["target_appkit_state_unchanged_attested"],
        false
    );
    assert_eq!(
        cap["background_input"]["window_order_unchanged_attested"],
        false
    );
    assert_eq!(cap["background_input"]["foreground_transition"], "none");
    assert!(
        cap["background_input"]["foreground_transition_scope"]
            .as_str()
            .unwrap()
            .contains("system")
    );
}

#[test]
fn native_menu_actions_use_existing_exact_element_policy_not_foreground_raise() {
    let cap = native_capabilities(false, json!({}), None);
    let actions = cap["native_semantic_actions"].as_array().unwrap();
    for action in ["AXShowMenu", "AXCancel", "AXPick"] {
        assert!(actions.iter().any(|a| a == action));
    }
    assert!(!actions.iter().any(|a| a == "AXRaise"));
    assert_eq!(
        cap["native_semantic_action_policy"],
        "advertised_element_action"
    );
    assert_eq!(cap["input_opt_in"], false);
}

#[test]
fn capabilities_separate_native_implementation_permissions_and_unsupported_tools() {
    let cap = native_capabilities(
        false,
        json!({"accessibility":false,"screen_capture":false,"post_event":false,"listen_event":false}),
        None,
    );
    assert_eq!(cap["window_discovery"]["implemented"], true);
    assert!(
        cap["native_semantic_actions"]
            .as_array()
            .is_some_and(|actions| actions.iter().any(|action| action == "AXScrollToVisible"))
    );
    assert_eq!(cap["input_opt_in"], false);
    assert_eq!(cap["pointer_drag"]["implemented"], true);
    assert_eq!(cap["pointer_drag"]["button"], "left");
    assert_eq!(cap["background_input"]["foreground_transition"], "none");
    assert_eq!(cap["background_input"]["native_acknowledgement"], false);
    assert_eq!(
        cap["background_input"]["application_effect_attested"],
        false
    );
    assert_eq!(cap["background_input"]["readback_required"], true);
    assert_eq!(cap["capture_visual"]["implemented"], true);
    assert_eq!(cap["capture_visual"]["input_authority"], false);
    assert_eq!(cap["capture_visual"]["capture_scope"], "exact_window_local");
    assert_eq!(cap["capture_visual"]["containing_display_required"], false);
    assert_eq!(cap["visual_only_snapshot"]["implemented"], true);
    assert_eq!(cap["visual_only_snapshot"]["input_reference"], false);
    assert_eq!(cap["local_pixel_grounding"]["implemented"], true);
    assert_eq!(cap["local_pixel_grounding"]["visual_only_input"], false);
    assert_eq!(
        cap["local_pixel_grounding"]["window_canvas_requires_exact_pid_object_and_window_number"],
        true
    );
    assert_eq!(
        cap["pointer_drag"]["max_duration_ms"],
        rwi_core::trajectory::MAX_DURATION_MS
    );
    for key in ["native_roi", "lifecycle"] {
        assert_eq!(cap[key]["implemented"], false);
    }
    assert_eq!(cap["pointer_feedback"]["implemented"], true);
    assert_eq!(cap["semantic_dialog_discovery"]["visual_available"], false);
    assert!(
        cap["unsupported"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item != "Pointer feedback")
    );
    assert!(matches!(
        cap["lock_state"].as_str(),
        Some("locked" | "unlocked" | "unknown")
    ));
    assert!(cap["secure_event_input_enabled"].is_boolean());
    assert_eq!(cap["hardware_attestation"], false);
    assert_eq!(cap["seat_kind"], "logical_on_console_domain");
    assert_eq!(cap["native_hardware_seat_observed"], false);
    assert!(cap["native_console_set_id"].is_null());
    assert_eq!(cap["live_acceptance"], "per_session_status_required");
}

#[test]
#[ignore = "Explicit process-only native diagnostic: identity and non-prompting permission booleans; no window or UI access"]
fn process_only_native_diagnostic_without_windows_or_ui_access() {
    let uid = unsafe { libc::getuid() };
    let status = session::process_status(uid);
    let mut report = json!({"diagnostic":"process_only_no_ui","process":status});
    match NativeMacDesktop::new(uid, false, None) {
        Ok(mut backend) => {
            assert!(backend.selected.is_none());
            assert_eq!(
                backend.observe().unwrap_err().code,
                "window_selection_required"
            );
            let dir = tempfile::tempdir().unwrap();
            let mut engine = Engine::new(dir.path().into()).unwrap();
            engine
                .register("process-only-native-desktop".into(), Box::new(backend))
                .unwrap();
            report["targets"] = engine.targets();
            report["unselected_constructor"] = json!("available");
        }
        Err(error) => {
            report["unselected_constructor"] = json!("unavailable");
            report["error"] = json!(error);
        }
    }
    assert_eq!(report["process"]["screen_captured"], false);
    assert_eq!(report["process"]["window_list_read"], false);
    assert_eq!(report["process"]["input_sent"], false);
    println!("{}", serde_json::to_string(&report).unwrap());
}
