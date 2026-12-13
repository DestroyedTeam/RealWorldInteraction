use super::image_delivery::ImageDeliveryRequest;
use super::tools;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rwi_core::device::{DeviceImage, DeviceResult};
use rwi_native_link::device::ToolSurfaceMode;
use serde_json::{Map, Value, json};
use std::fs;

/// Minimal valid 1x1 PNG bytes (header + IHDR + IDAT + IEND).
fn sample_png_bytes() -> Vec<u8> {
    let mut raw = Vec::new();
    raw.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    raw.extend_from_slice(&13u32.to_be_bytes());
    raw.extend_from_slice(b"IHDR");
    raw.extend_from_slice(&4u32.to_be_bytes()); // width = 4
    raw.extend_from_slice(&3u32.to_be_bytes()); // height = 3
    raw.extend_from_slice(&[8, 2, 0, 0, 0]);
    raw.extend_from_slice(&0u32.to_be_bytes());
    raw
}

/// Minimal valid JPEG header containing SOI + SOF0 with dimensions 16x9.
fn sample_jpeg_bytes() -> Vec<u8> {
    vec![
        0xFF, 0xD8, // SOI
        0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, // APP0 len=4
        0xFF, 0xC0, 0x00, 0x0B, 0x08, // SOF0 len=11, precision=8
        0x00, 0x09, // height = 9
        0x00, 0x10, // width = 16
        0x03, 0x01, 0x11, 0x00, // component stub
        0xFF, 0xD9, // EOI
    ]
}

fn image_result(bytes: &[u8], mime: &str) -> DeviceResult {
    DeviceResult {
        is_error: false,
        data: json!({"target": "mac-host:w1", "frame": "f1", "view_id": "v1"}),
        images: vec![DeviceImage {
            base64: STANDARD.encode(bytes),
            mime: mime.into(),
        }],
    }
}

#[test]
fn include_image_false_strips_inline_images_and_marks_image_included_false() {
    let req = ImageDeliveryRequest::from_fields(Some(false), None).unwrap();
    assert!(req.skip_preview_image());
    assert!(!req.has_save_path());
    let mut result = image_result(&sample_jpeg_bytes(), "image/jpeg");
    req.apply(&mut result);
    assert!(!result.is_error);
    assert!(result.images.is_empty());
    assert_eq!(result.data["image_included"], json!(false));
    assert!(result.data.get("saved_image").is_none());
}

#[test]
fn save_path_writes_jpeg_and_png_atomically_with_sha256_and_dimensions() {
    let dir = tempfile::tempdir().unwrap();

    // JPEG with include_image=false: saved to disk, zero inline Content::image.
    let jpg_path = dir.path().join("shot.jpg");
    let jpg_bytes = sample_jpeg_bytes();
    let req = ImageDeliveryRequest::from_fields(Some(false), jpg_path.to_str()).unwrap();
    assert!(!req.skip_preview_image());
    assert!(req.has_save_path());
    let mut result = image_result(&jpg_bytes, "image/jpeg");
    req.apply(&mut result);
    assert!(!result.is_error, "{:?}", result.data);
    assert!(result.images.is_empty());
    assert_eq!(result.data["image_included"], json!(false));
    let saved = &result.data["saved_image"];
    assert_eq!(saved["bytes"], json!(jpg_bytes.len()));
    assert_eq!(saved["sha256"], json!(rwi_core::digest(&jpg_bytes)));
    assert_eq!(saved["mime"], json!("image/jpeg"));
    assert_eq!(saved["width"], json!(16));
    assert_eq!(saved["height"], json!(9));
    assert_eq!(fs::read(&jpg_path).unwrap(), jpg_bytes);

    // PNG with default include_image=true: saved to disk AND inline image kept.
    let png_path = dir.path().join("shot.png");
    let png_bytes = sample_png_bytes();
    let req = ImageDeliveryRequest::from_fields(None, png_path.to_str()).unwrap();
    let mut result = image_result(&png_bytes, "image/png");
    req.apply(&mut result);
    assert!(!result.is_error, "{:?}", result.data);
    assert_eq!(result.images.len(), 1);
    assert!(result.data.get("image_included").is_none());
    let saved = &result.data["saved_image"];
    assert_eq!(saved["bytes"], json!(png_bytes.len()));
    assert_eq!(saved["sha256"], json!(rwi_core::digest(&png_bytes)));
    assert_eq!(saved["mime"], json!("image/png"));
    assert_eq!(saved["width"], json!(4));
    assert_eq!(saved["height"], json!(3));
    assert_eq!(fs::read(&png_path).unwrap(), png_bytes);

    // Zero leftover staging .tmp files in parent directory.
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "leftover tmp files: {leftovers:?}");
}

