use super::*;
use crate::fixture::Fixture;
use std::sync::{Arc, Mutex};

struct CountingFixture {
    fixture: Fixture,
    reads: Arc<Mutex<Vec<&'static str>>>,
    capabilities: serde_json::Value,
    popup_error: bool,
}
impl Backend for CountingFixture {
    fn identity(&self) -> Identity {
        self.fixture.identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        self.reads.lock().unwrap().push("capabilities");
        self.capabilities.clone()
    }
    fn observe(&mut self) -> Result<Scene> {
        self.reads.lock().unwrap().push("scene");
        self.fixture.observe()
    }
    fn popups(&mut self, _: &Scope) -> Result<Vec<Popup>> {
        self.reads.lock().unwrap().push("popups");
        if self.popup_error {
            Err(fault("fixture_popup_error", "Read-only test error."))
        } else {
            Ok(Vec::new())
        }
    }
    fn act(
        &mut self,
        _: &Binding,
        _: &Resolved,
        _: &Intent,
        _: Option<&str>,
    ) -> Result<Option<bool>> {
        panic!("Observation diagnostics must never dispatch input")
    }
    fn inspect(&mut self, scope: &Scope, predicate: &Predicate, expected: &str) -> Result<Oracle> {
        self.fixture.inspect(scope, predicate, expected)
    }
}

#[test]
fn observation_wall_instrument_single_reads_preserve_scene_artifact_and_capabilities() {
    let directory = tempfile::tempdir().unwrap();
    let fixture = Fixture::default();
    fixture.0.lock().unwrap().png_bytes = 257;
    let expected_scene = fixture.clone().observe().unwrap();
    let original = expected_scene.png.clone();
    let mut expected_caps = fixture.capabilities();
    expected_caps["future_capability"] = serde_json::json!({"unchanged":[1,2]});
    let reads = Arc::new(Mutex::new(Vec::new()));
    let mut engine = Engine::new(directory.path().into()).unwrap();
    engine
        .register(
            "fixture".into(),
            Box::new(CountingFixture {
                fixture: fixture.clone(),
                reads: reads.clone(),
                capabilities: expected_caps.clone(),
                popup_error: true,
            }),
        )
        .unwrap();
    reads.lock().unwrap().clear();
    let observed = engine.observe("fixture").unwrap();
    assert_eq!(*reads.lock().unwrap(), ["scene", "popups", "capabilities"]);
    assert_eq!(fixture.0.lock().unwrap().calls, 0);
    assert_eq!(
        serde_json::to_value(&observed.scene).unwrap(),
        serde_json::to_value(&expected_scene).unwrap()
    );
    assert!(observed.popups.is_empty()); // Keep the original popup-error behavior.
    assert_eq!(observed.png_sha256, Some(digest(&original)));
    let (saved, _) = engine
        .original(
            "fixture",
            &observed.frame,
            observed.artifact_id.as_ref().unwrap(),
        )
        .unwrap();
    assert_eq!(saved, original);
    let mut actual_caps = observed.adapter_status;
    let timings = actual_caps
        .as_object_mut()
        .unwrap()
        .remove("observation_wall_timings")
        .unwrap();
    expected_caps["input_proposal_max_age_ms"] =
        serde_json::json!(INPUT_PROPOSAL_MAX_AGE_SECS * 1000);
    assert_eq!(actual_caps, expected_caps);
    assert_eq!(timings["units"], "ms");
    assert_eq!(timings["clock"], "monotonic_wall");
    assert_eq!(timings["source_scope"], "core_engine_observe_only");
    assert_eq!(timings["cpu_measured"], false);
    assert_eq!(timings["phase_accounting_complete"], false);
    assert_eq!(timings["input_authority_created"], false);
    let phases = [
        "scene_ms",
        "artifact_retention_ms",
        "scene_budget_serialization_ms",
        "snapshot_retention_ms",
        "popups_ms",
        "capabilities_ms",
    ];
    let sum: f64 = phases
        .into_iter()
        .map(|key| {
            let value = timings[key].as_f64().unwrap();
            assert!(value.is_finite() && value >= 0.0);
            value
        })
        .sum();
    let total = timings["total_ms"].as_f64().unwrap();
    assert!(total.is_finite() && total >= 0.0 && sum <= total + 0.001);
}

