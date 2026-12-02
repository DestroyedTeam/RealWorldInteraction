use super::*;
use rwi_core::{Backend, Binding, Identity, Intent, Oracle, Predicate, Resolved, Scene, Scope};

struct Raster {
    png: Vec<u8>,
    grounded: bool,
}
impl Backend for Raster {
    fn identity(&self) -> Identity {
        Identity {
            host: "offline".into(),
            guest: None,
            session: "fixture".into(),
            seat: "fixture".into(),
            desktop: "fixture".into(),
        }
    }
    fn capabilities(&self) -> Value {
        json!({"input":false})
    }
    fn observe(&mut self) -> Result<Scene> {
        Ok(Scene {
            identity: self.identity(),
            assurance: if self.grounded {
                "grounded"
            } else {
                "visual-only"
            }
            .into(),
            binding: self.grounded.then(|| Binding {
                scope: Scope {
                    window: "fixture-window".into(),
                    pid: 42,
                    element: None,
                },
                focus_window: "fixture-window".into(),
                layout: "fixture".into(),
                content: rwi_core::digest(&self.png),
                native_epoch: "fixture-epoch".into(),
                mutation_context: None,
            }),
            mutation_ready: false,
            blocked: Some(false),
            image_size: [16, 8],
            pixel_to_desktop: self.grounded.then_some([1., 0., 0., 1., 0., 0.]),
            elements: vec![],
            captured_unix_ms: 1,
            atomicity: "offline".into(),
            image_normalization: "offline".into(),
            png: self.png.clone(),
        })
    }
    fn act(
        &mut self,
        _: &Binding,
        _: &Resolved,
        _: &Intent,
        _: Option<&str>,
    ) -> Result<Option<bool>> {
        Err(rwi_core::fault("fixture_read_only", "No input."))
    }
    fn inspect(&mut self, _: &Scope, _: &Predicate, _: &str) -> Result<Oracle> {
        Err(rwi_core::fault("fixture_read_only", "No oracle."))
    }
}

// Uses the actual production Executor and preserved synthetic PNG/view
// mapping. No native backend, screen capture, input lease or GUI is involved.
fn marker_compat_fixture() -> (tempfile::TempDir, Executor, Value) {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::new(dir.path().into()).unwrap();
    engine
        .register(
            "fixture".into(),
            Box::new(Raster {
                png: rwi_imaging::encode_rgb([16, 8], &vec![77; 16 * 8 * 3]).unwrap(),
                grounded: true,
            }),
        )
        .unwrap();
    let mut executor = Executor::new(engine);
    let observed = executor
        .invoke(
            "computer.observe",
            json!({"target":"fixture", "inline_image":false}),
        )
        .unwrap();
    let image = executor
        .invoke(
            "computer.image",
            json!({"target":"fixture", "frame":observed.data["frame"],
                "artifact_id":observed.data["artifact_id"], "crop":[2,1,8,4],
                "max_edge":64}),
        )
        .unwrap();
    assert_eq!(image.data["input_reference_available"], true);
    (dir, executor, image.data)
}

#[test]
fn marker_compat_default_and_false_keep_strict_pixel_mapping() {
    let (_dir, mut executor, image) = marker_compat_fixture();
    for explicit in [None, Some(false)] {
        let mut args = json!({"target":"fixture", "view_id":image["view_id"],
            "x":3, "y":2});
        if let Some(value) = explicit {
            args["red_marker_cluster"] = json!(value);
        }
        let resolved = executor.invoke("computer.resolve_view", args).unwrap();
        assert_eq!(resolved.data["point"], json!([5.0, 3.0]));
        assert_eq!(resolved.data["frame"], image["frame"]);
        assert_eq!(resolved.data["scope"]["window"], "fixture-window");
        assert_eq!(resolved.data["scope"]["pid"], 42);
        assert!(resolved.data["reference"].is_string());
    }
}

#[test]
fn marker_compat_opt_in_on_unsupported_backend_refuses_without_pixel_fallback() {
    let (_dir, mut executor, image) = marker_compat_fixture();
    let error = executor
        .invoke(
            "computer.resolve_view",
            json!({"target":"fixture", "view_id":image["view_id"],
                "x":3, "y":2, "red_marker_cluster":true}),
        )
        .unwrap_err();
    assert_eq!(error.code, "red_marker_anchor_unavailable");
    assert_eq!(
        error.next_step,
        "This native backend cannot revalidate a local marker cluster; no reference created."
    );
}

#[test]
fn marker_compat_unknown_view_refuses_before_either_locator_is_resolved() {
    let (_dir, mut executor, _) = marker_compat_fixture();
    for opt_in in [false, true] {
        let error = executor
            .invoke(
                "computer.resolve_view",
                json!({"target":"fixture", "view_id":"nonexistent-fixture-view",
                    "x":3, "y":2, "red_marker_cluster":opt_in}),
            )
            .unwrap_err();
        assert_eq!(error.code, "unknown_view");
        assert_eq!(error.next_step, "Request a view in this context.");
    }
}

#[test]
fn native_device_image_keeps_visual_only_tiles_but_never_registers_a_view() {
    for grounded in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut engine = Engine::new(dir.path().into()).unwrap();
        engine
            .register(
                "fixture".into(),
                Box::new(Raster {
                    png: rwi_imaging::encode_rgb([16, 8], &vec![77; 16 * 8 * 3]).unwrap(),
                    grounded,
                }),
            )
            .unwrap();
        let mut executor = Executor::new(engine);
        let observed = executor.engine.observe("fixture").unwrap();
        let image = executor
            .invoke(
                "computer.image",
                json!({"target":"fixture","frame":observed.frame,"artifact_id":observed.artifact_id,"crop":[2,1,8,4],"max_edge":64}),
            )
            .unwrap();
        assert_eq!(image.images.len(), 1);
        let bytes = STANDARD.decode(&image.images[0].base64).unwrap();
        assert_eq!(rwi_imaging::decode_original(&bytes).unwrap().size, [8, 4]);
        assert_eq!(image.data["input_reference_available"], grounded);
        if grounded {
            assert!(image.data["view_id"].is_string());
            assert_eq!(image.data["resolve_tool"], "computer.resolve_view");
            assert_eq!(executor.views.len(), 1);
        } else {
            assert!(image.data["view_id"].is_null());
            assert!(image.data["resolve_tool"].is_null());
            assert!(executor.views.is_empty());
            assert_eq!(
                executor
                    .invoke(
                        "computer.resolve_view",
                        json!({"target":"fixture","view_id":"invented","x":0,"y":0}),
                    )
                    .unwrap_err()
                    .code,
                "unknown_view"
            );
        }
    }
}
