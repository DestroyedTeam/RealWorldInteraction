use super::*;
use rwi_link_trust::IdentityPaths;
use rwi_native_link::device::{CompanionLiveConfig, PairedDevice};
use std::os::unix::fs::DirBuilderExt;
use std::sync::atomic::{AtomicBool, Ordering};

struct MockState {
    calls: Mutex<Vec<(String, Value)>>,
    slot_occupied: AtomicBool,
    manual_live: AtomicBool,
}

async fn setup_mock_gateway(
    companion_ctrl: Controller,
) -> (
    tempfile::TempDir,
    Gateway,
    Arc<MockState>,
    tokio::sync::watch::Sender<bool>,
    tokio::task::JoinHandle<io::Result<()>>,
) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join("private");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let pairing = rwi_link_trust::provision(&root.join("trust")).unwrap();
    let identity = IdentityPaths::in_profile(&root.join("trust/agent"));
    let tls = identity
        .load()
        .unwrap()
        .server_config(std::slice::from_ref(&pairing.model.certificate_sha256))
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = listener.local_addr().unwrap();
    let state = Arc::new(MockState {
        calls: Mutex::new(Vec::new()),
        slot_occupied: AtomicBool::new(false),
        manual_live: AtomicBool::new(false),
    });
    let st = state.clone();
    let (stop, rx) = tokio::sync::watch::channel(false);
    let server = tokio::spawn(rwi_native_link::device::serve(
        listener,
        tls,
        move |_, request: Request| {
            let st = st.clone();
            async move {
                let result = match request.call {
                    Call::Describe => DeviceResult::value(json!({
                        "availability": "available",
                        "context_valid": true,
                        "targets": [{"target": "dev:inst:ctx"}],
                    })),
                    Call::OpenContext => DeviceResult::value(json!({
                        "context": "ctx",
                        "targets": [{"target": "dev:inst:ctx"}],
                    })),
                    Call::CloseContext => DeviceResult::value(json!({"closed": true})),
                    Call::Cached { tool, arguments } if tool == AGENT_METHOD => {
                        st.calls
                            .lock()
                            .unwrap()
                            .push((tool.clone(), arguments.clone()));
                        if arguments["action"] == "sync" {
                            if st.slot_occupied.load(Ordering::Acquire) {
                                DeviceResult::error(
                                    "companion_live_slot_occupied",
                                    "Another session owns the companion Live panel.",
                                )
                            } else if st.manual_live.load(Ordering::Acquire) {
                                DeviceResult::error("manual_live_active", "Manual Live active.")
                            } else {
                                DeviceResult::value(json!({
                                    "session_id": "live:1",
                                    "status": "running",
                                    "companion": true,
                                }))
                            }
                        } else {
                            DeviceResult::value(json!({
                                "session_id": "live:1",
                                "status": "stopped",
                                "action": arguments["action"],
                                "companion": true,
                            }))
                        }
                    }
                    _ => DeviceResult::value(json!({"ok": true})),
                };
                device::Reply {
                    version: device::PROTOCOL_VERSION,
                    id: request.id,
                    device: request.device,
                    instance: "inst".into(),
                    result,
                }
            }
        },
        rx,
    ));
    let mut gateway = Gateway::new(Ok(AdapterProfile {
        devices: vec![PairedDevice {
            device_id: "dev".into(),
            endpoint,
            identity: IdentityPaths::in_profile(&root.join("trust/model")),
            agent_pin: pairing.agent.certificate_sha256,
        }],
        companion_live: None,
        tool_surface: None,
    }));
    gateway.companion_live = Arc::new(companion_ctrl);
    // Open context and populate handles cleanly via targets().
    let targets = gateway.targets(Some("dev")).await;
    assert!(!targets.is_error, "{:?}", targets.data);
    gateway
        .companion_live_after_tool("computer.targets", &json!({}), &targets)
        .await;
    (temp, gateway, state, stop, server)
}

#[test]
fn subsession_env_and_explicit_off_suppress_companion_live() {
    let enabled = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 120_000,
        ..Default::default()
    };
    // Default with no profile and no env -> disabled.
    assert!(!resolve_config_with(None, |_| None).enabled);
    // Profile enabled with clean env -> enabled with 120s idle.
    let cfg = resolve_config_with(Some(&enabled), |_| None);
    assert!(cfg.enabled);
    assert_eq!(cfg.idle_complete, Duration::from_secs(120));

    // Sub-session env vars suppress even when profile is enabled.
    for (k, v) in [
        ("T3CODE_THREAD_ID", "thread:delegated-task:abc123"),
        ("T3CODE_THREAD_ID", "thread:subagent:xyz"),
        ("CODEX_SUBAGENT", "1"),
        ("CLAUDE_CODE_SUBAGENT", "true"),
        ("ANTIGRAVITY_SUBAGENT", "yes"),
        ("RWI_SUBAGENT", "1"),
        ("RWI_COMPANION_LIVE", "off"),
        ("RWI_COMPANION_LIVE", "0"),
    ] {
        let cfg = resolve_config_with(Some(&enabled), |key| (key == k).then(|| v.to_owned()));
        assert!(!cfg.enabled, "expected suppression for {k}={v}");
    }

    // Normal T3 Code main thread ID does NOT suppress.
    let main_cfg = resolve_config_with(Some(&enabled), |key| {
        (key == "T3CODE_THREAD_ID")
            .then(|| "thread:be37f243-2038-4b5d-9cd8-c711d24ce44a".to_owned())
    });
    assert!(main_cfg.enabled);
}