#[test]
fn observation_wall_instrument_nonobject_and_existing_field_keep_original_shapes() {
    let shapes = [
        serde_json::Value::Null,
        serde_json::json!(true),
        serde_json::json!(3),
        serde_json::json!("future"),
        serde_json::json!([1, 2]),
        serde_json::json!({"observation_wall_timings":{"future_field":"preserve"}}),
    ];
    for capabilities in shapes {
        let directory = tempfile::tempdir().unwrap();
        let fixture = Fixture::default();
        let reads = Arc::new(Mutex::new(Vec::new()));
        let mut engine = Engine::new(directory.path().into()).unwrap();
        engine
            .register(
                "fixture".into(),
                Box::new(CountingFixture {
                    fixture: fixture.clone(),
                    reads: reads.clone(),
                    capabilities: capabilities.clone(),
                    popup_error: true,
                }),
            )
            .unwrap();
        reads.lock().unwrap().clear();
        let observed = engine.observe("fixture").unwrap();
        let mut expected = capabilities;
        if let Some(object) = expected.as_object_mut() {
            object.insert(
                "input_proposal_max_age_ms".into(),
                serde_json::json!(INPUT_PROPOSAL_MAX_AGE_SECS * 1000),
            );
        }
        assert_eq!(observed.adapter_status, expected);
        assert_eq!(*reads.lock().unwrap(), ["scene", "popups", "capabilities"]);
        assert!(observed.popups.is_empty());
        assert_eq!(fixture.0.lock().unwrap().calls, 0);
    }
}

struct PasswordAndWindowFixture {
    fixture: Fixture,
    window: String,
    password: bool,
    cap_calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}
impl Backend for PasswordAndWindowFixture {
    fn identity(&self) -> Identity {
        self.fixture.identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        self.cap_calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        serde_json::json!({
            "platform": if self.window.starts_with("hwnd:") { "windows" } else { "macos" },
            "native_details": {
                "uia": {
                    "walk": {
                        "details": [
                            {"element_id": "pw-1", "password": self.password}
                        ]
                    }
                }
            }
        })
    }
    fn observe(&mut self) -> Result<Scene> {
        let mut s = self.fixture.observe()?;
        if let Some(b) = s.binding.as_mut() {
            b.scope.window = self.window.clone();
        }
        s.elements.push(Element {
            id: "pw-1".into(),
            name: String::new(),
            role: Some("UIAEdit".into()),
            actions: vec![],
            enabled: Some(true),
            selected: None,
            description: None,
            value: None,
            value_truncated: false,
            expanded: None,
            focused: None,
            children_truncated: false,
            point: [50.0, 50.0],
            visible: None,
            occluded: None,
            state_revision: None,
        });
        Ok(s)
    }
    fn act(
        &mut self,
        b: &Binding,
        r: &Resolved,
        i: &Intent,
        v: Option<&str>,
    ) -> Result<Option<bool>> {
        self.fixture.act(b, r, i, v)
    }
    fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> Result<Oracle> {
        self.fixture.inspect(s, p, e)
    }
}

#[test]
fn resolve_action_distinguishes_element_not_found_sensitive_password_and_platform_pointer() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(dir.path().into()).unwrap();
    let cap_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    engine
        .register(
            "win".into(),
            Box::new(PasswordAndWindowFixture {
                fixture: Fixture::default(),
                window: "hwnd:0x1234".into(),
                password: true,
                cap_calls: cap_calls.clone(),
            }),
        )
        .unwrap();
    let frame = engine.observe("win").unwrap().frame;
    let calls_after_observe = cap_calls.load(std::sync::atomic::Ordering::Relaxed);
    // 0 matches returns `element_not_found` (not `ambiguous_target`).
    let missing = engine
        .resolve_action(
            "win",
            &frame,
            Locator::Element {
                id: "absent-id".into(),
            },
            None,
        )
        .unwrap_err();
    assert_eq!(missing.code, "element_not_found");

    // Password element with visible=None returns `sensitive_target_refused` using frame-cached IDs
    // with ZERO extra live `backend.capabilities()` calls (`AUDIT-20261213-024` P2-2).
    let pw = engine
        .resolve_action("win", &frame, Locator::Element { id: "pw-1".into() }, None)
        .unwrap_err();
    assert_eq!(pw.code, "sensitive_target_refused");
    assert_eq!(
        cap_calls.load(std::sync::atomic::Ordering::Relaxed),
        calls_after_observe,
        "resolve_action must use frame-cached sensitive IDs without calling backend.capabilities()"
    );

    // Non-password Windows unproven visibility does NOT hardcode macOS `/adapter_status/ax_hit_diagnostics`.
    let cap_calls2 = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    engine
        .register(
            "win-plain".into(),
            Box::new(PasswordAndWindowFixture {
                fixture: Fixture::default(),
                window: "hwnd:0x5678".into(),
                password: false,
                cap_calls: cap_calls2.clone(),
            }),
        )
        .unwrap();
    let frame2 = engine.observe("win-plain").unwrap().frame;
    let calls_after_observe2 = cap_calls2.load(std::sync::atomic::Ordering::Relaxed);
    let vis = engine
        .resolve_action(
            "win-plain",
            &frame2,
            Locator::Element { id: "pw-1".into() },
            None,
        )
        .unwrap_err();
    assert_eq!(vis.code, "visibility_unknown");
    assert_eq!(
        cap_calls2.load(std::sync::atomic::Ordering::Relaxed),
        calls_after_observe2
    );
    let diag = vis.diagnostic.unwrap();
    assert_eq!(
        diag["retained_metadata_pointer"],
        "/adapter_status/native_details/uia/walk/details"
    );
}

