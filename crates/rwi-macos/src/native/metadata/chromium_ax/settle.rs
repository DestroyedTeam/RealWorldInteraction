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
/// `AUDIT-20261214-001` P2-2): checks cancellation/budget BEFORE the first probe and
/// immediately AFTER every sleep, clamps sleep duration to remaining wait and
/// cooperative `dispatch_budget`, and propagates `Err` on cancellation/expiry so the
/// caller does not consume activation attempts or set `cold_activated_at`.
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
        let elapsed = elapsed_fn();
        let remaining_max = cfg.max_wait.saturating_sub(elapsed);
        if remaining_max.is_zero() {
            break;
        }
        let budget = budget_fn()?;
        if verified {
            materialized = read_materialized();
            if materialized || elapsed >= cfg.content_wait {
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
