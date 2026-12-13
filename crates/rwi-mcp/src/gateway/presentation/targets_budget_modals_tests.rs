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

#[test]
fn modal_compaction_accounts_for_omitted_sections_note_at_16kib_boundary() {
    let (mut mac_dev, mac_t) = online_device("mac-host", "macos", "rust-macos-native");
    let modals: Vec<Value> = (0..4)
        .map(|i| {
            json!({
                "window": format!("cgwindow:{i}"),
                "pid": 5000 + i,
                "owner_name": format!("CoreServicesUIAgent-{i}"),
                "title": "X".repeat(120),
                "interruption_class": if i == 0 { "protected_security_modal" } else { "dismissible_os_dialog" },
                "requires_human_action": i == 0,
                "recommended_action": if i == 0 { "escalate_to_human_and_wait" } else { "inspect_or_dismiss_dialog" },
                "display": {"id": 1, "built_in": true},
                "rectangle": [100.0, 100.0, 440.0, 240.0]
            })
        })
        .collect();
    mac_dev["state"]
        .as_object_mut()
        .unwrap()
        .remove("build_info");
    mac_dev["state"]["live_desktop_facts"]["values"]["desktop_system_modals"] = json!(modals);
    // Step 1: Compact Tiers 1..4 with empty modals (`budget = 1`) to measure exact base size,
    // then run `compact_desktop_system_modals_for_budget` with `budget = usize::MAX` so ONLY
    // Stage 1 + `omitted_sections` (+121 B) runs, yielding the exact Stage-1 byte count.
    let mut probe_dev = mac_dev.clone();
    probe_dev["state"]["runtime_status"]["pointer_feedback"]["error"] = json!("E");
    let mut probe = json!({
        "devices": [probe_dev],
        "targets": [mac_t.clone()],
        "presentation": {"version": "compact_v1", "details_ref": "result-1", "omitted_sections": []}
    });
    let mut probe_omitted = Vec::new();
    // Temporarily stash modals so Tiers 1..4 compact the rest of `probe` cleanly.
    let saved_modals = probe["devices"][0]["state"]["live_desktop_facts"]["values"]
        .as_object_mut()
        .unwrap()
        .remove("desktop_system_modals")
        .unwrap();
    compact_over_budget(&mut probe, &mut probe_omitted, 1);
    probe["devices"][0]["state"]["live_desktop_facts"]["values"]["desktop_system_modals"] =
        saved_modals;
    assert!(tiers::compact_desktop_system_modals_for_budget(
        &mut probe,
        &["mac-host".to_owned()],
        usize::MAX,
        &mut probe_omitted,
    ));
    assert_eq!(
        probe["devices"][0]["state"]["live_desktop_facts"]["values"]["desktop_system_modals"]
            .as_array()
            .map(Vec::len),
        Some(2),
        "Stage 1 must slim 4 modals to top 2"
    );
    let stage1_with_note = json_bytes(&probe);
    // Pad the preserved fault string so Stage 1 + omitted_sections lands at 16,440 B
    // (~16,319 B WITHOUT the 121 B omitted_sections note -> old bug would stop at Stage 1 and overflow!).
    let target_pad = 1 + (16_440usize.saturating_sub(stage1_with_note));
    mac_dev["state"]["runtime_status"]["pointer_feedback"]["error"] = json!("E".repeat(target_pad));
    let mut data = json!({
        "devices": [mac_dev],
        "targets": [mac_t],
        "presentation": {"version": "compact_v1", "details_ref": "result-1", "omitted_sections": []}
    });
    let mut omitted = Vec::new();
    compact_over_budget(&mut data, &mut omitted, COMPACT_BYTES);
    let final_bytes = json_bytes(&data);
    assert!(
        final_bytes <= COMPACT_BYTES,
        "final targets including omitted_sections ({final_bytes} B) must stay <= {COMPACT_BYTES} B"
    );
    assert!(
        data["devices"][0]["state"]["live_desktop_facts"]["values"]["desktop_system_modals"]
            .is_object(),
        "boundary overflow with omitted_sections note (Stage 1 = ~16,440 B > 16,384 B) must advance to Stage 2 summary object"
    );
}