#[test]
fn visual_only_fallback_frame_preserves_underlying_ax_error_instead_of_target_binding_unknown() {
    struct VisualFallbackFixture {
        fixture: Fixture,
        capabilities: serde_json::Value,
    }
    impl Backend for VisualFallbackFixture {
        fn identity(&self) -> Identity {
            self.fixture.identity()
        }
        fn capabilities(&self) -> serde_json::Value {
            self.capabilities.clone()
        }
        fn observe(&mut self) -> Result<Scene> {
            let mut scene = self.fixture.observe()?;
            scene.binding = None;
            scene.mutation_ready = false;
            Ok(scene)
        }
        fn act(
            &mut self,
            _: &Binding,
            _: &Resolved,
            _: &Intent,
            _: Option<&str>,
        ) -> Result<Option<bool>> {
            panic!("visual-only fallback must never dispatch input")
        }
        fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> Result<Oracle> {
            self.fixture.inspect(s, p, e)
        }
    }

    let directory = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(directory.path().into()).unwrap();
    let ax_err = serde_json::json!({
        "code": "ax_attribute_unavailable",
        "next_step": "AXWindows failed with -25204.",
        "diagnostic": {
            "api": "AXUIElementCopyAttributeValue",
            "attribute": "AXWindows",
            "ax_error": -25204,
            "operation_kind": "read",
            "replay_allowed": false
        }
    });

    // 1. macOS `observation_consistency` with `visual_only=true` & `fixed_binding=true`
    engine
        .register(
            "mac-visual".into(),
            Box::new(VisualFallbackFixture {
                fixture: Fixture::default(),
                capabilities: serde_json::json!({
                    "window_attachment": { "fixed_binding": true },
                    "window_selected": true,
                    "observation_consistency": {
                        "visual_only": true,
                        "ax_error": ax_err
                    }
                }),
            }),
        )
        .unwrap();
    let frame = engine.observe("mac-visual").unwrap().frame;
    let err = engine
        .resolve("mac-visual", &frame, Locator::Window)
        .unwrap_err();
    assert_eq!(err.code, "ax_attribute_unavailable");
    assert!(
        !err.next_step
            .contains("Native window/PID binding is required."),
        "must not mislead caller into thinking no window is bound: {}",
        err.next_step
    );
    assert!(err.next_step.contains("-25204"));
    let diag = err.diagnostic.unwrap();
    assert_eq!(diag["reason"], "visual_only_frame_missing_ax_binding");
    assert_eq!(diag["visual_only"], true);
    assert_eq!(diag["fixed_binding"], true);
    assert_eq!(diag["ax_error"]["diagnostic"]["ax_error"], -25204);
    assert_eq!(diag["input_authority"], false);
    assert_eq!(diag["replay_allowed"], false);

    // 2. Alternate `consistency` key also preserves underlying ax_error.
    engine
        .register(
            "alt-visual".into(),
            Box::new(VisualFallbackFixture {
                fixture: Fixture::default(),
                capabilities: serde_json::json!({
                    "window_selected": true,
                    "consistency": {
                        "visual_only": true,
                        "ax_error": {
                            "code": "window_missing",
                            "next_step": "Pinned CGWindowID absent from AX."
                        }
                    }
                }),
            }),
        )
        .unwrap();
    let frame2 = engine.observe("alt-visual").unwrap().frame;
    let err2 = engine
        .resolve("alt-visual", &frame2, Locator::Window)
        .unwrap_err();
    assert_eq!(err2.code, "window_missing");
    assert_eq!(err2.diagnostic.unwrap()["visual_only"], true);

    // 3. Ordinary unbound frame (no `visual_only`/`ax_error`) retains `target_binding_unknown`.
    engine
        .register(
            "unbound".into(),
            Box::new(VisualFallbackFixture {
                fixture: Fixture::default(),
                capabilities: serde_json::json!({ "window_selected": false }),
            }),
        )
        .unwrap();
    let frame3 = engine.observe("unbound").unwrap().frame;
    let err3 = engine
        .resolve("unbound", &frame3, Locator::Window)
        .unwrap_err();
    assert_eq!(err3.code, "target_binding_unknown");
    assert_eq!(err3.next_step, "Native window/PID binding is required.");

    // 4. AUDIT-20261214-011 P2-1: `fixed_binding: false` MUST NOT mask `window_selected: true`.
    engine
        .register(
            "selected-only".into(),
            Box::new(VisualFallbackFixture {
                fixture: Fixture::default(),
                capabilities: serde_json::json!({
                    "window_attachment": { "fixed_binding": false },
                    "window_selected": true,
                    "observation_consistency": {
                        "visual_only": true,
                        "ax_error": { "code": "ax_attribute_unavailable" }
                    }
                }),
            }),
        )
        .unwrap();
    let frame4 = engine.observe("selected-only").unwrap().frame;
    let err4 = engine
        .resolve("selected-only", &frame4, Locator::Window)
        .unwrap_err();
    assert_eq!(err4.code, "ax_attribute_unavailable");
    let diag4 = err4.diagnostic.unwrap();
    assert_eq!(diag4["fixed_binding"], false);
    assert_eq!(diag4["window_selected"], true);

    // 5. AUDIT-20261214-011 P2-1: When neither `fixed_binding` nor `window_selected` is true,
    // visual_only+ax_error must NOT suppress `target_binding_unknown`.
    for (name, caps) in [
        (
            "both-false",
            serde_json::json!({
                "window_attachment": { "fixed_binding": false },
                "window_selected": false,
                "observation_consistency": {
                    "visual_only": true,
                    "ax_error": { "code": "ax_attribute_unavailable" }
                }
            }),
        ),
        (
            "both-absent",
            serde_json::json!({
                "observation_consistency": {
                    "visual_only": true,
                    "ax_error": { "code": "ax_attribute_unavailable" }
                }
            }),
        ),
    ] {
        engine
            .register(
                name.into(),
                Box::new(VisualFallbackFixture {
                    fixture: Fixture::default(),
                    capabilities: caps,
                }),
            )
            .unwrap();
        let f = engine.observe(name).unwrap().frame;
        let e = engine.resolve(name, &f, Locator::Window).unwrap_err();
        assert_eq!(e.code, "target_binding_unknown", "case {name}");
    }

    // 6. AUDIT-20261214-011 P2-1: Malformed or reserved auth/lease/journal/cancellation codes
    // fall back to `ax_binding_unavailable` while preserving the raw `ax_error` in diagnostic.
    let too_long = "a".repeat(65);
    for bad_code in [
        "",
        "UPPER_CASE",
        "bad-kebab",
        "bad space",
        "_leading",
        "trailing_",
        "double__underscore",
        "中文_err",
        too_long.as_str(),
        "permission_denied",
        "principal_denied",
        "authorization_required",
        "lease_required",
        "lease_expired_during_dispatch",
        "uncertain_journal",
        "idempotency_conflict",
        "operation_cancelled",
        "operation_deadline",
        "operation_finishing",
        "cancelled",
        // AUDIT-20261214-013 P1-2: classified FaultClass and batch hard-abort codes.
        "user_active",
        "drag_interrupted_user_active",
        "native_input_resources_held",
        "physical_input_active",
        "input_domain_fenced",
        "desktop_locked",
        "screen_locked",
        "secure_event_input_active",
        "secure_event_input_enabled",
        "target_blocked",
        "window_blocked_by_modal",
        "window_disabled_or_modal_blocked",
        "blocked_by_modal_window",
        "blocked_by_owned_popup",
        "screen_capture_permission_missing",
        "target_excluded",
        "excluded_application",
        "window_epoch_changed",
        "session_mismatch",
        "session_or_process_changed",
        "batch_window_geometry_changed",
    ] {
        let mut isolated = Engine::new(directory.path().into()).unwrap();
        isolated
            .register(
                "bad-target".into(),
                Box::new(VisualFallbackFixture {
                    fixture: Fixture::default(),
                    capabilities: serde_json::json!({
                        "window_attachment": { "fixed_binding": true },
                        "observation_consistency": {
                            "visual_only": true,
                            "ax_error": { "code": bad_code, "raw_marker": true }
                        }
                    }),
                }),
            )
            .unwrap();
        let f = isolated.observe("bad-target").unwrap().frame;
        let e = isolated
            .resolve("bad-target", &f, Locator::Window)
            .unwrap_err();
        assert_eq!(
            e.code, "ax_binding_unavailable",
            "invalid/reserved code `{bad_code}` must fall back"
        );
        let d = e.diagnostic.unwrap();
        assert_eq!(d["ax_error"]["code"], bad_code);
        assert_eq!(d["ax_error"]["raw_marker"], true);
    }
}
