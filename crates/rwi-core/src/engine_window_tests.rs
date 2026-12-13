use super::*;
use crate::fixture::Fixture;

struct CountedFixture(Fixture);
impl Backend for CountedFixture {
    fn identity(&self) -> Identity {
        self.0.identity()
    }
    fn capabilities(&self) -> Value {
        self.0.capabilities()
    }
    fn observe(&mut self) -> Result<Scene> {
        self.0.observe()
    }
    fn act(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
        value: Option<&str>,
    ) -> Result<Option<bool>> {
        self.0.act(expected, target, intent, value)
    }
    fn inspect(&mut self, scope: &Scope, predicate: &Predicate, expected: &str) -> Result<Oracle> {
        self.0.inspect(scope, predicate, expected)
    }
    fn input_dispatch_count(&self) -> Option<u64> {
        Some(0)
    }
}

#[test]
fn default_backend_window_geometry_marks_rejected_before_dispatch_and_deduplicates() {
    let dir = std::env::temp_dir().join(format!("rwi-win-geom-{}", Uuid::new_v4()));
    let mut engine = Engine::new(dir.clone()).unwrap();
    let fixture = CountedFixture(Fixture::default());
    engine
        .register("fixture".into(), Box::new(fixture))
        .unwrap();
    let lease = engine.claim("fixture", 5_000).unwrap();

    let first = engine
        .resize_window(
            "fixture",
            &lease,
            "resize-req-1",
            WindowSize {
                width: 800,
                height: 600,
            },
        )
        .unwrap();
    assert_eq!(first["receipt"]["dispatch"], "rejected_before_dispatch");
    assert_eq!(
        first["receipt"]["dispatch_error"]["code"],
        "capability_unavailable"
    );
    assert_eq!(first["deduplicated"], false);

    let dup = engine
        .resize_window(
            "fixture",
            &lease,
            "resize-req-1",
            WindowSize {
                width: 800,
                height: 600,
            },
        )
        .unwrap();
    assert_eq!(dup["deduplicated"], true);
    assert_eq!(dup["receipt"]["deduplicated"], true);

    let conflict = engine
        .resize_window(
            "fixture",
            &lease,
            "resize-req-1",
            WindowSize {
                width: 900,
                height: 600,
            },
        )
        .unwrap_err();
    assert_eq!(conflict.code, "idempotency_conflict");

    let state = engine
        .window_state(
            "fixture",
            &lease,
            "state-req-1",
            WindowStateAction::Minimize,
        )
        .unwrap();
    assert_eq!(state["receipt"]["dispatch"], "rejected_before_dispatch");
    assert_eq!(
        state["receipt"]["dispatch_error"]["code"],
        "capability_unavailable"
    );

    let _ = fs::remove_dir_all(&dir);
}

struct ScriptedWindowBackend {
    fixture: Fixture,
    dispatches: u64,
    resize_calls: usize,
    state_calls: usize,
    fail_after_dispatch: bool,
    observed_window: String,
    observed_pid: u32,
    state_window: String,
}

impl ScriptedWindowBackend {
    fn new(fail_after_dispatch: bool) -> Self {
        Self {
            fixture: Fixture::default(),
            dispatches: 0,
            resize_calls: 0,
            state_calls: 0,
            fail_after_dispatch,
            observed_window: "hwnd:0x1234".into(),
            observed_pid: 7777,
            state_window: "hwnd:0x1234".into(),
        }
    }
}

impl Backend for ScriptedWindowBackend {
    fn identity(&self) -> Identity {
        self.fixture.identity()
    }
    fn capabilities(&self) -> Value {
        self.fixture.capabilities()
    }
    fn observe(&mut self) -> Result<Scene> {
        let mut s = self.fixture.observe()?;
        if let Some(b) = s.binding.as_mut() {
            b.scope.window = self.observed_window.clone();
            b.scope.pid = self.observed_pid;
        }
        Ok(s)
    }
    fn act(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
        value: Option<&str>,
    ) -> Result<Option<bool>> {
        self.fixture.act(expected, target, intent, value)
    }
    fn inspect(&mut self, scope: &Scope, predicate: &Predicate, expected: &str) -> Result<Oracle> {
        self.fixture.inspect(scope, predicate, expected)
    }
    fn input_dispatch_count(&self) -> Option<u64> {
        Some(self.dispatches)
    }
    fn resize_window(&mut self, size: WindowSize) -> Result<Value> {
        self.resize_calls += 1;
        self.dispatches += 1;
        if self.fail_after_dispatch {
            return Err(fault(
                "window_resize_failed",
                "AXSize returned error after dispatch.",
            ));
        }
        // Real macOS `resize_window_to` return shape (includes `"window"` and `"pid"`).
        Ok(json!({
            "native_api": "AXSize",
            "pid": 4242,
            "window": "cgwindow:888",
            "coordinate_space": "macos_desktop_points",
            "requested": {"width": size.width, "height": size.height},
            "observed_rectangle": [0.0, 25.0, size.width as f64, size.height as f64]
        }))
    }
    fn set_window_state(&mut self, state: WindowStateAction) -> Result<Value> {
        self.state_calls += 1;
        self.dispatches += 1;
        if self.fail_after_dispatch {
            return Err(fault(
                "window_state_failed",
                "AXMinimized returned error after dispatch.",
            ));
        }
        // Real Windows `window_ops.rs` return shape (has `"window"`, omits `"pid"`).
        Ok(json!({
            "window": self.state_window,
            "native_api": "ShowWindowAsync",
            "requested": state.as_str(),
            "dispatched": true,
            "settled": true
        }))
    }
}

