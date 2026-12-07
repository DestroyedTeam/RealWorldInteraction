use super::*;

#[test]
fn dual_os_online_targets_fits_16kib_preserves_faults_and_colon_device_ids() {
    let mut caps_list = Vec::new();
    for i in 0..36 {
        caps_list.push(json!({
            "id": format!("computer.tool_{i}"),
            "implemented": true,
            "authorized": true,
            "available": true,
            "reason": null
        }));
    }
    caps_list.push(json!({
        "id": "browser.session",
        "implemented": true,
        "authorized": false,
        "available": false,
        "reason": "browser_policy_not_configured"
    }));
    let verbose_block = || {
        json!({
            "implemented": true,
            "available": true,
            "detail_a": "x".repeat(450),
            "detail_b": "y".repeat(450),
        })
    };
    let raw = json!({
        "devices": [
            {
                "device_id": "lab:mac-host",
                "state": {
                    "device_id": "lab:mac-host",
                    "platform": "macos",
                    "instance": "inst-mac",
                    "native_context": {"host": "mac"},
                    "capabilities": caps_list,
                    "runtime_status": {
                        "console": {"uid": 501, "on_console": true},
                        "security_session_id": "100002",
                        "context_probe": {"blob": "z".repeat(700)},
                        "permissions": {"accessibility": true, "permission_model": {"schema": "macos_27_3_split_tcc", "note": "long prose note"}}
                    },
                    "live_desktop_facts": {
                        "identity": {"host": "mac"},
                        "scope": "sampled",
                        "values": {
                            "pointer_feedback": {
                                "implemented": true,
                                "installed": true,
                                "created": false,
                                "visible": false,
                                "last_error": "overlay_init_failed"
                            }
                        }
                    }
                }
            },
            {
                "device_id": "win11-vm",
                "state": {
                    "device_id": "win11-vm",
                    "platform": "windows",
                    "instance": "inst-win",
                    "native_context": {"host": "win"},
                    "capabilities": caps_list,
                    "runtime_status": {"permissions": {"uia": true}},
                    "live_desktop_facts": {
                        "identity": {"host": "win"},
                        "scope": "sampled",
                        "values": {
                            "pointer_feedback": {
                                "implemented": true,
                                "installed": true,
                                "created": false,
                                "visible": false,
                                "last_error": null,
                                "padding": "p".repeat(600)
                            }
                        }
                    }
                }
            }
        ],
        "targets": [
            {
                "target": "lab:mac-host:inst-mac:desktop",
                "identity": {"host": "mac"},
                "capabilities": {
                    "adapter": "rust-macos-native",
                    "set_text": verbose_block(),
                    "focus_element": verbose_block(),
                    "select_window_local": verbose_block(),
                    "local_pixel_grounding": verbose_block(),
                    "live": verbose_block(),
                    "capture_visual": verbose_block(),
                    "pointer_drag": verbose_block(),
                    "background_input": verbose_block(),
                }
            },
            {
                "target": "win11-vm:inst-win:desktop",
                "identity": {"host": "win"},
                "capabilities": {
                    "adapter": "rust-windows-native",
                    "set_text": verbose_block(),
                    "focus_element": verbose_block(),
                    "select_window_local": verbose_block(),
                    "local_pixel_grounding": verbose_block(),
                    "live": verbose_block(),
                    "capture_visual": verbose_block(),
                    "pointer_drag": verbose_block(),
                    "background_input": verbose_block(),
                }
            }
        ]
    });
    assert!(serde_json::to_vec(&raw).unwrap().len() > COMPACT_BYTES);
    let out = Presentation::default()
        .project("computer.targets", DeviceResult::value(&raw))
        .data;
    let out_bytes = serde_json::to_vec(&out).unwrap().len();
    assert!(
        out_bytes <= COMPACT_BYTES,
        "dual-OS targets must stay <= {COMPACT_BYTES} B including presentation, got {out_bytes}"
    );
    assert!(out["presentation"].get("over_budget").is_none());
    assert_eq!(out["active_targets"][0]["device_id"], "lab:mac-host");
    assert_eq!(out["active_targets"][1]["device_id"], "win11-vm");
    assert_eq!(
        out["devices"][0]["state"]["live_desktop_facts"]["values"]["pointer_feedback"]["last_error"],
        "overlay_init_failed"
    );
    let mac_caps = &out["devices"][0]["state"]["capabilities"];
    assert!(
        serde_json::to_string(mac_caps)
            .unwrap()
            .contains("browser_policy_not_configured")
    );
}