#[tokio::test]
async fn companion_auto_starts_follows_windows_zero_rpc_same_window_and_completes_on_detach() {
    let (_tmp, gw, state, stop, server) = setup_mock_gateway(Controller::for_test(
        Duration::from_secs(60),
        Duration::from_secs(30),
    ))
    .await;

    // targets & discover never start companion Live.
    gw.companion_live_after_tool(
        "computer.discover",
        &json!({"target": "dev:inst:ctx"}),
        &DeviceResult::value(json!({"windows": []})),
    )
    .await;
    assert!(state.calls.lock().unwrap().is_empty());

    // First attach_window (Calc) -> sync(owner=root, source=calc).
    let calc = "dev:inst:ctx:window:calc";
    let finder = "dev:inst:ctx:window:finder";
    gw.remember("dev", &json!({"target": calc}));
    gw.remember("dev", &json!({"target": finder}));
    gw.companion_live_after_tool(
        "computer.attach_window",
        &json!({"target": "dev:inst:ctx"}),
        &DeviceResult::value(json!({
            "attached": true,
            "target": calc,
            "parent_target": "dev:inst:ctx",
        })),
    )
    .await;
    {
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1["action"], "sync");
        assert_eq!(calls[0].1["owner_target"], "dev:inst:ctx");
        assert_eq!(calls[0].1["source_target"], calc);
        assert_eq!(calls[0].1["options"]["companion"], true);
    }

    // Repeated operations on the SAME window within keepalive window send ZERO extra RPCs.
    for tool in ["computer.snapshot", "computer.click", "computer.click"] {
        gw.companion_live_after_tool(
            tool,
            &json!({"target": calc}),
            &DeviceResult::value(json!({"ok": true})),
        )
        .await;
    }
    assert_eq!(state.calls.lock().unwrap().len(), 1);

    // Attaching Finder hot-swaps SAME root owner to Finder.
    gw.companion_live_after_tool(
        "computer.attach_window",
        &json!({"target": "dev:inst:ctx"}),
        &DeviceResult::value(json!({
            "attached": true,
            "target": finder,
            "parent_target": "dev:inst:ctx",
        })),
    )
    .await;
    {
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].1["action"], "sync");
        assert_eq!(calls[1].1["owner_target"], "dev:inst:ctx");
        assert_eq!(calls[1].1["source_target"], finder);
    }

    // Detaching Finder while Calc is still active falls back cleanly to Calc!
    gw.companion_live_after_tool(
        "computer.detach_window",
        &json!({"target": finder}),
        &DeviceResult::value(json!({"detached": true, "target": finder})),
    )
    .await;
    {
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[2].1["action"], "sync");
        assert_eq!(calls[2].1["source_target"], calc);
    }

    // Detaching Calc (last active window) triggers async `complete` (`✓ RWI DONE`).
    gw.companion_live_after_tool(
        "computer.detach_window",
        &json!({"target": calc}),
        &DeviceResult::value(json!({"detached": true, "target": calc})),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    {
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[3].1["action"], "complete");
        assert_eq!(calls[3].1["owner_target"], "dev:inst:ctx");
    }

    gw.close().await;
    stop.send_replace(true);
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn companion_idle_timer_pauses_in_flight_fires_complete_and_wakes_on_next_op() {
    let (_tmp, gw, state, stop, server) = setup_mock_gateway(Controller::for_test(
        Duration::from_millis(120),
        Duration::from_secs(30),
    ))
    .await;
    let calc = "dev:inst:ctx:window:calc";
    gw.remember("dev", &json!({"target": calc}));

    // Hold in-flight guard while attaching and waiting > idle_complete.
    {
        let _guard = gw.companion_live.begin_call(&gw, "computer.attach_window");
        gw.companion_live_after_tool(
            "computer.attach_window",
            &json!({"target": "dev:inst:ctx"}),
            &DeviceResult::value(json!({
                "attached": true,
                "target": calc,
                "parent_target": "dev:inst:ctx",
            })),
        )
        .await;
        tokio::time::sleep(Duration::from_millis(180)).await;
        // Must NOT fire while in-flight!
        assert_eq!(state.calls.lock().unwrap().len(), 1);
    }

    // Guard dropped -> idle timer fires complete after ~120ms.
    tokio::time::sleep(Duration::from_millis(220)).await;
    {
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].1["action"], "complete");
    }

    // Later operation on the same window wakes Companion Live right back up!
    {
        let _guard = gw.companion_live.begin_call(&gw, "computer.snapshot");
        gw.companion_live_after_tool(
            "computer.snapshot",
            &json!({"target": calc}),
            &DeviceResult::value(json!({"ok": true})),
        )
        .await;
    }
    {
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[2].1["action"], "sync");
        assert_eq!(calls[2].1["source_target"], calc);
    }

    gw.close().await;
    stop.send_replace(true);
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn companion_backs_off_on_slot_occupied_and_yields_to_manual_live() {
    let (_tmp, gw, state, stop, server) = setup_mock_gateway(Controller::for_test(
        Duration::from_secs(60),
        Duration::from_secs(30),
    ))
    .await;
    let calc = "dev:inst:ctx:window:calc";
    gw.remember("dev", &json!({"target": calc}));

    // Unmarked sub-session hits `companion_live_slot_occupied` -> silent backoff (no spam).
    state.slot_occupied.store(true, Ordering::Release);
    for _ in 0..3 {
        gw.companion_live_after_tool(
            "computer.snapshot",
            &json!({"target": calc}),
            &DeviceResult::value(json!({"ok": true})),
        )
        .await;
    }
    assert_eq!(
        state.calls.lock().unwrap().len(),
        1,
        "must back off after companion_live_slot_occupied"
    );

    // Clear backoff and allow sync, then manual Live yields & stops companion Live.
    state.slot_occupied.store(false, Ordering::Release);
    gw.companion_live
        .inner
        .lock()
        .unwrap()
        .devices
        .get_mut("dev")
        .unwrap()
        .suppressed_until = None;
    gw.companion_live_after_tool(
        "computer.snapshot",
        &json!({"target": calc}),
        &DeviceResult::value(json!({"ok": true})),
    )
    .await;
    assert_eq!(state.calls.lock().unwrap().len(), 2);

    gw.yield_companion_for_manual_live(calc).await;
    {
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[2].1["action"], "stop");
    }
    // Subsequent ops do not re-trigger while manual_live is active.
    gw.companion_live_after_tool(
        "computer.click",
        &json!({"target": calc}),
        &DeviceResult::value(json!({"ok": true})),
    )
    .await;
    assert_eq!(state.calls.lock().unwrap().len(), 3);

    gw.close().await;
    stop.send_replace(true);
    server.await.unwrap().unwrap();
}

