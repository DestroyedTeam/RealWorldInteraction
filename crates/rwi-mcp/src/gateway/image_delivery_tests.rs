use super::image_delivery::{
    ImageDeliveryRequest, format_saved_path, is_canonical_unc_path, sensitive_path_reason_with_home,
};
use super::tools;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rwi_core::device::{DeviceImage, DeviceResult};
use rwi_native_link::device::ToolSurfaceMode;
use serde_json::{Map, Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Real decodable 4x3 PNG generated via `rwi_imaging` (complete IHDR + IDAT + IEND).
fn sample_png_bytes() -> Vec<u8> {
    rwi_imaging::encode_rgb([4, 3], &[128u8; 4 * 3 * 3]).unwrap()
}

/// Real decodable 16x9 JPEG generated via `rwi_imaging` (complete SOI + SOF + SOS + EOI).
fn sample_jpeg_bytes() -> Vec<u8> {
    let encoding = rwi_core::ImageEncoding::resolve(
        Some(rwi_core::ImageFormat::Jpeg),
        Some(70),
        rwi_core::ImageFormat::Jpeg,
    )
    .unwrap();
    rwi_imaging::encode_rgb_as(
        [16, 9],
        &[96u8; 16 * 9 * 3],
        encoding,
        rwi_core::MAX_FRAME_BYTES,
    )
    .unwrap()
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
fn save_path_writes_real_jpeg_and_png_atomically_with_sha256_and_dimensions() {
    let dir = tempfile::tempdir().unwrap();

    // Real JPEG with include_image=false: saved to disk, zero inline Content::image.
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
    assert!(!saved["path"].as_str().unwrap().starts_with(r"\\?\"));
    assert_eq!(fs::read(&jpg_path).unwrap(), jpg_bytes);

    // Real PNG with default include_image=true: saved to disk AND inline image kept.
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
fn save_path_rejects_trailing_separators_unc_reserved_device_names_and_sensitive_dirs() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().to_string_lossy();
    for bad in [
        "".to_owned(),
        "   ".to_owned(),
        "relative/shot.jpg".to_owned(),
        "/tmp/../etc/shot.jpg".to_owned(),
        "/tmp/bad\0name.jpg".to_owned(),
        "/tmp/bad\nname.jpg".to_owned(),
        "/nonexistent-rwi-parent-dir-999999/shot.jpg".to_owned(),
        format!("{base}/shot.png/"),
        format!("{base}/shot.png/."),
        format!("{base}/shot.png/.."),
        format!(r"{base}\shot.png\"),
        format!(r"{base}\shot.png\."),
    ] {
        let err = ImageDeliveryRequest::from_fields(Some(false), Some(&bad)).unwrap_err();
        assert_eq!(err.data["code"], json!("invalid_save_path"), "input={bad}");
    }

    // UNC network paths, Windows device namespaces, and reserved device/ADS names.
    for rejected in [
        r"\\server\share\shot.png".to_owned(),
        "//server/share/shot.png".to_owned(),
        r"\\.\PhysicalDrive0".to_owned(),
        r"\\?\C:\Windows\shot.png".to_owned(),
        dir.path().join("CON").to_string_lossy().into_owned(),
        dir.path().join("NUL.png").to_string_lossy().into_owned(),
        dir.path().join("com1.jpg").to_string_lossy().into_owned(),
        dir.path().join("LPT9.png").to_string_lossy().into_owned(),
        dir.path().join("aux.txt").to_string_lossy().into_owned(),
        dir.path()
            .join("shot.png:evil")
            .to_string_lossy()
            .into_owned(),
        dir.path().join("shot.png.").to_string_lossy().into_owned(),
    ] {
        let err = ImageDeliveryRequest::from_fields(Some(false), Some(&rejected)).unwrap_err();
        assert_eq!(
            err.data["code"],
            json!("save_path_rejected"),
            "input={rejected}"
        );
    }

    #[cfg(unix)]
    let sensitive_cases: &[&str] = &["/etc/rwi-test.png", "/System/rwi-test.png", "/dev/null"];
    #[cfg(windows)]
    let sensitive_cases: &[&str] = &[r"C:\Windows\rwi-test.png", r"C:\ProgramData\rwi-test.png"];
    for sensitive in sensitive_cases {
        let err = ImageDeliveryRequest::from_fields(Some(false), Some(sensitive)).unwrap_err();
        assert_eq!(
            err.data["code"],
            json!("save_path_rejected"),
            "input={sensitive}"
        );
    }

    // Windows sensitive user directories (AppData RWI + Startup) & verbatim prefix stripping.
    let win_home = vec![PathBuf::from("C:/Users/alice")];
    for path in [
        "C:/Users/alice/AppData/Roaming/RealWorldInteraction/profile.json",
        "C:/Users/alice/AppData/Local/RealWorldInteraction/agent.log",
        "C:/Users/alice/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup/evil.png",
        r"\\?\C:\Users\alice\AppData\Roaming\RealWorldInteraction\x.png",
    ] {
        assert!(
            sensitive_path_reason_with_home(Path::new(path), &win_home).is_some(),
            "expected sensitive rejection for {path}"
        );
    }
    assert_eq!(
        format_saved_path(Path::new(r"\\?\C:\Users\alice\shot.jpg")),
        r"C:\Users\alice\shot.jpg"
    );
    assert_eq!(
        format_saved_path(Path::new(r"\\?\UNC\server\share\shot.jpg")),
        r"\\server\share\shot.jpg"
    );
    assert_eq!(
        format_saved_path(Path::new(r"\\?\unc\server\share\shot.jpg")),
        r"\\server\share\shot.jpg"
    );
    assert_eq!(
        format_saved_path(Path::new("/private/tmp/shot.jpg")),
        "/private/tmp/shot.jpg"
    );
    for unc in [
        r"\\?\UNC\server\share\dir",
        r"\\?\unc\server\share\dir",
        "//?/UNC/server/share/dir",
        r"\\server\share\dir",
    ] {
        assert!(
            is_canonical_unc_path(Path::new(unc)),
            "expected canonical UNC rejection for {unc}"
        );
    }
    for local in [r"\\?\C:\Users\alice\tmp", "/private/tmp"] {
        assert!(
            !is_canonical_unc_path(Path::new(local)),
            "unexpected canonical UNC rejection for {local}"
        );
    }

    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let ssh_target = PathBuf::from(home).join(".ssh").join("rwi-test.png");
        let err = ImageDeliveryRequest::from_fields(Some(false), ssh_target.to_str()).unwrap_err();
        assert_eq!(err.data["code"], json!("save_path_rejected"));
    }
}

#[test]
fn save_path_fails_closed_on_existing_dir_truncated_png_jpeg_and_missing_image() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("subdir");
    fs::create_dir(&sub).unwrap();
    let err = ImageDeliveryRequest::from_fields(Some(false), sub.to_str()).unwrap_err();
    assert_eq!(err.data["code"], json!("save_path_not_regular_file"));

    let out = dir.path().join("corrupt.png");
    let req = ImageDeliveryRequest::from_fields(Some(false), out.to_str()).unwrap();

    // Truncated PNG (IHDR-only, missing IDAT & IEND).
    let mut ihdr_only = Vec::new();
    ihdr_only.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    ihdr_only.extend_from_slice(&13u32.to_be_bytes());
    ihdr_only.extend_from_slice(b"IHDR");
    ihdr_only.extend_from_slice(&4u32.to_be_bytes());
    ihdr_only.extend_from_slice(&3u32.to_be_bytes());
    ihdr_only.extend_from_slice(&[8, 2, 0, 0, 0]);
    ihdr_only.extend_from_slice(&0u32.to_be_bytes());
    let mut trunc_png = image_result(&ihdr_only, "image/png");
    req.apply(&mut trunc_png);
    assert!(trunc_png.is_error);
    assert_eq!(trunc_png.data["code"], json!("image_save_failed"));
    assert!(!out.exists());

    // Real PNG truncated before IEND.
    let full_png = sample_png_bytes();
    let mut cut_png = image_result(&full_png[..full_png.len() - 6], "image/png");
    req.apply(&mut cut_png);
    assert!(cut_png.is_error);
    assert_eq!(cut_png.data["code"], json!("image_save_failed"));
    assert!(!out.exists());

    // Truncated JPEG (SOF0 only, no SOS).
    let sof_only = vec![
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x09, 0x00, 0x10, 0x03, 0x01, 0x11, 0x00,
        0xFF, 0xD9,
    ];
    let mut no_sos = image_result(&sof_only, "image/jpeg");
    req.apply(&mut no_sos);
    assert!(no_sos.is_error);
    assert_eq!(no_sos.data["code"], json!("image_save_failed"));
    assert!(!out.exists());

    // Real JPEG truncated before EOI (`FF D9` stripped).
    let full_jpg = sample_jpeg_bytes();
    let mut no_eoi = image_result(&full_jpg[..full_jpg.len() - 2], "image/jpeg");
    req.apply(&mut no_eoi);
    assert!(no_eoi.is_error);
    assert_eq!(no_eoi.data["code"], json!("image_save_failed"));
    assert!(!out.exists());

    // JPEG with mismatched SOF0 component length (`nf=3` requires seg_len=17, not 11).
    let bad_sof_len = [
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x09, 0x00, 0x10, 0x03, 0x01, 0x11, 0x00,
        0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x42, 0xFF, 0xD9,
    ];
    let mut bad_sof = image_result(&bad_sof_len, "image/jpeg");
    req.apply(&mut bad_sof);
    assert!(bad_sof.is_error);
    assert_eq!(bad_sof.data["code"], json!("image_save_failed"));
    assert!(!out.exists());

    // JPEG with mismatched SOS component length (`ns=2` requires seg_len=10, not 8).
    let bad_sos_len = [
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x09, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00,
        0xFF, 0xDA, 0x00, 0x08, 0x02, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x42, 0xFF, 0xD9,
    ];
    let mut bad_sos = image_result(&bad_sos_len, "image/jpeg");
    req.apply(&mut bad_sos);
    assert!(bad_sos.is_error);
    assert_eq!(bad_sos.data["code"], json!("image_save_failed"));
    assert!(!out.exists());

    // JPEG with valid SOF0 + valid SOS but empty entropy payload immediately followed by EOI.
    let empty_entropy = [
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0x09, 0x00, 0x10, 0x01, 0x01, 0x11, 0x00,
        0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0xFF, 0xD9,
    ];
    let mut no_entropy = image_result(&empty_entropy, "image/jpeg");
    req.apply(&mut no_entropy);
    assert!(no_entropy.is_error);
    assert_eq!(no_entropy.data["code"], json!("image_save_failed"));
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
        let serialized = serde_json::to_value(&advertised).unwrap();
        let rows = serialized.as_array().unwrap();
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

            // AUDIT-20261213-030 P1-1: tools accepting Host `save_path` must
            // NEVER advertise MCP `readOnlyHint: true`.
            let row = rows.iter().find(|r| r["name"] == name).unwrap();
            assert_ne!(
                row["annotations"]["readOnlyHint"],
                json!(true),
                "{name} must not advertise readOnlyHint=true while supporting Host save_path"
            );
        }
        let controls = rows
            .iter()
            .find(|r| r["name"] == "computer.controls")
            .unwrap();
        assert_eq!(controls["annotations"]["readOnlyHint"], json!(true));
    }
}