#[test]
fn faulty_service_process_status_is_preserved_while_healthy_duplicate_collapses() {
    let raw = json!({
        "devices": [
            {
                "device_id": "mac-faulty",
                "state": {
                    "platform": "macos",
                    "runtime_status": {"status": "available", "permissions": {"accessibility": true}},
                    "service_process_status": {
                        "status": "degraded",
                        "last_error": "launchd_helper_restarting",
                        "detail": "d".repeat(600)
                    },
                    "recent_operations": [{"id": "op1", "blob": "r".repeat(16_500)}]
                }
            },
            {
                "device_id": "mac-healthy",
                "state": {
                    "platform": "macos",
                    "runtime_status": {"status": "available", "permissions": {"accessibility": true}},
                    "service_process_status": {"status": "available", "permissions": {"accessibility": true}}
                }
            }
        ],
        "targets": [
            {
                "target": "mac-faulty:inst:desktop",
                "capabilities": {"adapter": "rust-macos-native"}
            },
            {
                "target": "mac-healthy:inst:desktop",
                "capabilities": {"adapter": "rust-macos-native"}
            }
        ]
    });
    let out = Presentation::default()
        .project("computer.targets", DeviceResult::value(&raw))
        .data;
    assert_eq!(
        out["devices"][0]["state"]["service_process_status"]["status"],
        "degraded"
    );
    assert_eq!(
        out["devices"][0]["state"]["service_process_status"]["last_error"],
        "launchd_helper_restarting"
    );
    assert_eq!(
        out["devices"][1]["state"]["service_process_status"]["details_pointer"],
        "/devices/1/state/service_process_status"
    );
}

#[test]
fn borderline_targets_with_omitted_sections_and_locked_device_without_targets_stay_in_budget() {
    let mut caps_list = Vec::new();
    for i in 0..40 {
        caps_list.push(json!({
            "id": format!("computer.tool_{i}"),
            "implemented": true,
            "authorized": true,
            "available": true,
            "reason": null
        }));
    }
    let raw = json!({
        "devices": [
            {
                "device_id": "locked-mac",
                "state": {
                    "platform": "macos",
                    "availability": "unavailable",
                    "capabilities": caps_list,
                    "executor_features": {"a": "x".repeat(2500)},
                    "recent_operations": [{"id": "old", "blob": "y".repeat(3000)}]
                }
            },
            {
                "device_id": "online-mac",
                "state": {
                    "platform": "macos",
                    "capabilities": caps_list,
                    "runtime_status": {"permissions": {"accessibility": true}},
                    "note_padding": "p".repeat(6200)
                }
            }
        ],
        "targets": [
            {
                "target": "online-mac:inst:desktop",
                "capabilities": {
                    "adapter": "rust-macos-native",
                    "background_input": {"implemented": true, "blob": "z".repeat(400)},
                    "extra_policy": {"blob": "q".repeat(4000)}
                }
            }
        ]
    });
    let out = Presentation::default()
        .project("computer.targets", DeviceResult::value(&raw))
        .data;
    let out_bytes = serde_json::to_vec(&out).unwrap().len();
    assert!(
        out_bytes <= COMPACT_BYTES,
        "borderline payload + omitted_sections must trigger next pass and stay <= {COMPACT_BYTES} B, got {out_bytes}"
    );
    assert!(out["presentation"].get("over_budget").is_none());
    // Locked device with no `targets[]` entry must also have been compacted.
    assert!(
        out["devices"][0]["state"]
            .get("recent_operations")
            .is_none()
    );
    assert_eq!(
        out["devices"][0]["state"]["executor_features"]["details_pointer"],
        "/devices/0/state/executor_features"
    );
}
