//! Regression tests for `RWI-TICKET-20261213-016` (3-device all-online 16 KiB budget,
//! static `unavailable_error` exclusion, `runtime_status.pointer_feedback` collapse, and Tier-4
//! `state.capabilities` tool-list count compaction while preserving all IDs/permissions/faults).
use super::*;
use crate::gateway::presentation::COMPACT_BYTES;
use serde_json::json;

fn realistic_capabilities_array() -> Value {
    let mut rows = Vec::new();
    for id in [
        "computer.targets",
        "computer.discover",
        "computer.bind_window",
        "computer.attach_window",
        "computer.detach_window",
        "computer.snapshot",
        "computer.controls",
        "computer.image",
        "computer.result",
        "computer.claim",
        "computer.release",
        "computer.operation",
        "computer.cancel",
        "computer.hotkey",
        "computer.recover_input",
        "computer.live",
        "computer.live_image",
        "computer.companion_live",
        "computer.pointer_feedback",
        "computer.verify",
        "computer.wait_for",
        "computer.js",
        "computer.js_reset",
    ] {
        rows.push(json!({
            "id": id,
            "implemented": true,
            "authorized": true,
            "available": true,
            "reason": null
        }));
    }
    for id in [
        "computer.observe",
        "computer.resolve",
        "computer.resolve_view",
        "computer.act",
        "computer.act_checked",
        "computer.capture_visual",
        "computer.set_text",
        "computer.focus_element",
        "computer.select_window_local",
        "computer.move_window",
        "computer.resize_window",
        "computer.window_state",
        "computer.focus_window",
        "computer.click",
        "computer.hover",
        "computer.scroll",
        "computer.drag",
        "computer.batch",
    ] {
        rows.push(json!({
            "id": id,
            "implemented": true,
            "authorized": true,
            "available": false,
            "reason": "selected_window_required"
        }));
    }
    rows.push(json!({
        "id": "computer.launch_application",
        "implemented": false,
        "authorized": false,
        "available": false,
        "reason": "lifecycle_unimplemented"
    }));
    Value::Array(rows)
}

fn realistic_executor_features() -> Value {
    json!({
        "resolve_view_red_marker_cluster": {
            "implemented": true,
            "opt_in_required": true,
            "unavailable_error": "red_marker_anchor_unavailable",
            "scope": "compact red dot cluster on animated bitmap canvas only; ordinary pixels unchanged"
        },
        "click_delivery_options": {
            "implemented": true,
            "routes": ["background_skylight_experimental", "background_public_appkit_experimental"]
        },
        "snapshot_jpeg_q70_v1": {
            "implemented": true,
            "default_format": "jpeg",
            "default_quality": 70
        },
        "targets_build_handshake_v1": {
            "implemented": true,
            "protocol_version": 2
        }
    })
}

fn verbose_idle_pointer_feedback(platform: &str) -> Value {
    json!({
        "implemented": true,
        "installed": true,
        "created": true,
        "visible": false,
        "platform": platform,
        "note": "Visual-only non-activating overlay marker; never dispatches input, never moves the real cursor, never steals focus, and never attests goal completion; click-through transparent layered window.",
        "surface_policy": "display_coordinate_overlay_only_no_input_authority_no_focus_change_no_replay",
        "last_point": null,
        "last_error": null,
        "error": null
    })
}

