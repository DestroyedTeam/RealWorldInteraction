use super::*;
use rwi_link_trust::IdentityPaths;
use rwi_native_link::device::{CompanionLiveConfig, PairedDevice};
use std::os::unix::fs::DirBuilderExt;

#[tokio::test]
async fn remote_device_streams_headlessly_to_operator_host_without_remote_popup() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("private");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let pairing = rwi_link_trust::provision(&root.join("trust")).unwrap();
    let identity = IdentityPaths::in_profile(&root.join("trust/agent"));
    let tls_mac = identity
        .load()
        .unwrap()
        .server_config(std::slice::from_ref(&pairing.model.certificate_sha256))
        .unwrap();
    let tls_win = identity
        .load()
        .unwrap()
        .server_config(std::slice::from_ref(&pairing.model.certificate_sha256))
        .unwrap();

    let mac_calls: Arc<Mutex<Vec<(String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
    let win_calls: Arc<Mutex<Vec<(String, Value)>>> = Arc::new(Mutex::new(Vec::new()));
    let sample_png = STANDARD.encode(rwi_imaging::encode_rgb([2, 2], &[9u8; 12]).unwrap());
    let sample_icon = STANDARD.encode(rwi_imaging::encode_rgb([1, 1], &[1, 2, 3]).unwrap());

    let (stop, rx) = tokio::sync::watch::channel(false);
    let mac_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mac_ep = mac_listener.local_addr().unwrap();
    let mc = mac_calls.clone();
    let mac_srv = tokio::spawn(rwi_native_link::device::serve(
        mac_listener,
        tls_mac,
        move |_, req: Request| {
            let mc = mc.clone();
            async move {
                let result = match req.call {
                    Call::Describe => DeviceResult::value(json!({
                        "availability": "available",
                        "context_valid": true,
                        "targets": [{"target": "mac-host:m1:c1"}],
                    })),
                    Call::OpenContext => DeviceResult::value(json!({
                        "context": "c1",
                        "targets": [{"target": "mac-host:m1:c1"}],
                    })),
                    Call::CloseContext => DeviceResult::value(json!({"closed": true})),
                    Call::Cached { tool, arguments } if tool == AGENT_METHOD => {
                        mc.lock().unwrap().push((tool, arguments));
                        DeviceResult::value(json!({"session_id": "live:mac1", "status": "running"}))
                    }
                    _ => DeviceResult::value(json!({"ok": true})),
                };
                device::Reply {
                    version: device::PROTOCOL_VERSION,
                    id: req.id,
                    device: req.device,
                    instance: "m1".into(),
                    result,
                }
            }
        },
        rx.clone(),
    ));

    let win_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let win_ep = win_listener.local_addr().unwrap();
    let wc = win_calls.clone();
    let sp = sample_png.clone();
    let si = sample_icon.clone();
    let win_srv = tokio::spawn(rwi_native_link::device::serve(
        win_listener,
        tls_win,
        move |_, req: Request| {
            let wc = wc.clone();
            let sp = sp.clone();
            let si = si.clone();
            async move {
                let result = match req.call {
                    Call::Describe => DeviceResult::value(json!({
                        "availability": "available",
                        "context_valid": true,
                        "targets": [{"target": "win11-vm:w1:c2"}],
                    })),
                    Call::OpenContext => DeviceResult::value(json!({
                        "context": "c2",
                        "targets": [{"target": "win11-vm:w1:c2"}],
                    })),
                    Call::CloseContext => DeviceResult::value(json!({"closed": true})),
                    Call::Cached { tool, arguments } if tool == AGENT_METHOD => {
                        wc.lock().unwrap().push((tool, arguments));
                        DeviceResult::value(json!({"session_id": "live:win1", "status": "running"}))
                    }
                    Call::Cached { tool, arguments } if tool == "computer.live_image" => {
                        wc.lock().unwrap().push((tool, arguments));
                        let mut res = DeviceResult::value(json!({
                            "state": "ready",
                            "cursor": {"generation": 1, "sequence": 1},
                            "image_size": [2, 2],
                            "title": "Calculator",
                            "app_icon": {
                                "id": "win-calc",
                                "label": "Calculator",
                                "base64": si,
                            }
                        }));
                        res.images.push(rwi_core::device::DeviceImage {
                            mime: "image/png".into(),
                            base64: sp,
                        });
                        res
                    }
                    _ => DeviceResult::value(json!({"ok": true})),
                };
                device::Reply {
                    version: device::PROTOCOL_VERSION,
                    id: req.id,
                    device: req.device,
                    instance: "w1".into(),
                    result,
                }
            }
        },
        rx,
    ));

    let companion_cfg = CompanionLiveConfig {
        enabled: true,
        scope: rwi_native_link::device::CompanionLiveScope::All,
        idle_complete_ms: 60_000,
        presenter_device_id: Some("mac-host".into()),
        ..Default::default()
    };
    let mut gw = Gateway::new(Ok(AdapterProfile {
        devices: vec![
            PairedDevice {
                device_id: "mac-host".into(),
                endpoint: mac_ep,
                identity: IdentityPaths::in_profile(&root.join("trust/model")),
                agent_pin: pairing.agent.certificate_sha256.clone(),
            },
            PairedDevice {
                device_id: "win11-vm".into(),
                endpoint: win_ep,
                identity: IdentityPaths::in_profile(&root.join("trust/model")),
                agent_pin: pairing.agent.certificate_sha256,
            },
        ],
        companion_live: Some(companion_cfg.clone()),
        tool_surface: None,
    }));
    // Isolate from host process subagent env vars (e.g. T3CODE_THREAD_ID=delegated-task).
    gw.companion_live = Arc::new(Controller::from_profile_without_env(Some(&companion_cfg)));
    // Open only win11-vm via targets (simulating user targeting Win11 directly).
    let t_win = gw.targets(Some("win11-vm")).await;
    assert!(!t_win.is_error);
    gw.companion_live_after_tool(
        "computer.targets",
        &json!({"device_id": "win11-vm"}),
        &t_win,
    )
    .await;

    let win_calc = "win11-vm:w1:c2:window:calc";
    gw.remember("win11-vm", &json!({"target": win_calc}));
    gw.companion_live_after_tool(
        "computer.attach_window",
        &json!({"target": "win11-vm:w1:c2"}),
        &DeviceResult::value(json!({
            "attached": true,
            "target": win_calc,
            "parent_target": "win11-vm:w1:c2",
        })),
    )
    .await;

    // Wait briefly for relay tick to poll win11-vm and push present_remote to mac-host.
    tokio::time::sleep(Duration::from_millis(500)).await;
    {
        let w = win_calls.lock().unwrap();
        let sync = w
            .iter()
            .find(|(t, a)| t == AGENT_METHOD && a["action"] == "sync")
            .expect("headless sync on win11-vm");
        assert_eq!(
            sync.1["options"]["host_image_only"], true,
            "remote device must never pop native panel"
        );
        assert!(sync.1["options"]["host_view_id"].as_str().is_some());
        assert!(w.iter().any(|(t, a)| t == AGENT_METHOD
            && a["action"] == "view_update"
            && a["view"]["visible"] == true));
        assert!(w.iter().any(|(t, _)| t == "computer.live_image"));
    }
    {
        let m = mac_calls.lock().unwrap();
        let pushed = m
            .iter()
            .find(|(t, a)| t == AGENT_METHOD && a["action"] == "present_remote")
            .expect("mac-host present_remote");
        assert_eq!(pushed.1["remote"]["source_device"], "win11-vm");
        assert_eq!(pushed.1["remote"]["title"], "Calculator");
        assert_eq!(pushed.1["remote"]["app_icon"]["id"], "win-calc");
    }

    // Switching to a local Mac window stops win11 relay and syncs mac-host locally;
    // then switching BACK to the already-attached win_calc via snapshot (<30s) immediately restarts relay!
    let mac_calc = "mac-host:m1:c1:window:calc";
    gw.remember("mac-host", &json!({"target": mac_calc}));
    gw.companion_live_after_tool(
        "computer.attach_window",
        &json!({"target": "mac-host:m1:c1"}),
        &DeviceResult::value(json!({
            "attached": true,
            "target": mac_calc,
            "parent_target": "mac-host:m1:c1",
        })),
    )
    .await;
    assert!(
        mac_calls
            .lock()
            .unwrap()
            .iter()
            .any(|(t, a)| t == AGENT_METHOD
                && a["action"] == "sync"
                && a["source_target"] == mac_calc),
        "expected local mac-host sync on cross-device switch"
    );
    let win_syncs_before = win_calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(t, a)| t == AGENT_METHOD && a["action"] == "sync")
        .count();
    gw.companion_live_after_tool(
        "computer.snapshot",
        &json!({"target": win_calc}),
        &DeviceResult::value(json!({"ok": true})),
    )
    .await;
    let win_syncs_after = win_calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(t, a)| t == AGENT_METHOD && a["action"] == "sync")
        .count();
    assert_eq!(
        win_syncs_after,
        win_syncs_before + 1,
        "snapshot on win_calc after local Mac switch must immediately restart win11 relay"
    );

    // Detaching last window on win11-vm stops headless win11 producer AND sends complete to mac-host!
    gw.companion_live_after_tool(
        "computer.detach_window",
        &json!({"target": win_calc}),
        &DeviceResult::value(json!({"detached": true, "target": win_calc})),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert!(win_calls.lock().unwrap().iter().any(
        |(t, a)| t == AGENT_METHOD && matches!(a["action"].as_str(), Some("complete" | "stop"))
    ));
    assert!(
        mac_calls
            .lock()
            .unwrap()
            .iter()
            .any(|(t, a)| t == AGENT_METHOD && a["action"] == "complete")
    );
    // B1 regression: after outer relay.task is aborted, the inner 1s renew_task MUST also be
    // aborted via AbortOnDrop and emit ZERO additional `view_update` RPCs across >1s.
    let view_updates_after_stop = win_calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(t, a)| t == AGENT_METHOD && a["action"] == "view_update")
        .count();
    tokio::time::sleep(Duration::from_millis(1250)).await;
    let view_updates_later = win_calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(t, a)| t == AGENT_METHOD && a["action"] == "view_update")
        .count();
    assert_eq!(
        view_updates_later, view_updates_after_stop,
        "aborted remote relay must never leak 1Hz renew_task view_update heartbeats"
    );

    // Concurrent remote sync + manual yield must serialize cleanly without leaking an orphaned relay.
    let gw2 = gw.clone();
    let gw3 = gw.clone();
    let win_calc_str = win_calc.to_owned();
    let ((), ()) = tokio::join!(
        async move {
            gw2.companion_live_after_tool(
                "computer.snapshot",
                &json!({"target": win_calc_str}),
                &DeviceResult::value(json!({"ok": true})),
            )
            .await;
        },
        async move {
            gw3.yield_companion_for_manual_live("mac-host:m1:c1").await;
        }
    );
    assert!(
        gw.companion_live.inner.lock().unwrap().relay.is_none(),
        "manual yield racing remote sync must never leave an orphaned relay"
    );

    gw.close().await;
    stop.send_replace(true);
    mac_srv.await.unwrap().unwrap();
    win_srv.await.unwrap().unwrap();
}
