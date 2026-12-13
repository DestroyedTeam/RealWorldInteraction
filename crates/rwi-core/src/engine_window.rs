//! Durable lease-scoped `Engine::resize_window` and `Engine::window_state`
//! with journaled no-replay reservations (`RWI-PROP-20261208-003`).
use super::*;
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WindowGeometryJournal {
    fingerprint: String,
    receipt: Receipt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window_geometry: Option<Value>,
}

impl Engine {
    /// Explicitly resize the bound window under an active cooperative lease.
    /// Durable request_id prevents replay; invalidates cached frames/references on desktop `key`.
    pub fn resize_window(
        &mut self,
        target: &str,
        lease: &str,
        request: &str,
        size: WindowSize,
    ) -> Result<Value> {
        size.validate()?;
        let fingerprint = digest(&serde_json::to_vec(&("resize_window", target, size)).unwrap());
        self.run_window_geometry_mutation(
            target,
            lease,
            request,
            "resize_window",
            fingerprint,
            |backend| backend.resize_window(size),
        )
    }

    /// Explicitly transition window state (`minimize`, `maximize`, `restore`) under
    /// an active cooperative lease. Works without a prior screenshot so minimized
    /// windows can be restored.
    pub fn window_state(
        &mut self,
        target: &str,
        lease: &str,
        request: &str,
        state: WindowStateAction,
    ) -> Result<Value> {
        let fingerprint = digest(&serde_json::to_vec(&("window_state", target, state)).unwrap());
        self.run_window_geometry_mutation(
            target,
            lease,
            request,
            "window_state",
            fingerprint,
            |backend| backend.set_window_state(state),
        )
    }

