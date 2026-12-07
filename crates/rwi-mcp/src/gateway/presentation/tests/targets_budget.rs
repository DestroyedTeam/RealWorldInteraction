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
