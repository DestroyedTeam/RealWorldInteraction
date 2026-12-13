use super::*;

fn ax_failure(attribute: &str, code: i32) -> Fault {
    let mut error = fault("ax_attribute_unavailable", "offline AX failure");
    error.diagnostic = Some(Box::new(json!({
        "api":"AXUIElementCopyAttributeValue", "attribute":attribute,
        "ax_error":code, "operation_kind":"read", "replay_allowed":false
    })));
    error
}

#[test]
fn visual_only_fallback_requires_exact_read_failure_not_identity_or_action_loss() {
    assert!(ax_unavailable_for_visual(&ax_failure("AXWindows", -25205)));
    assert!(ax_unavailable_for_visual(&ax_failure("AXWindows", -25212)));
    assert!(ax_unavailable_for_visual(&ax_failure("AXWindows", -25204)));
    assert!(!ax_unavailable_for_visual(&ax_failure(
        "AXChildren",
        -25205
    )));
    let mut missing = fault("window_missing", "no matching AX window");
    missing.diagnostic = Some(Box::new(json!({
        "expected_window":42, "ax_descendants_checked":3,
        "ax_search_truncated":false
    })));
    assert!(ax_unavailable_for_visual(&missing));
    missing.diagnostic.as_mut().unwrap()["ax_search_truncated"] = json!(true);
    assert!(!ax_unavailable_for_visual(&missing));
    assert!(!ax_unavailable_for_visual(&fault(
        "window_missing",
        "native window gone"
    )));
    for code in [
        "session_or_process_changed",
        "window_epoch_changed",
        "window_binding_ambiguous",
        "visual_window_changed",
        "screen_capture_denied",
        "accessibility_permission_missing",
    ] {
        assert!(!ax_unavailable_for_visual(&fault(
            code,
            "must remain an error"
        )));
    }
}

#[test]
fn visual_only_scene_has_no_input_binding_mapping_or_controls() {
    let identity = Identity {
        host: "offline-host".into(),
        guest: None,
        session: "offline-session".into(),
        seat: "offline-seat".into(),
        desktop: "offline-desktop".into(),
    };
    let png = vec![1, 2, 3];
    let scene = visual_only_scene(
        identity.clone(),
        crate::capture::Capture {
            png: png.clone(),
            size: [2, 2],
            native_size: [2, 2],
            content_sha: String::new(),
            timings: Default::default(),
        },
        &ax_failure("AXWindows", -25205),
    );
    assert_eq!(scene.identity, identity);
    assert_eq!(scene.png, png);
    assert_eq!(scene.image_size, [2, 2]);
    assert!(scene.binding.is_none());
    assert!(scene.pixel_to_desktop.is_none());
    assert!(!scene.mutation_ready);
    assert!(scene.blocked.is_none());
    assert!(scene.elements.is_empty());
    assert!(scene.assurance.contains("visual-only"));
}

#[test]
fn integer_desktop_rect_and_visual_size_are_exact_and_bounded() {
    let rect = integer_visual_rect(Rect {
        x: -1200.0,
        y: 24.0,
        w: 1434.0,
        h: 660.0,
    })
    .unwrap();
    assert_eq!(
        rect,
        VisualRect {
            x: -1200,
            y: 24,
            width: 1434,
            height: 660
        }
    );
    assert_eq!(
        integer_visual_rect(Rect {
            x: 0.5,
            y: 0.0,
            w: 100.0,
            h: 100.0
        })
        .unwrap_err()
        .code,
        "visual_geometry_fractional"
    );
}

#[test]
fn process_birth_rejects_wrong_pid_and_fractional_microsecond_overflow() {
    assert_eq!(
        process_birth("42:1790246422:436437", 42).unwrap(),
        1790246422436437
    );
    assert!(process_birth("43:1790246422:436437", 42).is_err());
    assert!(process_birth("42:1790246422:1000000", 42).is_err());
    assert!(process_birth("42:0:0", 42).is_err());
}