    fn run_window_geometry_mutation<F>(
        &mut self,
        target: &str,
        lease: &str,
        request: &str,
        op_name: &'static str,
        fingerprint: String,
        mutate: F,
    ) -> Result<Value>
    where
        F: FnOnce(&mut dyn Backend) -> Result<Value>,
    {
        if request.is_empty() || request.len() > 128 {
            return Err(fault("invalid_arguments", "Bound request_id length."));
        }
        let key = self.identity(target)?.key();
        let path = self.journal_path(&key, request);
        if path.exists() {
            let mut text = String::new();
            File::open(&path)?.take(65536).read_to_string(&mut text)?;
            let mut records = text
                .split_inclusive('\n')
                .filter(|s| s.ends_with('\n'))
                .filter_map(|s| serde_json::from_str::<WindowGeometryJournal>(s).ok());
            let first = records.next().ok_or_else(|| {
                fault(
                    "uncertain_journal",
                    "Interrupted reservation exists; do not replay.",
                )
            })?;
            if first.fingerprint != fingerprint {
                return Err(fault(
                    "idempotency_conflict",
                    "Do not reuse request_id for another window operation.",
                ));
            }
            let last = records.next_back().unwrap_or(first);
            let mut receipt = last.receipt;
            receipt.deduplicated = true;
            return Ok(match last.window_geometry {
                Some(value) => {
                    json!({"receipt": receipt, "deduplicated": true, "window_geometry": value})
                }
                None => json!({"receipt": receipt, "deduplicated": true}),
            });
        }
        operation::checkpoint("before_revalidation")?;
        let book = self.leases.shared();
        let held = book
            .lock()
            .map_err(|_| fault("lease_error", "Restart observation session."))?;
        held.check(lease, target, &key)?;
        operation::checkpoint("before_durable_reservation")?;
        let mut receipt = Receipt {
            request_id: request.into(),
            frame: op_name.into(),
            scope: Scope {
                window: target.into(),
                pid: 0,
                element: None,
            },
            dispatch: "uncertain".into(),
            dispatch_error: None,
            system_accepted: None,
            text_effect: None,
            pointer_dispatch: None,
            keyboard_dispatch: None,
            goal_verified: false,
            replay: "forbidden".into(),
            deduplicated: false,
        };
        let cached_scope = self
            .snapshots
            .iter()
            .rev()
            .find_map(|(_, s)| {
                (s.target == target)
                    .then_some(s.scene.binding.as_ref().map(|b| b.scope.clone()))
                    .flatten()
            })
            .or_else(|| {
                self.refs
                    .iter()
                    .rev()
                    .find(|r| r.target == target)
                    .map(|r| r.scope.clone())
            });
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let write = |f: &mut File, r: &Receipt, detail: Option<&Value>| -> Result<()> {
            let data = serde_json::to_vec(&WindowGeometryJournal {
                fingerprint: fingerprint.clone(),
                receipt: r.clone(),
                window_geometry: detail.cloned(),
            })
            .unwrap();
            f.write_all(&data)?;
            f.write_all(b"\n")?;
            f.sync_all()?;
            Ok(())
        };
        write(&mut file, &receipt, None)?;
        #[cfg(unix)]
        File::open(path.parent().unwrap())?.sync_all()?;
        let mut detail = None;
        let dispatch_before = self.backend(target)?.input_dispatch_count();
        match operation::with_dispatch_deadline(held.deadline(lease, target, &key)?, || {
            let backend = self.backend(target)?;
            mutate(backend.as_mut())
        }) {
            Ok(value) => {
                receipt.dispatch = "returned".into();
                if let Some(pid) = value
                    .get("pid")
                    .and_then(Value::as_u64)
                    .and_then(|p| u32::try_from(p).ok())
                    .filter(|p| *p > 0)
                    .or_else(|| cached_scope.as_ref().map(|s| s.pid).filter(|p| *p > 0))
                {
                    receipt.scope.pid = pid;
                }
                if let Some(win) = value
                    .get("window")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        cached_scope
                            .as_ref()
                            .map(|s| s.window.as_str())
                            .filter(|s| !s.is_empty())
                    })
                {
                    receipt.scope.window = win.to_owned();
                }
                detail = Some(value);
            }
            Err(error) => {
                let dispatch_after = self.backend(target)?.input_dispatch_count();
                record_dispatch_failure(&mut receipt, error, dispatch_before, dispatch_after);
            }
        }
        write(&mut file, &receipt, detail.as_ref())?;
        drop(held);
        if receipt.dispatch != "rejected_before_dispatch" {
            let aliases = self
                .targets
                .iter()
                .filter(|(_, t)| t.identity.key() == key)
                .map(|(n, _)| n.clone())
                .collect::<Vec<_>>();
            self.snapshots.retain(|(_, s)| !aliases.contains(&s.target));
            self.refs.retain(|r| !aliases.contains(&r.target));
        }
        Ok(match detail {
            Some(value) => {
                json!({"receipt": receipt, "deduplicated": false, "window_geometry": value})
            }
            None => json!({"receipt": receipt, "deduplicated": false}),
        })
    }
}

#[cfg(test)]
mod tests {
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
        fn inspect(
            &mut self,
            scope: &Scope,
            predicate: &Predicate,
            expected: &str,
        ) -> Result<Oracle> {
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

        // Same request_id + same payload deduplicates without re-dispatch.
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

        // Same request_id + different payload fails closed with idempotency_conflict.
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

        // Window state also fails closed cleanly on unsupported backends.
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
    }

    impl ScriptedWindowBackend {
        fn new(fail_after_dispatch: bool) -> Self {
            Self {
                fixture: Fixture::default(),
                dispatches: 0,
                resize_calls: 0,
                state_calls: 0,
                fail_after_dispatch,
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
            self.fixture.observe()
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
        fn inspect(
            &mut self,
            scope: &Scope,
            predicate: &Predicate,
            expected: &str,
        ) -> Result<Oracle> {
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
            // Mirrors real Windows `window_ops.rs` return shape (has `"window"`, no `"pid"`).
            Ok(json!({
                "window": "hwnd:0x1234",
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
    fn returned_dispatch_preserves_window_geometry_in_dedup_and_clears_cache() {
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
        // Real Windows envelope (no `"pid"` field) backfills `receipt.scope.pid` from
        // the cached verified observation binding after re-observe.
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
        assert!(
            win_state["receipt"]["scope"]["pid"].as_u64().unwrap_or(0) > 0,
            "missing detail.pid must backfill from verified observation binding"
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
}
