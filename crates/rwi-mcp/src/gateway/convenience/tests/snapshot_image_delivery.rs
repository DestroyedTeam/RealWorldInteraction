use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rwi_core::device::DeviceImage;
use std::fs;

fn sample_jpeg() -> Vec<u8> {
    let encoding = rwi_core::ImageEncoding::resolve(
        Some(rwi_core::ImageFormat::Jpeg),
        Some(70),
        rwi_core::ImageFormat::Jpeg,
    )
    .unwrap();
    rwi_imaging::encode_rgb_as(
        [12, 8],
        &[96u8; 12 * 8 * 3],
        encoding,
        rwi_core::MAX_FRAME_BYTES,
    )
    .unwrap()
}

fn normal_observe(semantic_only: bool) -> DeviceResult {
    DeviceResult::value(json!({
        "frame": "frame-1",
        "artifact_id": if semantic_only { Value::Null } else { json!("art-1") },
        "input_domain_fenced": false,
        "adapter_status": {
            "observation_consistency": {"ax_coverage_after": {"count": 1}},
            "input_proposal_max_age_ms": 5000
        },
        "scene": {
            "image_size": if semantic_only { json!([0, 0]) } else { json!([1200, 800]) },
            "pixel_to_desktop": if semantic_only { Value::Null } else { json!([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]) },
            "binding": {"window": "cgwindow:42", "pid": 42, "native_epoch": "e1"},
            "assurance": "grounded",
            "blocked": false,
            "elements": [{
                "id": "el-1",
                "role": "AXButton",
                "name": "Save",
                "rect": [10.0, 20.0, 80.0, 30.0],
                "enabled": true,
                "actions": ["AXPress"]
            }]
        }
    }))
}

fn degraded_observe_error() -> DeviceResult {
    let mut r = DeviceResult::error("ax_attribute_unavailable", "AXWindows cannotComplete");
    r.data["diagnostic"] = json!({
        "api": "AXUIElementCopyAttributeValue",
        "attribute": "AXWindows",
        "ax_error": -25204,
        "operation_kind": "read"
    });
    r.data["native_dispatch_entered"] = json!(false);
    r.data["operation"] = json!({
        "terminal": true,
        "native_call_pending": false,
        "resources_released": true,
        "resource_release_uncertain": false
    });
    r
}

fn gateway() -> Gateway {
    Gateway::new(Err(std::io::Error::other("offline-unit-test")))
}