#[test]
fn rejected_before_dispatch_preserves_snapshots_and_refs() {
    let dir = std::env::temp_dir().join(format!("rwi-win-geom-keep-{}", Uuid::new_v4()));
    let mut engine = Engine::new(dir.clone()).unwrap();
    engine
        .register(
            "fixture".into(),
            Box::new(CountedFixture(Fixture::default())),
        )
        .unwrap();
    let scene = engine.observe("fixture").unwrap();
    let resolved = engine
        .resolve("fixture", &scene.frame, Locator::Window)
        .unwrap();
    assert!(!engine.snapshots.is_empty());
    assert!(!engine.refs.is_empty());

    let lease = engine.claim("fixture", 5_000).unwrap();
    let res = engine
        .resize_window(
            "fixture",
            &lease,
            "reject-keep-cache-1",
            WindowSize {
                width: 800,
                height: 600,
            },
        )
        .unwrap();
    assert_eq!(res["receipt"]["dispatch"], "rejected_before_dispatch");
    assert!(
        engine
            .snapshots
            .iter()
            .any(|(frame, s)| frame == &scene.frame && s.target == "fixture"),
        "pre-dispatch rejection must not clear cached snapshots"
    );
    assert!(
        engine
            .refs
            .iter()
            .any(|r| r.reference == resolved.reference),
        "pre-dispatch rejection must not clear cached references"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn returned_dispatch_preserves_window_geometry_in_dedup_and_guards_window_pid_fallback() {
    let dir = std::env::temp_dir().join(format!("rwi-win-geom-ok-{}", Uuid::new_v4()));
    let mut engine = Engine::new(dir.clone()).unwrap();
    engine
        .register(
            "fixture".into(),
            Box::new(ScriptedWindowBackend::new(false)),
        )
        .unwrap();
    let scene = engine.observe("fixture").unwrap();
    let _ = engine
        .resolve("fixture", &scene.frame, Locator::Window)
        .unwrap();
    let lease = engine.claim("fixture", 5_000).unwrap();

    // 1. Real macOS return envelope with explicit `pid` + `window`.
    let first = engine
        .resize_window(
            "fixture",
            &lease,
            "resize-ok-1",
            WindowSize {
                width: 960,
                height: 640,
            },
        )
        .unwrap();
    assert_eq!(first["receipt"]["dispatch"], "returned");
    assert_eq!(first["receipt"]["scope"]["pid"], 4242);
    assert_eq!(first["receipt"]["scope"]["window"], "cgwindow:888");
    assert_eq!(first["deduplicated"], false);
    assert_eq!(first["window_geometry"]["native_api"], "AXSize");
    assert_eq!(first["window_geometry"]["requested"]["width"], 960);
    assert!(engine.snapshots.is_empty());
    assert!(engine.refs.is_empty());

    let dup = engine
        .resize_window(
            "fixture",
            &lease,
            "resize-ok-1",
            WindowSize {
                width: 960,
                height: 640,
            },
        )
        .unwrap();
    assert_eq!(dup["deduplicated"], true);
    assert_eq!(dup["receipt"]["deduplicated"], true);
    assert_eq!(dup["receipt"]["dispatch"], "returned");
    assert_eq!(dup["receipt"]["scope"]["pid"], 4242);
    assert_eq!(dup["receipt"]["scope"]["window"], "cgwindow:888");
    assert_eq!(
        dup["window_geometry"], first["window_geometry"],
        "deduplicated replay must preserve window_geometry detail"
    );

    // 2. Real Windows envelope (omits `pid`) with matching observed `window == "hwnd:0x1234"`:
    //    backfills exact verified `pid == 7777` and preserves it across dedup replay.
    let _scene2 = engine.observe("fixture").unwrap();
    let win_state = engine
        .window_state(
            "fixture",
            &lease,
            "win-state-fallback-1",
            WindowStateAction::Restore,
        )
        .unwrap();
    assert_eq!(win_state["receipt"]["dispatch"], "returned");
    assert_eq!(win_state["receipt"]["scope"]["window"], "hwnd:0x1234");
    assert_eq!(win_state["receipt"]["scope"]["pid"], 7777);
    let win_dup = engine
        .window_state(
            "fixture",
            &lease,
            "win-state-fallback-1",
            WindowStateAction::Restore,
        )
        .unwrap();
    assert_eq!(win_dup["deduplicated"], true);
    assert_eq!(win_dup["receipt"]["scope"]["window"], "hwnd:0x1234");
    assert_eq!(win_dup["receipt"]["scope"]["pid"], 7777);

    // 3. No cached snapshot/ref (cache was just cleared by `win-state-fallback-1`):
    //    Windows envelope without `pid` stays `pid: 0` cleanly without guessing.
    let no_cache = engine
        .window_state(
            "fixture",
            &lease,
            "win-state-no-cache-1",
            WindowStateAction::Minimize,
        )
        .unwrap();
    assert_eq!(no_cache["receipt"]["dispatch"], "returned");
    assert_eq!(no_cache["receipt"]["scope"]["window"], "hwnd:0x1234");
    assert_eq!(no_cache["receipt"]["scope"]["pid"], 0);

    // 4. Window ID mismatch (`AUDIT-20261213-026` P1-2): cached binding is `"hwnd:0xOLD"` (PID 9999)
    //    while `detail["window"]` is `"hwnd:0xNEW"` -> MUST NOT splice stale PID 9999!
    engine.release(&lease).unwrap();
    let mut mismatch_backend = ScriptedWindowBackend::new(false);
    mismatch_backend.observed_window = "hwnd:0xOLD".into();
    mismatch_backend.observed_pid = 9999;
    mismatch_backend.state_window = "hwnd:0xNEW".into();
    engine
        .register("mismatch".into(), Box::new(mismatch_backend))
        .unwrap();
    let _m_scene = engine.observe("mismatch").unwrap();
    let m_lease = engine.claim("mismatch", 5_000).unwrap();
    let mismatched = engine
        .window_state(
            "mismatch",
            &m_lease,
            "win-state-mismatch-1",
            WindowStateAction::Restore,
        )
        .unwrap();
    assert_eq!(mismatched["receipt"]["dispatch"], "returned");
    assert_eq!(mismatched["receipt"]["scope"]["window"], "hwnd:0xNEW");
    assert_eq!(
        mismatched["receipt"]["scope"]["pid"], 0,
        "must never splice a cached PID from a different window ID"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn post_dispatch_failure_records_uncertain_clears_cache_and_never_replays() {
    let dir = std::env::temp_dir().join(format!("rwi-win-geom-unc-{}", Uuid::new_v4()));
    let mut engine = Engine::new(dir.clone()).unwrap();
    engine
        .register("fixture".into(), Box::new(ScriptedWindowBackend::new(true)))
        .unwrap();
    let scene = engine.observe("fixture").unwrap();
    let _ = engine
        .resolve("fixture", &scene.frame, Locator::Window)
        .unwrap();
    let lease = engine.claim("fixture", 5_000).unwrap();

    let first = engine
        .window_state(
            "fixture",
            &lease,
            "state-unc-1",
            WindowStateAction::Maximize,
        )
        .unwrap();
    assert_eq!(first["receipt"]["dispatch"], "uncertain");
    assert_eq!(
        first["receipt"]["dispatch_error"]["code"],
        "window_state_failed"
    );
    assert!(
        engine.snapshots.is_empty() && engine.refs.is_empty(),
        "post-dispatch uncertain failure must invalidate cached snapshots and refs"
    );

    let dup = engine
        .window_state(
            "fixture",
            &lease,
            "state-unc-1",
            WindowStateAction::Maximize,
        )
        .unwrap();
    assert_eq!(dup["deduplicated"], true);
    assert_eq!(dup["receipt"]["dispatch"], "uncertain");
    assert_eq!(
        dup["receipt"]["dispatch_error"]["code"],
        "window_state_failed"
    );
    let _ = fs::remove_dir_all(&dir);
}
