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

#[test]
fn preserves_windows_pointer_error_divergent_service_status_and_nested_tier3_faults() {
    let raw = json!({
        "devices": [
            {
                "device_id": "win11-vm",
                "adapter_transport": {
                    "authenticated_connections": 1,
                    "last_describe_reconnect": {"outcome": "failed", "reconnect_failure": {"message": "tls_reset"}}
                },
                "state": {
                    "platform": "windows",
                    "runtime_status": {"status": "available", "permissions": {"uia": true}},
                    "service_process_status": {
                        "status": "available",
                        "pid": 7860,
                        "user_sid": "S-1-5-21-test",
                        "session_id": 1,
                        "token_privilege": "medium"
                    },
                    "capabilities": [
                        {
                            "id": "computer.act",
                            "implemented": true,
                            "authorized": true,
                            "available": true,
                            "reason": {"code": "structured_non_string_reason"}
                        }
                    ],
                    "live_desktop_facts": {
                        "values": {
                            "pointer_feedback": {
                                "implemented": true,
                                "visible": false,
                                "error": "win32_presenter_init_failed"
                            }
                        }
                    },
                    "recent_operations": [{"id": "op1", "blob": "r".repeat(16_500)}]
                }
            },
            {
                "device_id": "mac-divergent",
                "state": {
                    "platform": "macos",
                    "runtime_status": {"status": "available", "lock_state": "unlocked", "secure_event_input_enabled": false},
                    "service_process_status": {"status": "available", "lock_state": "locked", "secure_event_input_enabled": true}
                }
            },
            {
                "device_id": "future-nonstring-adapter",
                "state": {
                    "platform": "windows",
                    "recent_operations": [{"id": "keep-me", "blob": "k".repeat(400)}]
                }
            }
        ],
        "targets": [
            {
                "target": "win11-vm:inst:desktop",
                "capabilities": {
                    "adapter": "rust-windows-native",
                    "pointer_move": {
                        "foreground_system": {
                            "implemented": true,
                            "last_error": "sendinput_blocked",
                            "padding": "z".repeat(4000)
                        }
                    },
                    "custom_policy": {
                        "error": "policy_fault_must_survive_tier3",
                        "padding": "w".repeat(1200)
                    },
                    "huge_benign": {"padding": "q".repeat(14_000)}
                }
            },
            {
                "target": "mac-divergent:inst:desktop",
                "capabilities": {"adapter": "rust-macos-native"}
            },
            {
                "target": "future-nonstring-adapter:inst:desktop",
                "capabilities": {
                    "adapter": {"name": "future-v2"},
                    "custom_block": {"keep": true}
                }
            }
        ]
    });
    let out = Presentation::default()
        .project("computer.targets", DeviceResult::value(&raw))
        .data;
    assert_eq!(
        out["devices"][0]["state"]["live_desktop_facts"]["values"]["pointer_feedback"]["error"],
        "win32_presenter_init_failed"
    );
    assert_eq!(
        out["devices"][0]["state"]["service_process_status"]["pid"],
        7860
    );
    assert_eq!(
        out["devices"][0]["state"]["service_process_status"]["token_privilege"],
        "medium"
    );
    assert_eq!(
        out["devices"][1]["state"]["service_process_status"]["lock_state"],
        "locked"
    );
    assert_eq!(
        out["devices"][0]["adapter_transport"]["last_describe_reconnect"]["outcome"],
        "failed"
    );
    assert!(
        serde_json::to_string(&out["devices"][0]["state"]["capabilities"])
            .unwrap()
            .contains("structured_non_string_reason")
    );
    assert_eq!(
        out["targets"][0]["capabilities"]["pointer_move"]["foreground_system"]["last_error"],
        "sendinput_blocked"
    );
    assert_eq!(
        out["targets"][0]["capabilities"]["custom_policy"]["error"],
        "policy_fault_must_survive_tier3"
    );
    assert!(
        out["devices"][2]["state"]
            .get("recent_operations")
            .is_some()
    );
    assert_eq!(
        out["targets"][2]["capabilities"]["custom_block"]["keep"],
        true
    );
}

