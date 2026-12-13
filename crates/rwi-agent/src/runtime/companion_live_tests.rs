use super::*;
use crate::runtime::dispatch_tests::{tracked_backend_context, wire};
use base64::Engine as _;
use rwi_core::{
    Backend, Binding, Identity, Intent, LiveSourceHandle, Oracle, Predicate, Resolved, Scene, Scope,
};
use std::sync::atomic::AtomicUsize;

#[derive(Default)]
struct MockCompanion {
    syncs: AtomicUsize,
    fast_refreshes: AtomicUsize,
    fast_remotes: AtomicUsize,
    controls: AtomicUsize,
    last_action: Mutex<Option<LiveAction>>,
}

impl rwi_core::LiveController for MockCompanion {
    fn control(&self, _: LiveAction) -> rwi_core::Result<serde_json::Value> {
        Ok(json!({"status":"running"}))
    }
    fn view_update(&self, _: rwi_core::LiveViewUpdate) -> rwi_core::Result<serde_json::Value> {
        Ok(json!({"accepted":false}))
    }
    fn control_companion(&self, action: LiveAction) -> rwi_core::Result<serde_json::Value> {
        self.controls.fetch_add(1, Ordering::SeqCst);
        *self.last_action.lock().unwrap() = Some(action);
        Ok(json!({"status":"stopped","action":action,"companion":true}))
    }
    fn refresh_companion_deadline(
        &self,
        _source_target: &str,
        _duration_ms: u64,
        _host_client_pid: Option<u32>,
    ) -> rwi_core::Result<Option<serde_json::Value>> {
        if self.syncs.load(Ordering::SeqCst) == 0 {
            return Ok(None);
        }
        self.fast_refreshes.fetch_add(1, Ordering::SeqCst);
        Ok(Some(
            json!({"session_id":"live:1","status":"running","companion":true}),
        ))
    }
    fn present_remote_companion(
        &self,
        _frame: &rwi_core::RemoteCompanionFrame,
    ) -> rwi_core::Result<Option<serde_json::Value>> {
        self.fast_remotes.fetch_add(1, Ordering::SeqCst);
        Ok(Some(
            json!({"session_id":"live:remote","status":"running","companion":true}),
        ))
    }
}

struct MockBackend {
    fixture: rwi_core::fixture::Fixture,
    mock: Arc<MockCompanion>,
}

impl Backend for MockBackend {
    fn identity(&self) -> Identity {
        self.fixture.identity()
    }
    fn capabilities(&self) -> serde_json::Value {
        self.fixture.capabilities()
    }
    fn observe(&mut self) -> rwi_core::Result<Scene> {
        self.fixture.observe()
    }
    fn act(
        &mut self,
        b: &Binding,
        r: &Resolved,
        i: &Intent,
        v: Option<&str>,
    ) -> rwi_core::Result<Option<bool>> {
        self.fixture.act(b, r, i, v)
    }
    fn inspect(&mut self, s: &Scope, p: &Predicate, e: &str) -> rwi_core::Result<Oracle> {
        self.fixture.inspect(s, p, e)
    }
    fn live_controller(&self) -> rwi_core::Result<Arc<dyn rwi_core::LiveController>> {
        Ok(self.mock.clone())
    }
    fn export_live_source(&mut self) -> rwi_core::Result<LiveSourceHandle> {
        Ok(LiveSourceHandle(Box::new(42u32)))
    }
    fn companion_live_sync(
        &mut self,
        source: LiveSourceHandle,
        options: LiveOptions,
    ) -> rwi_core::Result<serde_json::Value> {
        assert!(options.companion);
        assert_eq!(*source.0.downcast::<u32>().unwrap(), 42);
        self.mock.syncs.fetch_add(1, Ordering::SeqCst);
        Ok(json!({"session_id":"live:1","status":"running","companion":true}))
    }
}

