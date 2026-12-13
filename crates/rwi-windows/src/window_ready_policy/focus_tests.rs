use super::*;
use rwi_core::ForegroundState;
use std::cell::Cell;
use std::time::Duration;

fn fg(hwnd: &str, pid: u32) -> ForegroundState {
    ForegroundState {
        pid,
        window: hwnd.into(),
        process_start: format!("{pid}:100"),
        native_epoch: "a".repeat(64),
    }
}

#[test]
fn poll_focus_window_settle_handles_lock_rejection_slow_probes_and_observation() {
    let before = fg("hwnd:100", 10);
    let target = fg("hwnd:200", 20);

    // 1. Windows foreground lock rejected (set_ok=false) accounts for monotonic elapsed time
    //    (including slow probes) and returns explicit non-converged state with zero held input.
    let clock = Cell::new(Duration::ZERO);
    let sleeps = Cell::new(0usize);
    let outcome = poll_focus_window_settle(
        &before,
        Duration::from_millis(FOCUS_SETTLE_REJECTED_MS),
        Duration::from_millis(FOCUS_SETTLE_POLL_MS),
        || clock.get(),
        || Ok(()),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || {
            // Each slow probe consumes 120ms of wall time.
            clock.set(clock.get() + Duration::from_millis(120));
            Ok(before.clone())
        },
        |f| f == &target,
        |d| {
            sleeps.set(sleeps.get() + 1);
            clock.set(clock.get() + d);
        },
    )
    .unwrap();
    assert_eq!(outcome.status, FocusSettleStatus::TimedOut);
    assert_eq!(
        sleeps.get(),
        1,
        "must stop once monotonic elapsed (120+10+120 == 250ms) reaches max_wait without an extra sleep"
    );
    assert_eq!(clock.get(), Duration::from_millis(FOCUS_SETTLE_REJECTED_MS));
    let activation = build_focus_window_activation(&before, outcome, false, true, "win32_route");
    assert_eq!(activation["state"], "foreground_lock_rejected");
    assert_eq!(activation["settled"], false);
    assert_eq!(activation["foreground_observed"], false);
    assert_eq!(activation["input_sent"], false);
    assert_eq!(activation["held_input_resources"], false);
    assert_eq!(activation["set_foreground_returned"], false);
    assert_eq!(activation["foreground_lock_attached"], true);
    assert_eq!(activation["native_requests"], 1);
    assert_eq!(activation["goal_verified"], false);

    // 2. A slow probe that observes target ONLY AFTER max_wait expired must not claim Observed.
    let late_clock = Cell::new(Duration::ZERO);
    let late = poll_focus_window_settle(
        &before,
        Duration::from_millis(100),
        Duration::from_millis(10),
        || late_clock.get(),
        || Ok(()),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || {
            late_clock.set(Duration::from_millis(125));
            Ok(target.clone())
        },
        |f| f == &target,
        |_| panic!("late probe must terminate immediately without sleeping"),
    )
    .unwrap();
    assert_eq!(late.status, FocusSettleStatus::TimedOut);
    assert_eq!(late.last_foreground.as_ref(), Some(&target));

    // 2b. When a sleep itself reaches max_wait (e.g. OS timer oversleep), no extra post-deadline
    //     probe cycle is executed.
    let oversleep_clock = Cell::new(Duration::ZERO);
    let oversleep_samples = Cell::new(0usize);
    let overslept = poll_focus_window_settle(
        &before,
        Duration::from_millis(25),
        Duration::from_millis(10),
        || oversleep_clock.get(),
        || Ok(()),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || {
            oversleep_samples.set(oversleep_samples.get() + 1);
            oversleep_clock.set(oversleep_clock.get() + Duration::from_millis(10));
            Ok(before.clone())
        },
        |f| f == &target,
        |_| {
            // Simulate sleep overshooting past max_wait.
            oversleep_clock.set(Duration::from_millis(30));
        },
    )
    .unwrap();
    assert_eq!(overslept.status, FocusSettleStatus::TimedOut);
    assert_eq!(
        oversleep_samples.get(),
        1,
        "must not start a second probe cycle once sleep reached max_wait"
    );

    // 3. Target observed within max_wait converges cleanly.
    let polls = Cell::new(0usize);
    let ok_clock = Cell::new(Duration::ZERO);
    let observed = poll_focus_window_settle(
        &before,
        Duration::from_millis(FOCUS_SETTLE_ACCEPTED_MS),
        Duration::from_millis(FOCUS_SETTLE_POLL_MS),
        || ok_clock.get(),
        || Ok(()),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || {
            let n = polls.get();
            polls.set(n + 1);
            Ok(if n == 0 {
                before.clone()
            } else {
                target.clone()
            })
        },
        |f| f == &target,
        |d| ok_clock.set(ok_clock.get() + d),
    )
    .unwrap();
    assert_eq!(observed.status, FocusSettleStatus::Observed);
    let ok_act = build_focus_window_activation(&before, observed, true, false, "win32_route");
    assert_eq!(ok_act["state"], "foreground_observed");
    assert_eq!(ok_act["settled"], true);
    assert_eq!(ok_act["foreground_observed"], true);
    assert_eq!(ok_act["foreground"]["window"], "hwnd:200");
}

