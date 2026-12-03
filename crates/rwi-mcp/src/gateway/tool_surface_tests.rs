use super::*;

#[test]
fn registry_tracks_discover_bind_snapshot_click_and_lease_chain() {
    let mut reg = Registry::default();
    let discover = DeviceResult::value(json!({
        "windows": [{
            "window": "cgwindow:10",
            "pid": 99847,
            "owner": "Calculator",
            "bundle_id": "com.apple.calculator",
            "title": "Calculator"
        }]
    }));
    reg.observe("computer.discover", Some("mac-host"), &json!({}), &discover);

    let bind = DeviceResult::value(json!({
        "target": "mac-host:win:1",
        "selection": { "bound": { "window": "cgwindow:10", "pid": 99847 } }
    }));
    reg.observe("computer.bind_window", Some("mac-host"), &json!({}), &bind);

    let click_args = json!({ "target": "mac-host:win:1", "x": 100, "y": 200 });
    let click_res = DeviceResult::value(json!({ "ok": true }));
    let resolved = reg.resolve(Some("mac-host"), &click_args, &click_res);
    assert_eq!(resolved.pid, Some(99847));
    assert_eq!(resolved.bundle_id.as_deref(), Some("com.apple.calculator"));
    assert_eq!(resolved.display_name.as_deref(), Some("Calculator"));

    let claim = DeviceResult::value(json!({
        "lease": "lease-abc",
        "target": "mac-host:win:1"
    }));
    reg.observe(
        "computer.claim",
        Some("mac-host"),
        &json!({"target": "mac-host:win:1"}),
        &claim,
    );
    let act_resolved = reg.resolve(
        Some("mac-host"),
        &json!({ "lease": "lease-abc" }),
        &DeviceResult::value(json!({ "ok": true })),
    );
    assert_eq!(
        act_resolved.bundle_id.as_deref(),
        Some("com.apple.calculator")
    );
}

#[test]
fn build_surface_prefers_bundle_id_and_falls_back_to_display_name_with_logo() {
    let mac_icon = CachedIconInfo {
        label: "Calculator".into(),
        bundle_id: Some("com.apple.calculator".into()),
        logo_data_url: Some("data:image/png;base64,AAAA".into()),
    };
    let mac_surface = build_computer_surface(&AppHint::default(), Some(&mac_icon)).unwrap();
    assert_eq!(mac_surface["kind"], "computerUse");
    assert_eq!(mac_surface["app"]["kind"], "appId");
    assert_eq!(mac_surface["app"]["appId"], "com.apple.calculator");
    assert_eq!(mac_surface["logoUrl"], "data:image/png;base64,AAAA");

    let win_icon = CachedIconInfo {
        label: "Paint".into(),
        bundle_id: None,
        logo_data_url: Some("data:image/png;base64,BBBB".into()),
    };
    let win_surface = build_computer_surface(&AppHint::default(), Some(&win_icon)).unwrap();
    assert_eq!(win_surface["app"]["kind"], "displayName");
    assert_eq!(win_surface["app"]["displayName"], "Paint");
    assert_eq!(win_surface["logoUrl"], "data:image/png;base64,BBBB");
    assert!(build_computer_surface(&AppHint::default(), None).is_none());
}

#[test]
fn attach_preserves_existing_live_view_meta_and_leaves_content_untouched() {
    let mut reply = CallToolResult::structured(json!({"ok": true}));
    let mut existing = Meta::new();
    existing
        .0
        .insert("rwi/live_view".into(), json!({"view_key": "abc"}));
    reply.meta = Some(existing);

    let before_content = serde_json::to_value(&reply.content).unwrap();
    let before_structured = reply.structured_content.clone();
    let out = attach(
        reply,
        Some(json!({
            "kind": "computerUse",
            "app": { "kind": "appId", "appId": "com.apple.finder" }
        })),
    );
    assert_eq!(serde_json::to_value(&out.content).unwrap(), before_content);
    assert_eq!(out.structured_content, before_structured);
    let meta = out.meta.expect("meta preserved");
    assert_eq!(meta.0["rwi/live_view"]["view_key"], "abc");
    assert_eq!(
        meta.0["codex/toolSurface"]["app"]["appId"],
        "com.apple.finder"
    );
}