fn online_device(device_id: &str, platform: &str, adapter: &str) -> (Value, Value) {
    let target_handle = format!("{device_id}:desktop");
    let permissions = if platform == "macos" {
        json!({
            "accessibility": true,
            "post_event": true,
            "listen_event": true,
            "screen_capture": true,
            "screenshot_api": true,
            "macos_product_version": "27.3"
        })
    } else {
        json!({
            "uipi_ready": true,
            "desktop_accessible": true,
            "interactive_session": true
        })
    };
    let sps = if platform == "windows" {
        json!({
            "pid": 4120,
            "session_id": 1,
            "user_sid": "S-1-5-21-1000-2000-3000-1001",
            "token_privilege": "medium_il_uiaccess_false"
        })
    } else {
        json!({
            "status": "available",
            "permissions": permissions.clone(),
            "pointer_feedback": verbose_idle_pointer_feedback(platform)
        })
    };
    let device = json!({
        "device_id": device_id,
        "is_error": false,
        "adapter_transport": {
            "connected": true,
            "reused_checkouts": 4
        },
        "state": {
            "platform": platform,
            "adapter": adapter,
            "availability": "available",
            "service": "healthy",
            "native_context": {"host": device_id, "session": "s1", "seat": "seat0", "desktop": "default"},
            "build_info": {
                "component": "rwi-agent",
                "version": "0.4.0-m3a.7",
                "git_sha": "a80153d17283",
                "protocol_version": 2,
                "features": ["device_wire_v2", "fault_classification_v1", "snapshot_jpeg_q70_v1"]
            },
            "runtime_status": {
                "status": "available",
                "permissions": permissions.clone(),
                "pointer_feedback": verbose_idle_pointer_feedback(platform),
                "native_context": {"host": device_id, "session": "s1", "seat": "seat0", "desktop": "default"}
            },
            "service_process_status": sps,
            "live_desktop_facts": {
                "identity": {"host": device_id, "session": "s1", "seat": "seat0", "desktop": "default"},
                "scope": "read-only desktop snapshot",
                "values": {
                    "pointer_feedback": verbose_idle_pointer_feedback(platform)
                }
            },
            "executor_features": realistic_executor_features(),
            "capabilities": realistic_capabilities_array(),
            "recent_operations": [{"request_id": "r1"}]
        }
    });
    let target = json!({
        "target": target_handle,
        "capabilities": {
            "adapter": adapter,
            "platform": platform,
            "permissions": permissions,
            "window_selected": false,
            "lock_state": "unlocked",
            "secure_event_input_enabled": false,
            "pointer_drag": {
                "implemented": true,
                "default_delivery": "background_window",
                "scope": "pinned window; background postToPid attempt"
            },
            "pointer_move": {
                "implemented": true,
                "foreground_system": {"implemented": true, "route": "explicit CGEventPost(HID)"}
            },
            "capture_visual": {"implemented": true, "max_edge": 2048},
            "set_text": {"implemented": true, "available": true},
            "focus_element": {"implemented": true, "available": true},
            "window_geometry": {"implemented": true, "available": true}
        }
    });
    (device, target)
}

#[test]
fn three_online_devices_compact_under_16_kib_preserving_ids_permissions_faults_and_drift() {
    let (mac_dev, mac_t) = online_device("mac-host", "macos", "rust-macos-native");
    let (vm_dev, vm_t) = online_device("win11-vm", "windows", "rust-windows-native");
    let (phys_dev, phys_t) = online_device("win-phys-x64", "windows", "rust-windows-native");
    let mut data = json!({
        "devices": [mac_dev, vm_dev, phys_dev],
        "targets": [mac_t, vm_t, phys_t],
        "version_drift_warnings": [{
            "device_id": "win-phys-x64",
            "kind": "agent_missing_build_info",
            "severity": "warning",
            "mcp_version": "0.4.0-m3a.7",
            "mcp_git_sha": "a80153d17283",
            "agent_version": null,
            "agent_git_sha": null,
            "mcp_only_features": ["device_wire_v2", "fault_classification_v1", "snapshot_jpeg_q70_v1"],
            "agent_only_features": []
        }],
        "presentation": {
            "version": "compact_v1",
            "details_ref": "result-1",
            "omitted_sections": []
        }
    });
    assert!(
        json_bytes(&data) > COMPACT_BYTES,
        "fixture must start over 16 KiB to exercise compaction"
    );
    let mut omitted = Vec::new();
    compact_over_budget(&mut data, &mut omitted, COMPACT_BYTES);

    let final_bytes = json_bytes(&data);
    assert!(
        final_bytes <= COMPACT_BYTES,
        "3-device all-online targets ({final_bytes} B) exceeded 16 KiB budget ({COMPACT_BYTES} B)"
    );
    assert!(data.get("over_budget").is_none());

    // All 3 device IDs, target handles, macOS 4/4 TCC, Windows token_privilege, drift warning,
    // and restricted_or_unavailable tool entry MUST stay intact.
    assert_eq!(data["targets"][0]["target"], "mac-host:desktop");
    assert_eq!(data["targets"][1]["target"], "win11-vm:desktop");
    assert_eq!(data["targets"][2]["target"], "win-phys-x64:desktop");
    for perm in [
        "accessibility",
        "post_event",
        "listen_event",
        "screen_capture",
    ] {
        assert_eq!(
            data["targets"][0]["capabilities"]["permissions"][perm],
            true
        );
    }
    assert_eq!(
        data["devices"][1]["state"]["service_process_status"]["token_privilege"],
        "medium_il_uiaccess_false"
    );
    assert_eq!(
        data["devices"][2]["state"]["service_process_status"]["token_privilege"],
        "medium_il_uiaccess_false"
    );
    assert_eq!(
        data["version_drift_warnings"][0]["device_id"],
        "win-phys-x64"
    );
    for didx in 0..3 {
        let state = &data["devices"][didx]["state"];
        // Static `unavailable_error` no longer blocks executor_features compaction.
        assert!(
            state["executor_features"].get("details_pointer").is_some(),
            "device {didx} executor_features should compact"
        );
        // Idle runtime_status.pointer_feedback is collapsed cleanly.
        assert!(
            state["runtime_status"]["pointer_feedback"]
                .get("details_pointer")
                .is_some(),
            "device {didx} runtime_status.pointer_feedback should collapse"
        );
        // Restricted/unavailable tool rows remain preserved verbatim even after Tier-4 count summary.
        assert_eq!(
            state["capabilities"]["restricted_or_unavailable"][0]["id"],
            "computer.launch_application"
        );
    }
}