#[test]
fn poll_focus_window_settle_discriminates_checkpoint_order_budget_faults_and_session_mismatch() {
    let before = fg("hwnd:100", 10);
    let target = fg("hwnd:200", 20);
    let other = fg("hwnd:300", 30);

    // 1. Checkpoint MUST run before session_ok (session_ok panics if reached first).
    let stopped = poll_focus_window_settle(
        &before,
        Duration::from_millis(FOCUS_SETTLE_ACCEPTED_MS),
        Duration::from_millis(FOCUS_SETTLE_POLL_MS),
        || Duration::ZERO,
        || panic!("session_ok must not run when checkpoint_step already failed"),
        |_| Err(fault("operation_deadline", "lease expired")),
        || Ok(Duration::ZERO),
        || Ok(()),
        || Ok(before.clone()),
        |f| f == &target,
        |_| panic!("must not sleep once checkpoint stopped"),
    )
    .unwrap();
    assert_eq!(stopped.status, FocusSettleStatus::BudgetStopped);
    let stopped_act = build_focus_window_activation(&before, stopped, true, false, "win32_route");
    assert_eq!(stopped_act["state"], "foreground_observation_timeout");
    assert_eq!(stopped_act["poll_stopped_by_budget"], true);
    assert_eq!(stopped_act["settled"], false);

    // 2. Budget/cancel faults inside session_ok, physical_input_clear, and sample_foreground
    //    all map to BudgetStopped (never YieldedUserActive or fencing Err).
    let identity_deadline = poll_focus_window_settle(
        &before,
        Duration::from_millis(100),
        Duration::from_millis(10),
        || Duration::ZERO,
        || Err(fault("lease_expired_during_dispatch", "lease expired")),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || Ok(before.clone()),
        |f| f == &target,
        |_| panic!("must stop immediately on identity budget expiry"),
    )
    .unwrap();
    assert_eq!(identity_deadline.status, FocusSettleStatus::BudgetStopped);

    let input_deadline = poll_focus_window_settle(
        &before,
        Duration::from_millis(100),
        Duration::from_millis(10),
        || Duration::ZERO,
        || Ok(()),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Err(fault("operation_deadline", "deadline in input probe")),
        || Ok(before.clone()),
        |f| f == &target,
        |_| panic!("must stop immediately on input-probe budget expiry"),
    )
    .unwrap();
    assert_eq!(input_deadline.status, FocusSettleStatus::BudgetStopped);

    let sample_cancelled = poll_focus_window_settle(
        &before,
        Duration::from_millis(100),
        Duration::from_millis(10),
        || Duration::ZERO,
        || Ok(()),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || Err(fault("operation_cancelled", "cancelled in fg sample")),
        |f| f == &target,
        |_| panic!("must stop immediately on sample cancellation"),
    )
    .unwrap();
    assert_eq!(sample_cancelled.status, FocusSettleStatus::BudgetStopped);

    // 3. Another foreground window or actual user input yields cleanly without throwing.
    let changed = poll_focus_window_settle(
        &before,
        Duration::from_millis(100),
        Duration::from_millis(10),
        || Duration::ZERO,
        || Ok(()),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || Ok(other.clone()),
        |f| f == &target,
        |_| panic!("must stop immediately on foreign foreground"),
    )
    .unwrap();
    assert_eq!(changed.status, FocusSettleStatus::Changed);
    assert_eq!(
        build_focus_window_activation(&before, changed, true, false, "win32_route")["state"],
        "foreground_changed_after_request"
    );

    let yielded = poll_focus_window_settle(
        &before,
        Duration::from_millis(100),
        Duration::from_millis(10),
        || Duration::ZERO,
        || Ok(()),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Err(fault("user_active", "user moved mouse")),
        || Ok(before.clone()),
        |f| f == &target,
        |_| panic!("must stop immediately on user_active"),
    )
    .unwrap();
    assert_eq!(yielded.status, FocusSettleStatus::YieldedUserActive);
    assert_eq!(
        build_focus_window_activation(&before, yielded, false, false, "win32_route")["state"],
        "foreground_yielded_user_active"
    );

    // 4. Real desktop/session change STILL fails closed with Err(session_mismatch).
    let mismatch = poll_focus_window_settle(
        &before,
        Duration::from_millis(100),
        Duration::from_millis(10),
        || Duration::ZERO,
        || Err(fault("session_mismatch", "desktop switched")),
        |_| Ok(()),
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || Ok(before.clone()),
        |f| f == &target,
        |_| panic!("must fail immediately on session_mismatch"),
    )
    .unwrap_err();
    assert_eq!(mismatch.code, "session_mismatch");
}

