use super::*;

#[test]
fn three_online_devices_with_saturated_cjk_modals_compact_under_16_kib_preserving_faults_and_drift()
{
    let cjk_owner: String = "系统安全授权弹窗".repeat(12);
    let cjk_title: String = "请输入管理员密码以确认继续操作".repeat(8);
    let make_modals = |prefix: &str| -> Value {
        Value::Array(
            (0..8)
                .map(|i| {
                    json!({
                        "window": format!("{prefix}:{i}"),
                        "pid": 4000 + i,
                        "owner_name": format!("{cjk_owner}-{i}"),
                        "title": format!("{cjk_title}-{i}"),
                        "interruption_class": if i == 0 { "protected_security_modal" } else { "dismissible_os_dialog" },
                        "requires_human_action": i == 0,
                        "recommended_action": if i == 0 { "escalate_to_human_and_wait" } else { "inspect_or_dismiss_dialog" },
                        "display": {"id": 1, "built_in": true},
                        "rectangle": [100.0, 100.0, 440.0, 240.0]
                    })
                })
                .collect(),
        )
    };
    let (mut mac_dev, mut mac_t) = online_device("mac-host", "macos", "rust-macos-native");
    let (mut vm_dev, mut vm_t) = online_device("win11-vm", "windows", "rust-windows-native");
    let (mut phys_dev, mut phys_t) =
        online_device("win-phys-x64", "windows", "rust-windows-native");
    for (dev, target, prefix) in [
        (&mut mac_dev, &mut mac_t, "cgwindow"),
        (&mut vm_dev, &mut vm_t, "hwnd"),
        (&mut phys_dev, &mut phys_t, "hwnd"),
    ] {
        let modals = make_modals(prefix);
        dev["state"]["live_desktop_facts"]["values"]["desktop_system_modals"] = modals.clone();
        // Even if an older/stale target echoed a duplicate, Tier-1 deduplicates it.
        target["capabilities"]["desktop_system_modals"] = modals;
    }
    phys_dev["state"]["runtime_status"]["pointer_feedback"]["error"] = json!("overlay_init_failed");
    let mut data = json!({
        "devices": [mac_dev, vm_dev, phys_dev],
        "targets": [mac_t, vm_t, phys_t],
        "version_drift_warnings": [{
            "device_id": "win-phys-x64",
            "kind": "agent_missing_build_info",
            "severity": "warning",
            "mcp_version": "0.4.0-m3a.7",
            "mcp_git_sha": "3f49e3de",
            "agent_version": null,
            "agent_git_sha": null,
            "mcp_only_features": ["device_wire_v2"],
            "agent_only_features": []
        }],
        "presentation": {"version": "compact_v1", "details_ref": "result-1", "omitted_sections": []}
    });
    let mut omitted = Vec::new();
    compact_over_budget(&mut data, &mut omitted, COMPACT_BYTES);
    let final_bytes = json_bytes(&data);
    assert!(
        final_bytes <= COMPACT_BYTES,
        "3 devices x 8 CJK modals ({final_bytes} B) exceeded 16 KiB budget ({COMPACT_BYTES} B)"
    );
    // Deduplicated from targets[*].capabilities; fault key & version_drift_warnings stay intact.
    for t in data["targets"].as_array().unwrap() {
        assert!(t["capabilities"].get("desktop_system_modals").is_none());
    }
    assert_eq!(
        data["version_drift_warnings"][0]["device_id"],
        "win-phys-x64"
    );
    assert_eq!(
        data["devices"][2]["state"]["runtime_status"]["pointer_feedback"]["error"],
        "overlay_init_failed"
    );
    // Every device retains modal signal + details_pointer under live_desktop_facts.values.
    for d in data["devices"].as_array().unwrap() {
        let vals = &d["state"]["live_desktop_facts"]["values"];
        assert!(vals.get("desktop_system_modals").is_some());
        assert!(
            vals["desktop_system_modals"]
                .get("details_pointer")
                .is_some()
                || vals.get("desktop_system_modals_details_pointer").is_some()
        );
    }
}