#[test]
fn runtime_pointer_feedback_faults_and_real_executor_errors_are_never_collapsed() {
    let (mut dev, target) = online_device("win-phys-x64", "windows", "rust-windows-native");
    dev["state"]["runtime_status"]["pointer_feedback"]["error"] = json!("overlay_init_failed");
    dev["state"]["executor_features"]["last_error"] = json!("feature_probe_failed");
    let mut data = json!({
        "devices": [dev],
        "targets": [target],
        "presentation": {"version": "compact_v1", "omitted_sections": []}
    });
    let mut omitted = Vec::new();
    compact_over_budget(&mut data, &mut omitted, 512);
    assert_eq!(
        data["devices"][0]["state"]["runtime_status"]["pointer_feedback"]["error"],
        "overlay_init_failed"
    );
    assert_eq!(
        data["devices"][0]["state"]["executor_features"]["last_error"],
        "feature_probe_failed"
    );
}

#[test]
fn degraded_pointer_feedback_non_array_tools_and_external_unavailable_error_are_preserved() {
    // 1. Degraded/uncertain runtime_status.pointer_feedback (visible=false, error=null) MUST NOT collapse.
    for (label, patch) in [
        ("stopped", json!({"stopped": true})),
        (
            "resource_release_uncertain",
            json!({"capture_state": {"resource_release_uncertain": true, "visibility_known": true}}),
        ),
        (
            "visibility_unknown",
            json!({"capture_state": {"resource_release_uncertain": false, "visibility_known": false}}),
        ),
    ] {
        let (mut dev, target) = online_device("win-phys-x64", "windows", "rust-windows-native");
        let pf = dev["state"]["runtime_status"]["pointer_feedback"]
            .as_object_mut()
            .unwrap();
        for (k, v) in patch.as_object().unwrap() {
            pf.insert(k.clone(), v.clone());
        }
        let mut data = json!({
            "devices": [dev],
            "targets": [target],
            "presentation": {"version": "compact_v1", "omitted_sections": []}
        });
        let mut omitted = Vec::new();
        compact_over_budget(&mut data, &mut omitted, 512);
        let out_pf = &data["devices"][0]["state"]["runtime_status"]["pointer_feedback"];
        assert!(
            out_pf.get("details_pointer").is_none(),
            "{label} degraded pointer_feedback must never be collapsed: {out_pf}"
        );
    }

    // 2. Non-array available_tools / selected_window_required_tools MUST NOT be removed by Tier-4.
    let mut non_array_data = json!({
        "devices": [{
            "device_id": "mac-host",
            "state": {
                "capabilities": {
                    "available_tools": {"unexpected": "object"},
                    "selected_window_required_tools": "unexpected_string"
                }
            }
        }]
    });
    assert!(!tiers::compact_ready_tool_lists(
        &mut non_array_data,
        &["mac-host".to_owned()]
    ));
    assert_eq!(
        non_array_data["devices"][0]["state"]["capabilities"]["available_tools"],
        json!({"unexpected": "object"})
    );
    assert_eq!(
        non_array_data["devices"][0]["state"]["capabilities"]["selected_window_required_tools"],
        json!("unexpected_string")
    );

    // 3. `unavailable_error` OUTSIDE `executor_features` stays a real fault key (P3-1).
    assert!(is_fault_key("unavailable_error"));
    assert!(has_fault_field(
        &json!({"unavailable_error": "real_runtime_error"})
    ));
    assert!(!executor_features_has_fault(&realistic_executor_features()));
    assert!(executor_features_has_fault(&json!({
        "resolve_view_red_marker_cluster": {
            "unavailable_error": "red_marker_anchor_unavailable",
            "last_error": "probe_failed"
        }
    })));
}