#[test]
fn poll_focus_window_settle_rejects_observed_when_cancelled_or_lease_expired_during_sample() {
    let before = fg("hwnd:100", 10);
    let target = fg("hwnd:200", 20);

    // 1. Cancellation raised while `sample_foreground` reads metadata must NEVER return Observed.
    let cancelled = Cell::new(false);
    let cancel_out = poll_focus_window_settle(
        &before,
        Duration::from_millis(FOCUS_SETTLE_ACCEPTED_MS),
        Duration::from_millis(FOCUS_SETTLE_POLL_MS),
        || Duration::from_millis(10),
        || Ok(()),
        |_| {
            if cancelled.get() {
                Err(fault("operation_cancelled", "cancelled during sample"))
            } else {
                Ok(())
            }
        },
        || Ok(Duration::from_secs(5)),
        || Ok(()),
        || {
            cancelled.set(true);
            Ok(target.clone())
        },
        |f| f == &target,
        |_| panic!("must not sleep after post-sample cancel stop"),
    )
    .unwrap();
    assert_eq!(cancel_out.status, FocusSettleStatus::BudgetStopped);
    let cancel_act = build_focus_window_activation(&before, cancel_out, true, false, "win32_route");
    assert_eq!(cancel_act["settled"], false);
    assert_eq!(cancel_act["foreground_observed"], false);
    assert_eq!(cancel_act["poll_stopped_by_budget"], true);

    // 2. Lease budget hitting zero during `sample_foreground` must NEVER return Observed.
    let budget = Cell::new(Duration::from_secs(5));
    let zero_budget_out = poll_focus_window_settle(
        &before,
        Duration::from_millis(FOCUS_SETTLE_ACCEPTED_MS),
        Duration::from_millis(FOCUS_SETTLE_POLL_MS),
        || Duration::from_millis(10),
        || Ok(()),
        |_| Ok(()),
        || Ok(budget.get()),
        || Ok(()),
        || {
            budget.set(Duration::ZERO);
            Ok(target.clone())
        },
        |f| f == &target,
        |_| panic!("must not sleep after zero-budget stop"),
    )
    .unwrap();
    assert_eq!(zero_budget_out.status, FocusSettleStatus::BudgetStopped);
    let zero_act =
        build_focus_window_activation(&before, zero_budget_out, true, false, "win32_route");
    assert_eq!(zero_act["settled"], false);
    assert_eq!(zero_act["poll_stopped_by_budget"], true);

    // 3. `dispatch_budget()` transitioning to `lease_expired_during_dispatch` during `sample_foreground`.
    let expired = Cell::new(false);
    let expired_out = poll_focus_window_settle(
        &before,
        Duration::from_millis(FOCUS_SETTLE_ACCEPTED_MS),
        Duration::from_millis(FOCUS_SETTLE_POLL_MS),
        || Duration::from_millis(10),
        || Ok(()),
        |_| Ok(()),
        || {
            if expired.get() {
                Err(fault("lease_expired_during_dispatch", "lease expired"))
            } else {
                Ok(Duration::from_secs(5))
            }
        },
        || Ok(()),
        || {
            expired.set(true);
            Ok(target.clone())
        },
        |f| f == &target,
        |_| panic!("must not sleep after lease expiry"),
    )
    .unwrap();
    assert_eq!(expired_out.status, FocusSettleStatus::BudgetStopped);
}

#[test]
fn require_focus_cleanup_released_fails_closed_with_accurate_attribution() {
    assert!(require_focus_cleanup_released(false, false, true, true).is_ok());

    let audit = rwi_core::operation::CleanupAudit::begin();
    assert!(!audit.uncertain());
    rwi_core::operation::resource_release_uncertain();
    assert!(audit.uncertain());

    // 1. Actual AttachThreadInput detach failure -> `foreground_detach_uncertain`.
    let detach_err =
        require_focus_cleanup_released(true, audit.uncertain(), true, true).unwrap_err();
    assert_eq!(detach_err.code, "foreground_detach_uncertain");
    let diag = detach_err.diagnostic.expect("detach diagnostic");
    assert_eq!(diag["detach_failed"], true);
    assert_eq!(diag["held_input_resources"], true);
    assert_eq!(diag["replay_allowed"], false);
    assert_eq!(diag["foreground_lock_attached"], true);
    assert_eq!(diag["set_foreground_returned"], true);
    assert_eq!(diag["native_requests"], 1);

    // 2. Unrelated prior/other cleanup uncertainty without attach detach failure ->
    //    still fails closed (`resource_release_uncertain`), never misattributed as AttachThreadInput failure.
    let prior_err =
        require_focus_cleanup_released(false, audit.uncertain(), true, false).unwrap_err();
    assert_eq!(prior_err.code, "resource_release_uncertain");
    let prior_diag = prior_err.diagnostic.expect("prior diagnostic");
    assert_eq!(prior_diag["detach_failed"], false);
    assert_eq!(prior_diag["foreground_lock_attached"], false);
    assert_eq!(prior_diag["held_input_resources"], true);
    assert_eq!(prior_diag["replay_allowed"], false);
}
