//! Cold-activation settle loop and materialized-children checks for `chromium_ax`.
use super::*;

#[derive(Debug, Clone, Copy)]
pub(super) struct ColdSettleConfig {
    pub(super) max_wait: Duration,
    pub(super) content_wait: Duration,
    pub(super) poll_step: Duration,
}

pub(super) fn fast_path_is_fully_ready(readback_ok: bool, materialized: bool) -> bool {
    readback_ok && materialized
}

/// Pure bounded cold-activation settle loop (`RWI-TICKET-20261214-002` BUG-A2-1,
/// `AUDIT-20261214-001` P2-2, `AUDIT-20261214-003` P2-R1): checks cancellation/budget
/// BEFORE the first probe, IMMEDIATELY AFTER `read_materialized()`, and IMMEDIATELY
/// AFTER every sleep; clamps sleep duration to remaining wait and cooperative
/// `dispatch_budget`; propagates `Err` on cancellation/expiry so the caller never
/// consumes activation attempts or sets `cold_activated_at`.
pub(super) fn settle_cold_activation(
    cfg: ColdSettleConfig,
    mut elapsed_fn: impl FnMut() -> Duration,
    mut sleep_fn: impl FnMut(Duration),
    mut budget_fn: impl FnMut() -> rwi_core::Result<Option<Duration>>,
    mut read_verified: impl FnMut() -> bool,
    mut read_materialized: impl FnMut() -> bool,
) -> rwi_core::Result<(bool, bool)> {
    budget_fn()?;
    let mut verified = read_verified();
    let mut materialized = false;
    loop {
        let mut elapsed = elapsed_fn();
        let mut remaining_max = cfg.max_wait.saturating_sub(elapsed);
        if remaining_max.is_zero() {
            break;
        }
        let mut budget = budget_fn()?;
        if verified {
            materialized = read_materialized();
            // Re-sample cancellation/budget and elapsed immediately after the AX probe (`P2-R1`).
            budget = budget_fn()?;
            elapsed = elapsed_fn();
            remaining_max = cfg.max_wait.saturating_sub(elapsed);
            if materialized || elapsed >= cfg.content_wait || remaining_max.is_zero() {
                break;
            }
        }
        let target_remaining = if verified {
            cfg.content_wait.saturating_sub(elapsed).min(remaining_max)
        } else {
            remaining_max
        };
        let sleep_dur = match budget {
            Some(rem) => cfg.poll_step.min(target_remaining).min(rem),
            None => cfg.poll_step.min(target_remaining),
        };
        if sleep_dur.is_zero() {
            break;
        }
        sleep_fn(sleep_dur);
        budget_fn()?;
        verified = read_verified();
    }
    Ok((verified, materialized))
}

/// Commit activation cache entry ONLY if cancellation/lease budget is still healthy
/// (`AUDIT-20261214-003` P2-R1): prevents a cancelled call from consuming
/// `MAX_ACTIVATION_ATTEMPTS` or arming `cold_activated_at`.
pub(super) fn commit_activation_if_live(
    pid: u32,
    process: &str,
    verified: bool,
    cold_at: Option<Instant>,
    budget_fn: impl FnOnce() -> rwi_core::Result<Option<Duration>>,
) -> bool {
    if budget_fn().is_err() {
        return false;
    }
    record_activation_result(pid, process, verified, cold_at);
    true
}

/// Return `true` iff the window's direct AX children represent materialized app/DOM
/// content rather than ONLY the 3 AppKit window chrome traffic-light buttons
/// (`AXCloseButton`, `AXMinimizeButton`, `AXFullScreenButton`/`AXZoomButton`).
pub(super) fn window_children_materialized(child_roles: &[Option<&str>]) -> bool {
    child_roles.len() > 3
        || child_roles.iter().any(|role| {
            matches!(
                role.as_deref(),
                Some(
                    "AXWebArea"
                        | "AXScrollArea"
                        | "AXGroup"
                        | "AXSplitGroup"
                        | "AXTabGroup"
                        | "AXToolbar"
                        | "AXOutline"
                        | "AXTable"
                        | "AXList"
                )
            )
        })
}

pub(super) fn window_has_materialized_children(
    application: &Cf,
    target_window: u32,
    deadline: Instant,
) -> bool {
    if Instant::now() >= deadline {
        return false;
    }
    let Some(windows) = application
        .attr("AXWindows")
        .ok()
        .and_then(|v| unsafe { ffi::array(v.0, 16) }.ok())
    else {
        return false;
    };
    let check_window = |w: &Cf| -> bool {
        if Instant::now() >= deadline {
            return false;
        }
        w.children()
            .map(|children| {
                let mut roles = Vec::new();
                for child in children.iter().take(6) {
                    if Instant::now() >= deadline {
                        return false;
                    }
                    roles.push(child.attr("AXRole").ok().and_then(|r| r.string().ok()));
                }
                let role_refs: Vec<Option<&str>> = roles.iter().map(|r| r.as_deref()).collect();
                window_children_materialized(&role_refs)
            })
            .unwrap_or(false)
    };
    for w in &windows {
        if Instant::now() >= deadline {
            return false;
        }
        if ffi::window_number_for_ax_element(w) == Some(target_window) {
            return check_window(w);
        }
    }
    // Never short-circuit on an arbitrary unmatched window when target_window is absent or unreadable.
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn cancellation_and_lease_expiry_inside_read_materialized_abort_without_committing_cache() {
        let cfg = ColdSettleConfig {
            max_wait: Duration::from_millis(2800),
            content_wait: Duration::from_millis(2500),
            poll_step: Duration::from_millis(50),
        };
        // 1. Cancellation triggers DURING read_materialized (even when it returns true):
        //    must return Err instead of Ok((true, true)).
        let cancelled = Cell::new(false);
        let err = settle_cold_activation(
            cfg,
            || Duration::from_millis(10),
            |_| panic!("must not sleep after cancellation in probe"),
            || {
                if cancelled.get() {
                    Err(rwi_core::fault("operation_cancelled", "cancelled"))
                } else {
                    Ok(None)
                }
            },
            || true,
            || {
                cancelled.set(true);
                true
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "operation_cancelled");

        // 2. Lease expires DURING read_materialized (returns false): must return Err with 0 sleeps.
        let elapsed_ms = Cell::new(10u64);
        let sleeps = Cell::new(0usize);
        let err = settle_cold_activation(
            cfg,
            || Duration::from_millis(elapsed_ms.get()),
            |_| sleeps.set(sleeps.get() + 1),
            || {
                if elapsed_ms.get() >= 100 {
                    Err(rwi_core::fault("lease_expired_during_dispatch", "expired"))
                } else {
                    Ok(Some(Duration::from_millis(100 - elapsed_ms.get())))
                }
            },
            || true,
            || {
                elapsed_ms.set(120);
                false
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "lease_expired_during_dispatch");
        assert_eq!(sleeps.get(), 0);

        // 3. commit_activation_if_live skips record_activation_result when cancelled,
        //    preserving fresh attempts and cold_activated_at == None.
        let pid = 999_777;
        let proc = "999777:42:1";
        assert!(!commit_activation_if_live(
            pid,
            proc,
            true,
            Some(Instant::now()),
            || Err(rwi_core::fault("operation_cancelled", "cancelled")),
        ));
        assert!(should_attempt_activation(pid, proc));
        assert!(cold_activated_at_for(pid, proc).is_none());
    }
}
