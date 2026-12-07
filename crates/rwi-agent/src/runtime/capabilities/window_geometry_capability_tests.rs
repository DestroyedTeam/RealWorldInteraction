use super::*;

#[test]
fn window_geometry_requires_native_implemented_flag_and_platform_prerequisites() {
    for caps in [
        json!({}),
        json!({"window_geometry": {"implemented": null}}),
        json!({"window_geometry": {"implemented": false, "available": true}}),
    ] {
        assert!(!window_geometry_native_implemented(&caps));
    }
    let mac_caps = json!({
        "window_geometry": {"implemented": true, "available": true},
        "permissions": {"accessibility": true}
    });
    assert!(window_geometry_native_implemented(&mac_caps));
    for tool in ["computer.resize_window", "computer.window_state"] {
        assert!(is_window_geometry_tool(tool));
        assert!(macos_tool_implemented(tool));
        assert!(windows_tool_implemented(tool));
        assert_eq!(
            macos_prerequisite(tool, &mac_caps),
            Some("selected_window_required")
        );
        assert_eq!(
            macos_prerequisite(tool, &json!({"window_geometry": {"implemented": true}})),
            Some("accessibility_permission_missing")
        );
        assert_eq!(
            windows_prerequisite(tool, &json!({"window_geometry": {"implemented": true}})),
            Some("selected_window_required")
        );
    }
}

#[test]
fn window_geometry_unsupported_platform_is_not_advertised_as_implemented() {
    let dir = tempfile::tempdir().unwrap();
    let policy = Principal {
        journal_identity: None,
        certificate: PeerPin::parse(&"a".repeat(64)).unwrap(),
        observe: true,
        input: true,
    };
    let runtime = Runtime::new(Config {
        version: 1,
        device_id: "window-geometry-test".into(),
        bind: "127.0.0.1:0".parse().unwrap(),
        identity: rwi_link_trust::IdentityPaths::in_profile(dir.path()),
        principals: vec![policy.clone()],
        state_root: dir.path().join("state"),
        platform: PlatformPolicy::Unsupported {
            platform: "offline-test".into(),
        },
    })
    .unwrap();
    let d = runtime.describe(&policy);
    for tool in ["computer.resize_window", "computer.window_state"] {
        let cap = d.data["capabilities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == tool)
            .unwrap();
        assert_eq!(cap["implemented"], false);
        assert_eq!(cap["available"], false);
        assert_eq!(cap["authorized"], true);
    }
}
