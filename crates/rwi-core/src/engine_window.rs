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
                let detail_window = value
                    .get("window")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                if let Some(pid) = value
                    .get("pid")
                    .and_then(Value::as_u64)
                    .and_then(|p| u32::try_from(p).ok())
                    .filter(|p| *p > 0)
                    .or_else(|| {
                        cached_scope
                            .as_ref()
                            .filter(|s| detail_window.is_none_or(|w| w == s.window))
                            .map(|s| s.pid)
                            .filter(|p| *p > 0)
                    })
                {
                    receipt.scope.pid = pid;
                }
                if let Some(win) = detail_window.or_else(|| {
                    cached_scope
                        .as_ref()
                        .map(|s| s.window.as_str())
                        .filter(|s| !s.is_empty())
                }) {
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
#[path = "engine_window_tests.rs"]
mod tests;
