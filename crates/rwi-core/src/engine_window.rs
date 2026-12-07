//! Durable lease-scoped `Engine::resize_window` and `Engine::window_state`
//! with journaled no-replay reservations (`RWI-PROP-20261208-003`).
use super::*;
use serde_json::{Value, json};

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
                .filter_map(|s| serde_json::from_str::<Journal>(s).ok());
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
            let mut receipt = records.next_back().unwrap_or(first).receipt;
            receipt.deduplicated = true;
            return Ok(json!({"receipt": receipt, "deduplicated": true}));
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
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let write = |f: &mut File, r: &Receipt| -> Result<()> {
            let data = serde_json::to_vec(&Journal {
                fingerprint: fingerprint.clone(),
                receipt: r.clone(),
            })
            .unwrap();
            f.write_all(&data)?;
            f.write_all(b"\n")?;
            f.sync_all()?;
            Ok(())
        };
        write(&mut file, &receipt)?;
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
                detail = Some(value);
            }
            Err(error) => {
                let dispatch_after = self.backend(target)?.input_dispatch_count();
                record_dispatch_failure(&mut receipt, error, dispatch_before, dispatch_after);
            }
        }
        write(&mut file, &receipt)?;
        drop(held);
        let aliases = self
            .targets
            .iter()
            .filter(|(_, t)| t.identity.key() == key)
            .map(|(n, _)| n.clone())
            .collect::<Vec<_>>();
        self.snapshots.retain(|(_, s)| !aliases.contains(&s.target));
        self.refs.retain(|r| !aliases.contains(&r.target));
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
}