#[tokio::test]
async fn companion_live_is_internal_authenticated_and_enforces_target_ownership() {
    assert!(
        !rwi_core::device::catalog::definitions()
            .iter()
            .any(|d| d.name == METHOD)
    );
    let temp = tempfile::tempdir().unwrap();
    let principal = Principal {
        journal_identity: None,
        certificate: PeerPin::parse(&"a".repeat(64)).unwrap(),
        observe: true,
        input: true,
    };
    let runtime = Runtime::new(Config {
        version: 1,
        device_id: "device".into(),
        bind: "127.0.0.1:0".parse().unwrap(),
        identity: rwi_link_trust::IdentityPaths::in_profile(temp.path()),
        principals: vec![principal.clone()],
        state_root: temp.path().join("state"),
        platform: crate::config::PlatformPolicy::Fixture,
    })
    .unwrap();
    let mock = Arc::new(MockCompanion::default());
    let (token, target) = tracked_backend_context(
        &runtime,
        &principal,
        Box::new(MockBackend {
            fixture: rwi_core::fixture::Fixture::default(),
            mock: mock.clone(),
        }),
    )
    .await;

    // Prepare must reject internal companion_live method.
    let prep = wire(
        &runtime,
        &principal,
        Some(&token),
        Call::Prepare {
            tool: METHOD.into(),
            arguments: json!({"action":"sync","owner_target":target,"source_target":target}),
        },
    )
    .await;
    assert!(prep.is_error);

    // Cached sync succeeds and creates zero durable executions.
    let synced = wire(
        &runtime,
        &principal,
        Some(&token),
        Call::Cached {
            tool: METHOD.into(),
            arguments: json!({"action":"sync","owner_target":target,"source_target":target}),
        },
    )
    .await;
    assert!(!synced.is_error, "{}", synced.data);
    assert_eq!(synced.data["session_id"], "live:1");
    assert_eq!(mock.syncs.load(Ordering::SeqCst), 1);

    // Foreign target rejected.
    let foreign = wire(
        &runtime,
        &principal,
        Some(&token),
        Call::Cached {
            tool: METHOD.into(),
            arguments: json!({"action":"sync","owner_target":target,"source_target":"foreign"}),
        },
    )
    .await;
    assert_eq!(foreign.data["code"], "foreign_target");

    // Busy context.gate must NOT block fast-path sync refresh or present_remote (`RWI-TICKET-20261213-003`).
    let ctx = runtime
        .context(&principal.certificate, Some(&token))
        .unwrap();
    let _busy = ctx.gate.clone().try_acquire_owned().unwrap();
    let refresh = wire(
        &runtime,
        &principal,
        Some(&token),
        Call::Cached {
            tool: METHOD.into(),
            arguments: json!({"action":"sync","owner_target":target,"source_target":target}),
        },
    )
    .await;
    assert!(
        !refresh.is_error && mock.fast_refreshes.load(Ordering::SeqCst) == 1,
        "{}",
        refresh.data
    );
    // Minimal valid 1x1 JPEG (SOI + SOF0 1x1 + EOI) accepted by validate_live_image_bytes.
    let jpg_b64 = base64::engine::general_purpose::STANDARD.encode([
        0xffu8, 0xd8, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x01, 0x00, 0x01, 0x01, 0x01, 0x11, 0x00,
        0xff, 0xd9,
    ]);
    let rem = wire(
        &runtime,
        &principal,
        Some(&token),
        Call::Cached {
            tool: METHOD.into(),
            arguments: json!({
                "action": "present_remote",
                "owner_target": target,
                "remote": {
                    "source_device": "win",
                    "title": "W",
                    "png_base64": jpg_b64,
                    "image_size": [1, 1]
                }
            }),
        },
    )
    .await;
    assert!(
        !rem.is_error && mock.fast_remotes.load(Ordering::SeqCst) == 1,
        "{}",
        rem.data
    );
    drop(_busy);

    // Complete uses lock-free live_controls lane.
    let completed = wire(
        &runtime,
        &principal,
        Some(&token),
        Call::Cached {
            tool: METHOD.into(),
            arguments: json!({"action":"complete","owner_target":target}),
        },
    )
    .await;
    assert!(!completed.is_error, "{}", completed.data);
    assert_eq!(mock.controls.load(Ordering::SeqCst), 1);
    assert_eq!(
        *mock.last_action.lock().unwrap(),
        Some(LiveAction::Complete)
    );

    // B5: closed context must fail closed on both outer lookup (`context_unknown`) and inner
    // spawn_blocking fast-path check (`context_closed`) without ever reaching live_controls.
    ctx.closed.store(true, Ordering::Release);
    assert_eq!(
        check_context_open(&ctx.closed).unwrap_err().code,
        "context_closed"
    );
    let closed_sync = wire(
        &runtime,
        &principal,
        Some(&token),
        Call::Cached {
            tool: METHOD.into(),
            arguments: json!({"action":"sync","owner_target":target,"source_target":target}),
        },
    )
    .await;
    assert!(closed_sync.is_error);
    assert_eq!(closed_sync.data["code"], "context_unknown");
    assert_eq!(mock.fast_refreshes.load(Ordering::SeqCst), 1);
    let closed_remote = wire(
        &runtime,
        &principal,
        Some(&token),
        Call::Cached {
            tool: METHOD.into(),
            arguments: json!({
                "action": "present_remote",
                "owner_target": target,
                "remote": {
                    "source_device": "win",
                    "title": "W",
                    "png_base64": jpg_b64,
                    "image_size": [1, 1]
                }
            }),
        },
    )
    .await;
    assert!(closed_remote.is_error);
    assert_eq!(closed_remote.data["code"], "context_unknown");
    assert_eq!(mock.fast_remotes.load(Ordering::SeqCst), 1);
}