fn realistic_mac_pointer_click() -> Value {
    let prose = "selected native window supports an opt-in attempted pair; receiving/effect must be independently verified";
    json!({
        "implemented": true,
        "default_delivery": "background_window",
        "background_skylight_experimental": {
            "implemented": true,
            "available": true,
            "delivery": "background_skylight_experimental",
            "route": "private SkyLight window-local experimental down/up pair with strict native bounds and PID checks",
            "scope": "explicitly opted-in selected native window only; never substitutes AXPress or foreground HID clicks",
            "reason": prose,
            "extra_notes": "x".repeat(900)
        },
        "background_skylight_appkit_experimental": {
            "implemented": true,
            "available": true,
            "delivery": "background_skylight_appkit_experimental",
            "route": "private SkyLight AppKit experimental down/up pair with strict native bounds and PID checks",
            "scope": "explicitly opted-in selected native window only; never substitutes AXPress or foreground HID clicks",
            "reason": prose,
            "extra_notes": "y".repeat(900)
        },
        "background_public_appkit_experimental": {
            "implemented": true,
            "available": true,
            "delivery": "background_public_appkit_experimental",
            "mouse_subtypes": ["default", "touch"],
            "event_sources": ["private", "appkit_factory"],
            "route": "public AppKit NSEvent/CGEvent experimental pair with strict native bounds and PID checks",
            "reason": "ready to attempt; client acceptance unknown",
            "extra_notes": "z".repeat(900)
        },
        "background_public_appkit_zero_number_experimental": {
            "implemented": true,
            "available": true,
            "delivery": "background_public_appkit_zero_number_experimental",
            "mouse_subtypes": ["default", "touch"],
            "event_sources": ["private", "appkit_factory"],
            "route": "public AppKit zero-window-number experimental pair with strict native bounds and PID checks",
            "reason": "ready to attempt; client acceptance unknown",
            "extra_notes": "w".repeat(900)
        }
    })
}

