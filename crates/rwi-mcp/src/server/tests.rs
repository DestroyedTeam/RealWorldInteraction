use super::*;
mod operations;
use operations::query_response_operation;
#[test]
fn mcp_compat_resolve_view_defaults_to_strict_and_rejects_non_boolean_anchor() {
    let strict = json!({"target":"exact-target","view_id":"original-view","x":12.5,"y":6.0});
    let args: ResolveViewArgs = serde_json::from_value(strict.clone()).unwrap();
    assert!(!args.red_marker_cluster);
    assert_eq!([args.x, args.y], [12.5, 6.0]);
    for enabled in [false, true] {
        let mut input = strict.clone();
        input["red_marker_cluster"] = json!(enabled);
        let args: ResolveViewArgs = serde_json::from_value(input).unwrap();
        assert_eq!(args.red_marker_cluster, enabled);
    }
    for value in [Value::Null, json!("true"), json!(1)] {
        let mut input = strict.clone();
        input["red_marker_cluster"] = value;
        assert!(serde_json::from_value::<ResolveViewArgs>(input).is_err());
    }
    let mut unknown = strict;
    unknown["relax_native_checks"] = json!(true);
    assert!(serde_json::from_value::<ResolveViewArgs>(unknown).is_err());
}

#[tokio::test]
async fn mcp_compat_explicit_anchor_on_unsupported_backend_has_no_strict_fallback() {
    let state = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(state.path().into()).unwrap();
    let png = rwi_imaging::encode_rgb([200, 100], &vec![77; 200 * 100 * 3]).unwrap();
    engine
        .register("raster".into(), Box::new(RasterBackend(png)))
        .unwrap();
    let observed = engine.observe("raster").unwrap();
    let server = Server::new(engine);
    let image = server
        .image(Parameters(ImageArgs {
            target: "raster".into(),
            frame: observed.frame,
            artifact_id: observed.artifact_id.unwrap(),
            crop: None,
            max_edge: 1200,
            format: None,
            quality: None,
            operation_id: None,
        }))
        .await;
    let view_id = image.structured_content.unwrap()["view_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let strict = server
        .resolve_view(Parameters(ResolveViewArgs {
            target: "raster".into(),
            view_id: view_id.clone(),
            x: 12.5,
            y: 6.0,
            red_marker_cluster: false,
        }))
        .await;
    assert_ne!(strict.is_error, Some(true));
    assert!(strict.structured_content.unwrap()["reference"].is_string());
    let explicit = server
        .resolve_view(Parameters(ResolveViewArgs {
            target: "raster".into(),
            view_id,
            x: 12.5,
            y: 6.0,
            red_marker_cluster: true,
        }))
        .await;
    assert_eq!(explicit.is_error, Some(true));
    let data = explicit.structured_content.unwrap();
    assert_eq!(data["error"], "red_marker_anchor_unavailable");
    assert!(data.get("reference").is_none());
}

#[test]
fn legacy_api_does_not_advertise_or_accept_device_gateway_drag() {
    let args = json!({"target":"a","frame":"b","element":"c","lease":"d","request_id":"e","intent":{"drag":{"waypoints":[{"at_ms":0,"offset":[0,0]},{"at_ms":100,"offset":[1,1]}]}}});
    assert!(serde_json::from_value::<CheckedActArgs>(args).is_err());
    let schema = serde_json::to_string(&schemars::schema_for!(CheckedActArgs)).unwrap();
    assert!(!schema.contains("waypoints"));
}
struct RasterBackend(Vec<u8>);
impl rwi_core::Backend for RasterBackend {
    fn identity(&self) -> rwi_core::Identity {
        rwi_core::Identity {
            host: "offline-image-test".into(),
            guest: None,
            session: "fixture".into(),
            seat: "fixture".into(),
            desktop: "fixture".into(),
        }
    }
    fn capabilities(&self) -> Value {
        json!({"backend":"synthetic-image-fixture","input":false})
    }
    fn observe(&mut self) -> CoreResult<rwi_core::Scene> {
        Ok(rwi_core::Scene {
            identity: self.identity(),
            assurance: "synthetic-fixture".into(),
            binding: Some(rwi_core::Binding {
                scope: rwi_core::Scope {
                    window: "fixture".into(),
                    pid: 42,
                    element: None,
                },
                focus_window: "fixture".into(),
                layout: "physical-fixture".into(),
                content: rwi_core::digest(&self.0),
                native_epoch: "fixture".into(),
                mutation_context: None,
            }),
            mutation_ready: false,
            blocked: Some(false),
            image_size: [200, 100],
            pixel_to_desktop: Some([1., 0., 0., 1., -300., -100.]),
            elements: vec![],
            captured_unix_ms: 0,
            atomicity: "fixture".into(),
            image_normalization: "fixture RGB".into(),
            png: self.0.clone(),
        })
    }
    fn act(
        &mut self,
        _: &rwi_core::Binding,
        _: &rwi_core::Resolved,
        _: &Intent,
        _: Option<&str>,
    ) -> CoreResult<Option<bool>> {
        Err(fault("fixture_read_only", "No input exists."))
    }
    fn inspect(
        &mut self,
        _: &rwi_core::Scope,
        _: &Predicate,
        _: &str,
    ) -> CoreResult<rwi_core::Oracle> {
        Err(fault("fixture_read_only", "Not an oracle fixture."))
    }
}

struct VisualOnlyBackend(RasterBackend);
impl rwi_core::Backend for VisualOnlyBackend {
    fn identity(&self) -> rwi_core::Identity {
        self.0.identity()
    }
    fn capabilities(&self) -> Value {
        self.0.capabilities()
    }
    fn observe(&mut self) -> CoreResult<rwi_core::Scene> {
        let mut scene = self.0.observe()?;
        scene.assurance = "synthetic visual-only; no input authority".into();
        scene.binding = None;
        scene.pixel_to_desktop = None;
        scene.mutation_ready = false;
        scene.elements.clear();
        Ok(scene)
    }
    fn act(
        &mut self,
        _: &rwi_core::Binding,
        _: &rwi_core::Resolved,
        _: &Intent,
        _: Option<&str>,
    ) -> CoreResult<Option<bool>> {
        Err(fault("fixture_read_only", "No input exists."))
    }
    fn inspect(
        &mut self,
        _: &rwi_core::Scope,
        _: &Predicate,
        _: &str,
    ) -> CoreResult<rwi_core::Oracle> {
        Err(fault("fixture_read_only", "Not an oracle fixture."))
    }
}

#[tokio::test]
async fn visual_only_image_tiles_remain_readable_without_resolvable_view_or_input_frame() {
    let state = tempfile::tempdir().unwrap();
    let mut e = Engine::new(state.path().into()).unwrap();
    let original = rwi_imaging::encode_rgb([200, 100], &vec![77; 200 * 100 * 3]).unwrap();
    e.register(
        "visual-only".into(),
        Box::new(VisualOnlyBackend(RasterBackend(original))),
    )
    .unwrap();
    let observation = e.observe("visual-only").unwrap();
    assert!(observation.scene.binding.is_none());
    assert_eq!(
        e.resolve(
            "visual-only",
            &observation.frame,
            Locator::Pixel { x: 1., y: 1. }
        )
        .unwrap_err()
        .code,
        "target_binding_unknown"
    );
    let lease = e.claim("visual-only", 5000).unwrap();
    assert_eq!(
        e.act_checked(rwi_core::CheckedAction {
            target: "visual-only",
            frame: &observation.frame,
            element: "invented-element",
            lease: &lease,
            request: "visual-only-must-not-dispatch",
            intent: Intent::Click,
            value: None,
        })
        .unwrap_err()
        .code,
        "target_binding_unknown"
    );
    e.release(&lease).unwrap();
    let aid = observation.artifact_id.unwrap();
    let server = Server::new(e);
    let response = server
        .image(Parameters(ImageArgs {
            target: "visual-only".into(),
            frame: observation.frame,
            artifact_id: aid,
            crop: Some([20, 10, 100, 80]),
            max_edge: 1200,
            format: None,
            quality: None,
            operation_id: None,
        }))
        .await;
    let wire = serde_json::to_value(&response).unwrap();
    let content = wire["content"].as_array().unwrap();
    let png = content.iter().find(|c| c["type"] == "image").unwrap();
    let bytes = STANDARD.decode(png["data"].as_str().unwrap()).unwrap();
    assert_eq!(
        rwi_imaging::decode_original(&bytes).unwrap().size,
        [100, 80]
    );
    assert!(wire["structuredContent"]["view_id"].is_null());
    assert!(wire["structuredContent"]["resolve_tool"].is_null());
    assert_eq!(
        wire["structuredContent"]["input_reference_available"],
        false
    );
    assert!(server.views.lock().unwrap().is_empty());
    let rejected = server
        .resolve_view(Parameters(ResolveViewArgs {
            target: "visual-only".into(),
            view_id: "invented-view".into(),
            x: 1.,
            y: 1.,
            red_marker_cluster: false,
        }))
        .await;
    assert_eq!(
        rejected.structured_content.unwrap()["error"],
        "unknown_view"
    );
}
#[tokio::test]
async fn image_tool_emits_viewable_png_and_pixel_mapping_is_exact_frame_scoped() {
    let state = tempfile::tempdir().unwrap();
    let mut e = Engine::new(state.path().into()).unwrap();
    let original = rwi_imaging::encode_rgb([200, 100], &vec![77; 200 * 100 * 3]).unwrap();
    e.register("raster".into(), Box::new(RasterBackend(original.clone())))
        .unwrap();
    let one = e.observe("raster").unwrap();
    let two = e.observe("raster").unwrap();
    let aid = one.artifact_id.unwrap();
    assert!(e.original("raster", &two.frame, &aid).is_err());
    let server = Server::new(e);
    let image = server
        .image(Parameters(ImageArgs {
            target: "raster".into(),
            frame: one.frame.clone(),
            artifact_id: aid.clone(),
            crop: Some([20, 10, 100, 80]),
            max_edge: 1200,
            format: None,
            quality: None,
            operation_id: None,
        }))
        .await;
    let wire = serde_json::to_value(&image).unwrap();
    let content = wire["content"].as_array().unwrap();
    let png = content.iter().find(|c| c["type"] == "image").unwrap();
    assert_eq!(png["mimeType"], "image/png");
    let bytes = STANDARD.decode(png["data"].as_str().unwrap()).unwrap();
    assert_eq!(
        rwi_imaging::decode_original(&bytes).unwrap().size,
        [100, 80]
    );
    let view_id = wire["structuredContent"]["view_id"]
        .as_str()
        .unwrap()
        .to_string();
    let resolved = server
        .resolve_view(Parameters(ResolveViewArgs {
            target: "raster".into(),
            view_id: view_id.clone(),
            x: 4.,
            y: 5.,
            red_marker_cluster: false,
        }))
        .await;
    assert_eq!(
        resolved.structured_content.unwrap()["point"],
        json!([-276., -85.])
    );
    let wrong = server
        .resolve_view(Parameters(ResolveViewArgs {
            target: "other".into(),
            view_id,
            x: 4.,
            y: 5.,
            red_marker_cluster: false,
        }))
        .await;
    assert_eq!(wrong.structured_content.unwrap()["error"], "unknown_view");
    // Uncropped overview previews default to JPEG; explicit PNG stays exact.
    for (format, quality, mime) in [
        (None, None, "image/jpeg"),
        (Some(rwi_core::ImageFormat::Png), None, "image/png"),
        (Some(rwi_core::ImageFormat::Jpeg), Some(90), "image/jpeg"),
    ] {
        let preview = server
            .image(Parameters(ImageArgs {
                target: "raster".into(),
                frame: one.frame.clone(),
                artifact_id: aid.clone(),
                crop: None,
                max_edge: 64,
                format,
                quality,
                operation_id: None,
            }))
            .await;
        let wire = serde_json::to_value(&preview).unwrap();
        let image = wire["content"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["type"] == "image")
            .unwrap();
        assert_eq!(image["mimeType"], mime);
        assert_eq!(wire["structuredContent"]["view_mime"], mime);
        assert_eq!(
            wire["structuredContent"]["view_quality"],
            json!(quality.or((format.is_none()).then_some(70)))
        );
        let bytes = STANDARD.decode(image["data"].as_str().unwrap()).unwrap();
        let declared = rwi_core::ImageFormat::Jpeg;
        let size = [64, 32];
        if mime == "image/png" {
            assert_eq!(rwi_imaging::decode_original(&bytes).unwrap().size, size);
        } else {
            assert!(rwi_core::encoded_image_matches(&bytes, declared, size));
        }
        assert_eq!(
            wire["structuredContent"]["mapping"]["view_size"],
            json!(size)
        );
    }
    let rejected = server
        .image(Parameters(ImageArgs {
            target: "raster".into(),
            frame: one.frame.clone(),
            artifact_id: aid.clone(),
            crop: None,
            max_edge: 64,
            format: Some(rwi_core::ImageFormat::Jpeg),
            quality: Some(20),
            operation_id: None,
        }))
        .await;
    assert_eq!(
        rejected.structured_content.unwrap()["error"],
        "invalid_image_quality"
    );
    let engine = server.engine.lock().unwrap();
    assert_eq!(
        engine.original("raster", &one.frame, &aid).unwrap().0,
        original
    );
}
#[test]
fn instructions_fit_first_512_characters() {
    assert!(INSTRUCTIONS.len() <= 512);
}
#[test]
fn schema_rejects_unknown_action_arguments() {
    assert!(serde_json::from_value::<ActArgs>(json!({"target":"a","reference":"b","lease":"c","request_id":"d","intent":"click","args":[]})).is_err());
}
#[test]
fn checked_schema_accepts_only_exact_element_and_no_locator_overrides() {
    let valid = json!({"target":"a","frame":"b","element":"exact-id","lease":"c","request_id":"d","intent":"click"});
    assert!(serde_json::from_value::<CheckedActArgs>(valid.clone()).is_ok());
    for field in ["locator", "reference", "name", "x", "y", "args"] {
        let mut args = valid.clone();
        args[field] = json!({"kind":"pixel","x":1,"y":2});
        assert!(serde_json::from_value::<CheckedActArgs>(args).is_err());
    }
    for element in [
        json!({"kind":"semantic","name":"Input"}),
        json!([1, 2]),
        json!(true),
        Value::Null,
    ] {
        let mut args = valid.clone();
        args["element"] = element;
        assert!(serde_json::from_value::<CheckedActArgs>(args).is_err());
    }
}
#[tokio::test]
async fn checked_endpoint_dispatches_fixture_once_and_preserves_operation_receipt() {
    let state = tempfile::tempdir().unwrap();
    let fixture = rwi_core::fixture::Fixture::default();
    let mut engine = Engine::new(state.path().into()).unwrap();
    engine
        .register("fixture".into(), Box::new(fixture.clone()))
        .unwrap();
    let frame = engine.observe("fixture").unwrap().frame;
    let lease = engine.claim("fixture", 60_000).unwrap();
    let server = Server::new(engine);
    let args = || CheckedActArgs {
        target: "fixture".into(),
        frame: frame.clone(),
        element: "Input".into(),
        lease: lease.clone(),
        request_id: "checked-once".into(),
        intent: Intent::Text,
        value: Some("checked fixture value".into()),
        operation_id: None,
    };
    let result = server.act_checked(Parameters(args())).await;
    assert_ne!(result.is_error, Some(true), "{result:?}");
    let receipt = result.structured_content.as_ref().unwrap();
    assert_eq!(receipt["request_id"], "checked-once");
    assert_eq!(receipt["scope"]["element"], "Input");
    assert_eq!(receipt["dispatch"], "returned");
    assert_eq!(receipt["goal_verified"], false);
    assert_eq!(receipt["replay"], "forbidden");
    query_response_operation(&server, &result).await;
    let replay = server.act_checked(Parameters(args())).await;
    assert_ne!(replay.is_error, Some(true), "{replay:?}");
    assert_eq!(
        replay.structured_content.as_ref().unwrap()["deduplicated"],
        true
    );
    query_response_operation(&server, &replay).await;
    let app = fixture.0.lock().unwrap();
    assert_eq!(app.calls, 1);
    assert_eq!(app.value, "checked fixture value");
}
#[tokio::test]
async fn checked_endpoint_rejects_changed_document_without_dispatch() {
    let state = tempfile::tempdir().unwrap();
    let fixture = rwi_core::fixture::Fixture::default();
    let mut engine = Engine::new(state.path().into()).unwrap();
    engine
        .register("fixture".into(), Box::new(fixture.clone()))
        .unwrap();
    let frame = engine.observe("fixture").unwrap().frame;
    let lease = engine.claim("fixture", 60_000).unwrap();
    fixture.0.lock().unwrap().value = "document changed after observation".into();
    let server = Server::new(engine);
    let response = server
        .act_checked(Parameters(CheckedActArgs {
            target: "fixture".into(),
            frame,
            element: "Toggle test option".into(),
            lease,
            request_id: "changed-document".into(),
            intent: Intent::Click,
            value: None,
            operation_id: Some("checked-context-error".into()),
        }))
        .await;
    assert_eq!(response.is_error, Some(true));
    assert_eq!(
        response.structured_content.as_ref().unwrap()["error"],
        "checked_precondition_changed"
    );
    let op = query_response_operation(&server, &response).await;
    assert_eq!(op["operation_id"], "checked-context-error");
    assert_eq!(op["terminal"], true);
    assert_eq!(op["resources_released"], true);
    assert_eq!(fixture.0.lock().unwrap().calls, 0);
    assert!(
        state
            .path()
            .join("receipts")
            .read_dir()
            .unwrap()
            .next()
            .is_none()
    );
}
#[test]
fn boolean_is_not_a_coordinate() {
    assert!(
        serde_json::from_value::<ResolveArgs>(
            json!({"target":"a","frame":"b","locator":{"kind":"pixel","x":true,"y":0}})
        )
        .is_err()
    );
}