#[test]
fn take_for_image_strips_host_only_fields_before_agent_rpc_and_rejects_bad_types() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("crop.png");
    let mut args: Option<Map<String, Value>> = Some(
        json!({
            "target": "mac-host:w1",
            "frame": "f1",
            "artifact_id": "a1",
            "include_image": false,
            "save_path": out.to_str().unwrap(),
        })
        .as_object()
        .unwrap()
        .clone(),
    );
    let req = ImageDeliveryRequest::take_for_image(&mut args).unwrap();
    assert!(!req.include_image);
    assert!(req.has_save_path());
    let remaining = args.unwrap();
    assert!(!remaining.contains_key("include_image"));
    assert!(!remaining.contains_key("save_path"));
    assert_eq!(remaining["artifact_id"], json!("a1"));

    let mut bad_bool = Some(
        json!({"include_image": "false"})
            .as_object()
            .unwrap()
            .clone(),
    );
    assert_eq!(
        ImageDeliveryRequest::take_for_image(&mut bad_bool)
            .unwrap_err()
            .data["code"],
        json!("invalid_arguments")
    );
    let mut bad_path = Some(json!({"save_path": 123}).as_object().unwrap().clone());
    assert_eq!(
        ImageDeliveryRequest::take_for_image(&mut bad_path)
            .unwrap_err()
            .data["code"],
        json!("invalid_arguments")
    );
}

#[test]
fn save_path_fails_closed_on_relative_traversal_control_missing_parent_and_sensitive_dirs() {
    for bad in [
        "",
        "   ",
        "relative/shot.jpg",
        "/tmp/../etc/shot.jpg",
        "/tmp/bad\0name.jpg",
        "/tmp/bad\nname.jpg",
        "/nonexistent-rwi-parent-dir-999999/shot.jpg",
    ] {
        let err = ImageDeliveryRequest::from_fields(Some(false), Some(bad)).unwrap_err();
        assert_eq!(err.data["code"], json!("invalid_save_path"), "input={bad}");
    }

    #[cfg(unix)]
    let sensitive_cases: &[&str] = &[
        "/etc/rwi-test.png",
        "/System/rwi-test.png",
        "/dev/null",
        r"\\.\PhysicalDrive0",
    ];
    #[cfg(windows)]
    let sensitive_cases: &[&str] = &[
        r"C:\Windows\rwi-test.png",
        r"C:\ProgramData\rwi-test.png",
        r"\\.\PhysicalDrive0",
    ];
    for sensitive in sensitive_cases {
        let err = ImageDeliveryRequest::from_fields(Some(false), Some(sensitive)).unwrap_err();
        assert_eq!(
            err.data["code"],
            json!("save_path_rejected"),
            "input={sensitive}"
        );
    }

    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let ssh_target = std::path::PathBuf::from(home)
            .join(".ssh")
            .join("rwi-test.png");
        let err = ImageDeliveryRequest::from_fields(Some(false), ssh_target.to_str()).unwrap_err();
        assert_eq!(err.data["code"], json!("save_path_rejected"));
    }
}

#[test]
fn save_path_fails_closed_on_existing_directory_corrupt_image_and_missing_image() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("subdir");
    fs::create_dir(&sub).unwrap();
    let err = ImageDeliveryRequest::from_fields(Some(false), sub.to_str()).unwrap_err();
    assert_eq!(err.data["code"], json!("save_path_not_regular_file"));

    let out = dir.path().join("corrupt.png");
    let req = ImageDeliveryRequest::from_fields(Some(false), out.to_str()).unwrap();
    let mut bad_magic = image_result(b"not-a-real-png-at-all", "image/png");
    req.apply(&mut bad_magic);
    assert!(bad_magic.is_error);
    assert_eq!(bad_magic.data["code"], json!("image_save_failed"));
    assert!(!out.exists());

    let mut no_img = DeviceResult::value(json!({"visual_available": false}));
    req.apply(&mut no_img);
    assert!(no_img.is_error);
    assert_eq!(no_img.data["code"], json!("no_image_available"));
    assert!(!out.exists());
}

#[cfg(unix)]
#[test]
fn save_path_fails_closed_on_symlink_target_without_modifying_link_target() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let real_target = dir.path().join("sentinel.txt");
    fs::write(&real_target, b"keep-me").unwrap();
    let link_path = dir.path().join("link.png");
    symlink(&real_target, &link_path).unwrap();

    let err = ImageDeliveryRequest::from_fields(Some(false), link_path.to_str()).unwrap_err();
    assert_eq!(err.data["code"], json!("save_path_symlink_rejected"));
    assert_eq!(fs::read(&real_target).unwrap(), b"keep-me");
}

#[test]
fn advertised_image_and_snapshot_schemas_expose_include_image_and_save_path() {
    for mode in [ToolSurfaceMode::Full, ToolSurfaceMode::Compact] {
        let advertised = tools::advertised_tools_for_surface(false, mode);
        for name in ["computer.snapshot", "computer.image"] {
            let tool = advertised
                .iter()
                .find(|t| t.name == name)
                .unwrap_or_else(|| panic!("missing {name}"));
            let props = tool
                .input_schema
                .get("properties")
                .and_then(Value::as_object)
                .unwrap();
            assert!(
                props.contains_key("include_image"),
                "{name} missing include_image"
            );
            assert!(props.contains_key("save_path"), "{name} missing save_path");
        }
    }
}