#[test]
fn three_online_devices_with_mac_window_selected_pointer_click_stays_within_16kib_and_preserves_real_faults()
 {
    let (mac_dev, mut mac_target) = online_device("mac-host", "macos", "rust-macos-native");
    let (win_vm_dev, win_vm_target) = online_device("win11-vm", "windows", "rust-windows-native");
    let (win_phys_dev, win_phys_target) =
        online_device("win-phys-x64", "windows", "rust-windows-native");
    mac_target["capabilities"]["window_selected"] = json!(true);
    mac_target["capabilities"]["pointer_click"] = realistic_mac_pointer_click();
    assert!(json_bytes(&mac_target["capabilities"]["pointer_click"]) > 4000);

    let mut child_target = mac_target.clone();
    child_target["target"] = json!("mac-host:attached-child");

    let mut data = json!({
        "devices": [mac_dev, win_vm_dev, win_phys_dev],
        "targets": [mac_target, child_target, win_vm_target, win_phys_target],
        "presentation": {"version": "compact_v1", "omitted_sections": []}
    });
    let mut omitted = Vec::new();
    compact_over_budget(&mut data, &mut omitted, COMPACT_BYTES);
    let final_bytes = json_bytes(&data);
    assert!(
        final_bytes <= COMPACT_BYTES,
        "3-device + selected mac window + attached child targets ({final_bytes} B) exceeded {COMPACT_BYTES} B"
    );
    assert!(data.get("over_budget").is_none());
    assert_eq!(data["targets"][0]["capabilities"]["window_selected"], true);
    // Tier-1 already compacts healthy pointer_click sub-branches so 3-device + selected window
    // fits within 16 KiB; if Tier-3 also triggers, pointer_click drops cleanly to details_pointer.
    if let Some(pc) = data["targets"][0]["capabilities"].get("pointer_click") {
        assert_eq!(
            pc["background_skylight_experimental"]["details_pointer"],
            "/targets/0/capabilities/pointer_click/background_skylight_experimental"
        );
        assert!(
            pc["background_skylight_experimental"]
                .get("reason")
                .is_none()
        );
    } else {
        assert_eq!(
            data["targets"][0]["capabilities"]["details_pointer"],
            "/targets/0/capabilities"
        );
    }

    // Under a tighter budget forcing Tier-3, healthy pointer_click MUST drop completely.
    let mut tight_data = data.clone();
    let mut tight_omitted = Vec::new();
    compact_over_budget(&mut tight_data, &mut tight_omitted, 512);
    assert!(
        tight_data["targets"][0]["capabilities"]
            .get("pointer_click")
            .is_none(),
        "healthy pointer_click must drop in Tier-3 when over budget"
    );
    assert_eq!(
        tight_data["targets"][0]["capabilities"]["details_pointer"],
        "/targets/0/capabilities"
    );

    // Real error inside pointer_click MUST still be preserved (never silently dropped).
    let (mac_dev2, mut mac_target2) = online_device("mac-host", "macos", "rust-macos-native");
    mac_target2["capabilities"]["window_selected"] = json!(true);
    let mut faulty_pc = realistic_mac_pointer_click();
    faulty_pc["background_skylight_experimental"]["last_error"] = json!("skylight_symbol_missing");
    mac_target2["capabilities"]["pointer_click"] = faulty_pc;
    let mut data2 = json!({
        "devices": [mac_dev2],
        "targets": [mac_target2],
        "presentation": {"version": "compact_v1", "omitted_sections": []}
    });
    let mut omitted2 = Vec::new();
    compact_over_budget(&mut data2, &mut omitted2, 512);
    assert_eq!(
        data2["targets"][0]["capabilities"]["pointer_click"]["background_skylight_experimental"]["last_error"],
        "skylight_symbol_missing"
    );

    // AUDIT-20261213-020 P1-3: Real macOS `pointer_click` producers report SPI/factory/input
    // degradation ONLY via `available: false` + `reason` (never `last_error`). Both Tier-1
    // and Tier-3 MUST preserve degraded `available: false` branches and their exact `reason`.
    let (mac_dev3, mut mac_target3) = online_device("mac-host", "macos", "rust-macos-native");
    mac_target3["capabilities"]["window_selected"] = json!(true);
    let mut degraded_pc = realistic_mac_pointer_click();
    degraded_pc["background_skylight_experimental"]["available"] = json!(false);
    degraded_pc["background_skylight_experimental"]["reason"] =
        json!("SLEventPostToPid or window-local addressing SPI is unavailable");
    mac_target3["capabilities"]["pointer_click"] = degraded_pc;
    let mut data3 = json!({
        "devices": [mac_dev3],
        "targets": [mac_target3],
        "presentation": {"version": "compact_v1", "omitted_sections": []}
    });
    let mut omitted3 = Vec::new();
    compact_over_budget(&mut data3, &mut omitted3, 512);
    let degraded_branch =
        &data3["targets"][0]["capabilities"]["pointer_click"]["background_skylight_experimental"];
    assert_eq!(degraded_branch["available"], false);
    assert_eq!(
        degraded_branch["reason"],
        "SLEventPostToPid or window-local addressing SPI is unavailable"
    );
    // Healthy sibling branch still stripped its informational `reason` in Tier-1.
    assert!(
        data3["targets"][0]["capabilities"]["pointer_click"]["background_public_appkit_experimental"]
            .get("reason")
            .is_none()
    );
}

#[test]
fn desktop_system_modals_survive_tier3_compaction_on_devices_and_targets() {
    let (mut dev, mut target) = online_device("mac-host", "macos", "rust-macos-native");
    let modal = json!([{
        "window": "cgwindow:404",
        "pid": 512,
        "owner_name": "CoreServicesUIAgent",
        "title": "Blender",
        "interruption_class": "dismissible_os_dialog",
        "requires_human_action": false,
        "recommended_action": "inspect_or_dismiss_dialog",
        "semantic_only": true
    }]);
    dev["state"]["live_desktop_facts"]["values"]["desktop_system_modals"] = modal.clone();
    target["capabilities"]["desktop_system_modals"] = modal.clone();
    let mut data = json!({
        "devices": [dev],
        "targets": [target],
        "presentation": {"version": "compact_v1", "omitted_sections": []}
    });
    let mut omitted = Vec::new();
    compact_over_budget(&mut data, &mut omitted, 512);
    assert_eq!(
        data["devices"][0]["state"]["live_desktop_facts"]["values"]["desktop_system_modals"],
        modal
    );
    assert_eq!(
        data["targets"][0]["capabilities"]["desktop_system_modals"],
        modal
    );
}