#[test]
fn tier1_compact_section_object_preserves_dispatch_error_reconnect_failure_and_nested_faults() {
    let raw = json!({
        "devices": [
            {
                "device_id": "mac-host",
                "state": {
                    "platform": "macos",
                    "runtime_status": {"status": "available"},
                    "recent_operations": [{"id": "op1", "blob": "r".repeat(16_500)}]
                }
            }
        ],
        "targets": [
            {
                "target": "mac-host:inst:desktop",
                "capabilities": {
                    "adapter": "rust-macos-native",
                    "input_dispatch": {
                        "implemented": true,
                        "available": true,
                        "dispatch_error": {"code": "post_event_denied"},
                        "nested_probe": {"reconnect_failure": {"message": "reset"}},
                        "verbose_prose": "v".repeat(1000)
                    },
                    "pointer_move": {
                        "foreground_system": {
                            "implemented": true,
                            "original_failure": {"message": "cursor_fenced"},
                            "verbose_prose": "p".repeat(1000)
                        }
                    }
                }
            }
        ]
    });
    let out = Presentation::default()
        .project("computer.targets", DeviceResult::value(&raw))
        .data;
    let disp = &out["targets"][0]["capabilities"]["input_dispatch"];
    assert_eq!(disp["dispatch_error"]["code"], "post_event_denied");
    assert_eq!(
        disp["nested_probe"]["reconnect_failure"]["message"],
        "reset"
    );
    assert!(disp.get("verbose_prose").is_none());
    assert_eq!(
        out["targets"][0]["capabilities"]["pointer_move"]["foreground_system"]["original_failure"]
            ["message"],
        "cursor_fenced"
    );
}

#[test]
fn default_and_capability_flag_keys_do_not_block_budget_compaction() {
    let raw = json!({
        "devices": [
            {
                "device_id": "mac-host",
                "state": {
                    "platform": "macos",
                    "runtime_status": {"status": "available", "filler": "s".repeat(11_000)},
                    "executor_features": {
                        "live_display_modes": {"default": "inline", "padding": "e".repeat(9_000)}
                    },
                    "recent_operations": [{"id": "op1", "blob": "r".repeat(2_000)}]
                }
            }
        ],
        "targets": [
            {
                "target": "mac-host:inst:desktop",
                "capabilities": {
                    "adapter": "rust-macos-native",
                    "capture_visual": {
                        "implemented": true,
                        "max_edge": {"default": 1024, "minimum": 64, "maximum": 2048},
                        "note": "c".repeat(2000)
                    },
                    "live": {
                        "implemented": true,
                        "default_duration_ms": 120000,
                        "note": "l".repeat(2000)
                    },
                    "visual_only_snapshot": {
                        "implemented": true,
                        "ax_error_preserved": true,
                        "note": "v".repeat(2000)
                    },
                    "pointer_move": {
                        "implemented": true,
                        "default_delivery": "background_window",
                        "extra": "p".repeat(6000)
                    }
                }
            }
        ]
    });
    let out = Presentation::default()
        .project("computer.targets", DeviceResult::value(&raw))
        .data;
    assert!(out["presentation"].get("over_budget").is_none());
    assert!(
        out["devices"][0]["state"]["executor_features"]
            .get("details_pointer")
            .is_some(),
        "executor_features with 'default' key must compact when healthy"
    );
    let caps = &out["targets"][0]["capabilities"];
    assert!(caps.get("pointer_move").is_none());
    assert!(caps.get("capture_visual").is_none());
    assert!(caps.get("live").is_none());
    assert!(caps.get("visual_only_snapshot").is_none());
}

#[test]
fn falsy_healthy_error_keys_compact_while_mid_key_error_tokens_are_preserved() {
    let raw = json!({
        "devices": [
            {
                "device_id": "mac-host",
                "state": {
                    "platform": "macos",
                    "runtime_status": {"status": "available", "filler": "s".repeat(14_000)},
                    "executor_features": {
                        "is_error": false,
                        "error_count": 0,
                        "errors": [],
                        "last_error": "",
                        "padding": "e".repeat(6_000)
                    }
                }
            }
        ],
        "targets": [
            {
                "target": "mac-host:inst:desktop",
                "capabilities": {
                    "adapter": "rust-macos-native",
                    "input_dispatch": {
                        "implemented": true,
                        "validation_error_code": "bad_state",
                        "note": "d".repeat(3_000)
                    },
                    "pointer_move": {
                        "implemented": true,
                        "is_error": false,
                        "extra": "p".repeat(3_000)
                    }
                }
            }
        ]
    });
    let out = Presentation::default()
        .project("computer.targets", DeviceResult::value(&raw))
        .data;
    assert!(out["presentation"].get("over_budget").is_none());
    assert!(
        out["devices"][0]["state"]["executor_features"]
            .get("details_pointer")
            .is_some(),
        "healthy falsy error fields must not block compaction"
    );
    let caps = &out["targets"][0]["capabilities"];
    assert!(caps.get("pointer_move").is_none());
    assert_eq!(caps["input_dispatch"]["validation_error_code"], "bad_state");
}