#[tokio::test]
async fn snapshot_include_image_false_without_save_path_skips_remote_image_rpc() {
    let gw = gateway();
    let seen = RefCell::new(Vec::<&'static str>::new());
    let res = execute_snapshot(
        &gw.presentation,
        json!({"target": "mac-host:w1", "include_image": false}),
        |tool, _, _| {
            seen.borrow_mut().push(tool);
            let reply = match tool {
                "computer.observe" => normal_observe(false),
                other => {
                    panic!("must not call {other} when include_image=false without save_path")
                }
            };
            std::future::ready(reply)
        },
    )
    .await;

    assert!(!res.is_error, "{:?}", res.data);
    assert_eq!(seen.into_inner(), vec!["computer.observe"]);
    assert!(res.images.is_empty());
    assert_eq!(res.data["image_included"], json!(false));
    assert_eq!(res.data["artifact_id"], json!("art-1"));
    assert_eq!(res.data["visual_available"], json!(true));
    assert_eq!(res.data["available_controls"], json!(1));
}

#[tokio::test]
async fn snapshot_include_image_false_with_save_path_writes_atomic_file_and_omits_inline_image() {
    let gw = gateway();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("window.jpg");
    let jpg = sample_jpeg();
    let seen = RefCell::new(Vec::<(&'static str, Value)>::new());

    let res = execute_snapshot(
        &gw.presentation,
        json!({
            "target": "mac-host:w1",
            "include_image": false,
            "save_path": out.to_str().unwrap(),
        }),
        |tool, args, _| {
            seen.borrow_mut().push((tool, args));
            let reply = match tool {
                "computer.observe" => normal_observe(false),
                "computer.image" => DeviceResult {
                    is_error: false,
                    data: json!({
                        "view_id": "view-1",
                        "mapping": {
                            "view_size": [12, 8],
                            "original_size": [1200, 800],
                            "view_to_original": [100.0, 0.0, 0.0, 0.0, 100.0, 0.0],
                            "original_to_desktop": [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
                        },
                        "input_reference_available": true
                    }),
                    images: vec![DeviceImage {
                        base64: STANDARD.encode(&jpg),
                        mime: "image/jpeg".into(),
                    }],
                },
                other => panic!("unexpected {other}"),
            };
            std::future::ready(reply)
        },
    )
    .await;

    assert!(!res.is_error, "{:?}", res.data);
    assert!(res.images.is_empty());
    assert_eq!(res.data["image_included"], json!(false));
    assert_eq!(res.data["view_id"], json!("view-1"));
    assert_eq!(res.data["saved_image"]["bytes"], json!(jpg.len()));
    assert_eq!(
        res.data["saved_image"]["sha256"],
        json!(rwi_core::digest(&jpg))
    );
    assert_eq!(res.data["saved_image"]["width"], json!(12));
    assert_eq!(res.data["saved_image"]["height"], json!(8));
    assert_eq!(fs::read(&out).unwrap(), jpg);
    assert!(
        gw.presentation
            .lock()
            .unwrap()
            .view_geometry("mac-host:w1", "view-1")
            .is_some()
    );

    // Ensure rwi-agent computer.image never saw save_path or include_image.
    let calls = seen.into_inner();
    let img_call = calls.iter().find(|(t, _)| *t == "computer.image").unwrap();
    assert!(img_call.1.get("save_path").is_none());
    assert!(img_call.1.get("include_image").is_none());
}

#[tokio::test]
async fn snapshot_save_path_failure_does_not_commit_view_cache() {
    let gw = gateway();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("bad.jpg");

    let res = execute_snapshot(
        &gw.presentation,
        json!({
            "target": "mac-host:w1",
            "save_path": out.to_str().unwrap(),
        }),
        |tool, _, _| {
            let reply = match tool {
                "computer.observe" => normal_observe(false),
                "computer.image" => DeviceResult {
                    is_error: false,
                    data: json!({
                        "view_id": "view-uncommitted",
                        "mapping": {
                            "view_size": [12, 8],
                            "original_size": [1200, 800],
                            "view_to_original": [100.0, 0.0, 0.0, 0.0, 100.0, 0.0],
                            "original_to_desktop": [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
                        },
                        "input_reference_available": true
                    }),
                    images: vec![DeviceImage {
                        base64: STANDARD.encode(b"truncated-not-jpeg"),
                        mime: "image/jpeg".into(),
                    }],
                },
                other => panic!("unexpected {other}"),
            };
            std::future::ready(reply)
        },
    )
    .await;

    assert!(res.is_error);
    assert_eq!(res.data["code"], json!("image_save_failed"));
    assert!(!out.exists());
    assert!(
        gw.presentation
            .lock()
            .unwrap()
            .view_geometry("mac-host:w1", "view-uncommitted")
            .is_none(),
        "view_id must not be committed to presentation cache when save_path fails"
    );
}

#[tokio::test]
async fn snapshot_save_path_fails_closed_pre_rpc_on_bad_path_and_on_semantic_only_window() {
    let gw = gateway();
    let seen = RefCell::new(Vec::<&'static str>::new());
    let forbidden = if cfg!(windows) {
        r"C:\Windows\rwi-forbidden.jpg"
    } else {
        "/etc/rwi-forbidden.jpg"
    };
    let bad = execute_snapshot(
        &gw.presentation,
        json!({"target": "mac-host:w1", "save_path": forbidden}),
        |tool, _, _| {
            seen.borrow_mut().push(tool);
            std::future::ready(normal_observe(false))
        },
    )
    .await;
    assert!(bad.is_error);
    assert_eq!(bad.data["code"], json!("save_path_rejected"));
    assert!(seen.into_inner().is_empty());

    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("semantic.jpg");
    let sem = execute_snapshot(
        &gw.presentation,
        json!({"target": "mac-host:w1", "save_path": out.to_str().unwrap()}),
        |tool, _, _| {
            assert_eq!(tool, "computer.observe");
            std::future::ready(normal_observe(true))
        },
    )
    .await;
    assert!(sem.is_error);
    assert_eq!(sem.data["code"], json!("no_image_available"));
    assert!(!out.exists());
}

#[tokio::test]
async fn degraded_ax_visual_snapshot_honors_save_path_and_preserves_diagnostics_on_save_failure() {
    let gw = gateway();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("degraded.jpg");
    let jpg = sample_jpeg();
    let res = execute_snapshot(
        &gw.presentation,
        json!({
            "target": "mac-host:w1",
            "include_image": false,
            "save_path": out.to_str().unwrap(),
        }),
        |tool, _, _| {
            let reply = match tool {
                "computer.observe" => degraded_observe_error(),
                "computer.capture_visual" => DeviceResult {
                    is_error: false,
                    data: json!({
                        "frame_created": false,
                        "input_authority_granted": false,
                        "native_dispatch_entered": false,
                        "operation": {
                            "terminal": true,
                            "native_call_pending": false,
                            "resources_released": true,
                            "resource_release_uncertain": false
                        },
                        "capture": {"window": {"window": "cgwindow:77", "pid": 7}}
                    }),
                    images: vec![DeviceImage {
                        base64: STANDARD.encode(&jpg),
                        mime: "image/jpeg".into(),
                    }],
                },
                other => panic!("unexpected {other}"),
            };
            std::future::ready(reply)
        },
    )
    .await;

    assert!(res.is_error);
    assert!(res.images.is_empty());
    assert_eq!(res.data["image_included"], json!(false));
    assert_eq!(res.data["saved_image"]["bytes"], json!(jpg.len()));
    assert_eq!(
        res.data["saved_image"]["sha256"],
        json!(rwi_core::digest(&jpg))
    );
    assert_eq!(fs::read(&out).unwrap(), jpg);

    // When degraded visual capture fails (no image), preserve observation_error
    // and attach save_error instead of overwriting the degraded envelope (P2-1).
    let missing_out = dir.path().join("degraded-missing.jpg");
    let res_no_img = execute_snapshot(
        &gw.presentation,
        json!({
            "target": "mac-host:w1",
            "save_path": missing_out.to_str().unwrap(),
        }),
        |tool, _, _| {
            let reply = match tool {
                "computer.observe" => degraded_observe_error(),
                "computer.capture_visual" => {
                    DeviceResult::error("capture_failed", "visual capture failed")
                }
                other => panic!("unexpected {other}"),
            };
            std::future::ready(reply)
        },
    )
    .await;

    assert!(res_no_img.is_error);
    assert!(!missing_out.exists());
    assert_eq!(
        res_no_img.data["observation_error"]["code"],
        json!("ax_attribute_unavailable")
    );
    assert_eq!(
        res_no_img.data["save_error"]["code"],
        json!("no_image_available")
    );
    assert!(res_no_img.data.get("saved_image").is_none());
}