#[test]
fn visual_only_keeps_observation_available_for_exact_read_timeout_without_input_authority() {
    let timeout = ax_failure("AXWindows", -25204);
    assert!(ax_unavailable_for_visual(&timeout));
    let scene = visual_only_scene(
        NativeMac::fixture_for_live().identity,
        crate::capture::Capture {
            png: vec![1, 2, 3],
            size: [2, 2],
            native_size: [2, 2],
            content_sha: String::new(),
            timings: Default::default(),
        },
        &timeout,
    );
    assert!(scene.binding.is_none());
    assert!(scene.pixel_to_desktop.is_none());
    assert!(!scene.mutation_ready);
    assert!(scene.elements.is_empty());
    let consistency = visual_only_consistency(&timeout, 3, 42);
    assert_eq!(consistency["ax_error"], json!(timeout));
    assert_eq!(consistency["ax_error"]["diagnostic"]["ax_error"], -25204);
    assert_eq!(consistency["ax_coverage_after"]["complete"], false);
    assert_eq!(consistency["input_reference_available"], false);
    assert_eq!(consistency["attempts"], 3);
}

#[test]
fn read_timeout_visual_policy_rejects_unknown_attribute_action_and_replay() {
    assert!(!ax_unavailable_for_visual(&ax_failure(
        "AXChildren",
        -25204
    )));
    assert!(!ax_unavailable_for_visual(&ax_failure("AXWindows", -25211)));
    for (key, value) in [
        ("api", json!("AXUIElementPerformAction")),
        ("attribute", json!("AXFocusedWindow")),
        ("operation_kind", json!("action")),
        ("replay_allowed", json!(true)),
    ] {
        let mut timeout = ax_failure("AXWindows", -25204);
        timeout.diagnostic.as_mut().unwrap()[key] = value;
        assert!(!ax_unavailable_for_visual(&timeout), "{key}");
    }
    assert!(!ax_unavailable_for_visual(&fault(
        "ax_attribute_unavailable",
        "no diagnostic"
    )));
}

mod window_local_visual_contract {
    use super::*;
    fn identity() -> Identity {
        Identity {
            host: "offline".into(),
            guest: None,
            session: "own".into(),
            seat: "seat".into(),
            desktop: "desktop".into(),
        }
    }
    fn display() -> Display {
        Display {
            id: 4,
            uuid: Some("own-virtual".into()),
            built_in: false,
            rect: Rect {
                x: 1800.,
                y: 0.,
                w: 1920.,
                h: 1080.,
            },
            pixels: [1920, 1080],
            rotation: 0.,
        }
    }
    fn window(x: f64) -> Window {
        Window {
            id: 128,
            pid: 42,
            layer: 0,
            rect: Rect {
                x,
                y: 24.,
                w: 660.,
                h: 552.,
            },
            alpha: 1.,
            title: Some("own".into()),
            owner_name: None,
        }
    }
    #[test]
    fn window_local_visual_record_does_not_require_single_display_input_mapping() {
        let screens = [display()];
        let own = window(3600.);
        assert!(containing_display(&screens, own.rect).is_none());
        let record = record_for_visual(&identity(), &own, "42:100:1".into(), &screens)
            .expect("exact-window visual metadata must not require full-screen containment");
        assert!(record.display.is_none());
        assert_eq!(record.window, "cgwindow:128");
        assert_eq!(record.pid, 42);
    }
    #[test]
    fn window_local_visual_record_retains_single_display_and_invalid_geometry_checks() {
        let screens = [display()];
        let own = window(1824.);
        let record = record_for_visual(&identity(), &own, "42:100:1".into(), &screens).unwrap();
        assert_eq!(record.display.unwrap().id, 4);
        let bad = Window {
            rect: Rect {
                w: f64::NAN,
                ..own.rect
            },
            ..own
        };
        assert!(record_for_visual(&identity(), &bad, "42:100:1".into(), &screens).is_err());
    }
}