#[tokio::test]
async fn default_remote_or_background_scope_skips_local_foreground_and_triggers_on_occluded() {
    use rwi_native_link::device::CompanionLiveScope;

    let ctrl = Controller::for_test_with_scope(
        Duration::from_secs(60),
        Duration::from_secs(30),
        CompanionLiveScope::RemoteOrBackground,
    );
    let (_tmp, gw, state, stop, server) = setup_mock_gateway(ctrl).await;
    let calc = "dev:inst:ctx:window:cgwindow:50";
    gw.remember("dev", &json!({"target": calc}));

    // Local foreground visible window must NOT auto-pop a floating native Companion Live panel.
    gw.companion_live_after_tool(
        "computer.snapshot",
        &json!({"target": calc}),
        &DeviceResult::value(json!({"window_occluded": false, "foreground": true})),
    )
    .await;
    assert_eq!(
        state.calls.lock().unwrap().len(),
        0,
        "local foreground op must not pop floating Companion Live by default"
    );

    // Local occluded/background window DOES activate Companion Live and includes host_client_pid.
    gw.companion_live_after_tool(
        "computer.snapshot",
        &json!({"target": calc}),
        &DeviceResult::value(json!({"window_occluded": true})),
    )
    .await;
    {
        let calls = state.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1["action"], "sync");
        assert_eq!(
            calls[0].1["options"]["host_client_pid"],
            json!(std::process::id())
        );
    }

    gw.close().await;
    stop.send_replace(true);
    server.await.unwrap().unwrap();

    // RemoteOnly never triggers on local device even when occluded.
    let remote_only = Controller::for_test_with_scope(
        Duration::from_secs(60),
        Duration::from_secs(30),
        CompanionLiveScope::RemoteOnly,
    );
    let (_tmp2, gw2, state2, stop2, server2) = setup_mock_gateway(remote_only).await;
    gw2.remember("dev", &json!({"target": calc}));
    gw2.companion_live_after_tool(
        "computer.snapshot",
        &json!({"target": calc}),
        &DeviceResult::value(json!({"window_occluded": true})),
    )
    .await;
    assert_eq!(state2.calls.lock().unwrap().len(), 0);
    gw2.close().await;
    stop2.send_replace(true);
    server2.await.unwrap().unwrap();
}
