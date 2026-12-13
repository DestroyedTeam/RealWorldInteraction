use super::*;

fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn select_owning_display_prefers_containment_then_largest_intersection() {
    let displays = [rect(0, 0, 1920, 1080), rect(1920, 0, 2560, 1440)];
    assert_eq!(
        select_owning_display(&displays, rect(2100, 100, 800, 600)),
        Some(1)
    );
    assert_eq!(
        select_owning_display(&displays, rect(-50, 800, 600, 400)),
        Some(0)
    );
    assert_eq!(
        select_owning_display(&displays, rect(1700, 100, 800, 600)),
        Some(1)
    );
    assert_eq!(
        select_owning_display(&displays, rect(-2000, -2000, 400, 300)),
        None
    );
}

#[test]
fn validate_resize_bounds_enforces_shared_limits_and_work_area() {
    let work = rect(0, 0, 1920, 1032);
    let mon = rect(0, 0, 1920, 1080);

    assert!(
        validate_resize_within_bounds(
            WindowSize {
                width: 64,
                height: 64
            },
            work,
            mon
        )
        .is_ok()
    );
    assert!(
        validate_resize_within_bounds(
            WindowSize {
                width: 1920,
                height: 1032
            },
            work,
            mon
        )
        .is_ok()
    );
    assert_eq!(
        validate_resize_within_bounds(
            WindowSize {
                width: 63,
                height: 400
            },
            work,
            mon
        )
        .unwrap_err()
        .code,
        "invalid_window_size"
    );
    assert_eq!(
        validate_resize_within_bounds(
            WindowSize {
                width: 800,
                height: 16_385
            },
            work,
            mon
        )
        .unwrap_err()
        .code,
        "invalid_window_size"
    );
    assert_eq!(
        validate_resize_within_bounds(
            WindowSize {
                width: 1200,
                height: 1050
            },
            work,
            mon
        )
        .unwrap_err()
        .code,
        "resize_exceeds_display"
    );
    assert!(
        validate_resize_within_bounds(
            WindowSize {
                width: 1200,
                height: 1050
            },
            rect(0, 0, 0, 0),
            mon
        )
        .is_ok()
    );
    assert_eq!(
        validate_resize_within_bounds(
            WindowSize {
                width: 800,
                height: 600
            },
            rect(0, 0, 0, 0),
            rect(0, 0, 0, 0)
        )
        .unwrap_err()
        .code,
        "display_not_found"
    );
}

#[test]
fn validate_resize_window_state_rejects_hidden_minimized_cloaked_and_maximized() {
    assert!(validate_resize_window_state(true, Some(false), false, false).is_ok());
    assert_eq!(
        validate_resize_window_state(false, Some(false), false, false)
            .unwrap_err()
            .code,
        "window_not_visible"
    );
    assert_eq!(
        validate_resize_window_state(true, Some(true), false, false)
            .unwrap_err()
            .code,
        "window_not_visible"
    );
    assert_eq!(
        validate_resize_window_state(true, None, false, false)
            .unwrap_err()
            .code,
        "window_not_visible"
    );
    assert_eq!(
        validate_resize_window_state(true, Some(false), true, false)
            .unwrap_err()
            .code,
        "window_not_visible"
    );
    assert_eq!(
        validate_resize_window_state(true, Some(false), false, true)
            .unwrap_err()
            .code,
        "window_maximized"
    );
}

#[test]
fn resize_transition_settled_handles_async_pending_exact_clamped_and_noop() {
    let before = rect(20, 20, 1800, 1280);
    let req = WindowSize {
        width: 1280,
        height: 840,
    };
    // Missing after or unchanged before async SWP_ASYNCWINDOWPOS runs -> not settled yet.
    assert!(!resize_transition_settled(before, None, req));
    assert!(!resize_transition_settled(before, Some(before), req));
    // Exact target size reached -> settled.
    assert!(resize_transition_settled(
        before,
        Some(rect(20, 20, 1280, 840)),
        req
    ));
    // Clamped app updates size to a different geometry -> settled without stalling full timeout.
    assert!(resize_transition_settled(
        before,
        Some(rect(20, 20, 1300, 860)),
        req
    ));
    // No-op resize requesting exact current dimensions settles immediately.
    assert!(resize_transition_settled(
        before,
        Some(before),
        WindowSize {
            width: 1800,
            height: 1280
        }
    ));
}

#[test]
fn move_transition_settled_handles_async_pending_exact_clamped_and_noop() {
    let before = rect(20, 20, 800, 600);
    let target = [-1360, 240];
    // Missing after or unchanged before async SWP_ASYNCWINDOWPOS runs -> not settled yet.
    assert!(!move_transition_settled(before, None, target));
    assert!(!move_transition_settled(before, Some(before), target));
    // Exact target origin reached -> settled.
    assert!(move_transition_settled(
        before,
        Some(rect(-1360, 240, 800, 600)),
        target
    ));
    // App clamped origin to a different coordinate -> settled without stalling full timeout.
    assert!(move_transition_settled(
        before,
        Some(rect(-1352, 240, 800, 600)),
        target
    ));
    // No-op move requesting exact current origin settles immediately.
    assert!(move_transition_settled(before, Some(before), [20, 20]));
}

#[test]
fn poll_move_settle_never_fails_on_budget_expiry_and_computes_settled_from_final_after() {
    use std::time::Duration;

    let before = rect(20, 20, 800, 600);
    let target = [-1360, 240];
    let target_rect = rect(-1360, 240, 800, 600);

    // 1) Expired dispatch_budget after SetWindowPos exits cleanly with settled=false (no Err/fence).
    let (settled, after) = poll_move_settle(
        before,
        target,
        Duration::from_millis(600),
        Duration::from_millis(20),
        || Err(fault("lease_expired_during_dispatch", "expired")),
        |_| Ok(()),
        || Some((before, "unchanged")),
        |_| unreachable!("zero budget must not sleep"),
    );
    assert!(!settled);
    assert_eq!(after, Some((before, "unchanged")));

    // 2) Cancellation mid-settle exits cleanly with settled=false (never returns Err).
    let (settled_cancel, after_cancel) = poll_move_settle(
        before,
        target,
        Duration::from_millis(600),
        Duration::from_millis(20),
        || Ok(Duration::from_millis(200)),
        |_| Err(fault("operation_cancelled", "cancelled")),
        || None::<(Rect, ())>,
        |_| unreachable!("cancelled checkpoint must not sleep"),
    );
    assert!(!settled_cancel);
    assert!(after_cancel.is_none());

    // 3) Mid-poll moves to target, then window disappears before final read -> settled MUST be false!
    let mut calls = 0usize;
    let (settled_gone, after_gone) = poll_move_settle(
        before,
        target,
        Duration::from_millis(600),
        Duration::from_millis(20),
        || Ok(Duration::from_millis(500)),
        |_| Ok(()),
        || {
            calls += 1;
            if calls == 1 {
                Some((target_rect, "mid"))
            } else {
                None
            }
        },
        |_| {},
    );
    assert!(!settled_gone);
    assert!(after_gone.is_none());

    // 4) Mid-poll moves to target, then reverts back to before -> settled MUST be false!
    let mut revert_calls = 0usize;
    let (settled_revert, after_revert) = poll_move_settle(
        before,
        target,
        Duration::from_millis(600),
        Duration::from_millis(20),
        || Ok(Duration::from_millis(500)),
        |_| Ok(()),
        || {
            revert_calls += 1;
            if revert_calls == 1 {
                Some((target_rect, "mid"))
            } else {
                Some((before, "reverted"))
            }
        },
        |_| {},
    );
    assert!(!settled_revert);
    assert_eq!(after_revert, Some((before, "reverted")));

    // 5) Final same-identity observation reaches target -> settled=true with matching after.
    let (settled_ok, after_ok) = poll_move_settle(
        before,
        target,
        Duration::from_millis(600),
        Duration::from_millis(20),
        || Ok(Duration::from_millis(500)),
        |_| Ok(()),
        || Some((target_rect, "ok")),
        |_| {},
    );
    assert!(settled_ok);
    assert_eq!(after_ok, Some((target_rect, "ok")));
}

#[test]
fn plan_window_state_and_settle_cover_all_transitions() {
    for action in [
        WindowStateAction::Minimize,
        WindowStateAction::Maximize,
        WindowStateAction::Restore,
    ] {
        assert_eq!(
            plan_window_state(action, false, Some(false), false, false)
                .unwrap_err()
                .code,
            "window_not_visible"
        );
        assert_eq!(
            plan_window_state(action, true, Some(true), false, false)
                .unwrap_err()
                .code,
            "window_not_visible"
        );
        assert_eq!(
            plan_window_state(action, true, None, true, false)
                .unwrap_err()
                .code,
            "window_not_visible"
        );
    }

    assert_eq!(
        plan_window_state(WindowStateAction::Minimize, true, Some(false), false, false).unwrap(),
        StateDisposition::Dispatch(ShowWindowAction::Minimize)
    );
    assert_eq!(
        plan_window_state(WindowStateAction::Maximize, true, Some(false), false, false).unwrap(),
        StateDisposition::Dispatch(ShowWindowAction::Maximize)
    );
    assert_eq!(
        plan_window_state(WindowStateAction::Restore, true, Some(false), false, false).unwrap(),
        StateDisposition::AlreadySatisfied("already_normal")
    );

    assert_eq!(
        plan_window_state(WindowStateAction::Restore, true, Some(false), true, false).unwrap(),
        StateDisposition::Dispatch(ShowWindowAction::Restore)
    );
    assert_eq!(
        plan_window_state(WindowStateAction::Minimize, true, Some(false), true, false).unwrap(),
        StateDisposition::AlreadySatisfied("already_minimized")
    );
    assert_eq!(
        plan_window_state(WindowStateAction::Maximize, true, Some(false), true, false)
            .unwrap_err()
            .code,
        "window_minimized"
    );

    assert_eq!(
        plan_window_state(WindowStateAction::Maximize, true, Some(false), false, true).unwrap(),
        StateDisposition::AlreadySatisfied("already_maximized")
    );
    assert_eq!(
        plan_window_state(WindowStateAction::Restore, true, Some(false), false, true).unwrap(),
        StateDisposition::Dispatch(ShowWindowAction::Restore)
    );
    assert_eq!(
        plan_window_state(WindowStateAction::Minimize, true, Some(false), false, true).unwrap(),
        StateDisposition::Dispatch(ShowWindowAction::Minimize)
    );

    let normal_rect = Some(rect(20, 20, 1280, 840));
    let max_rect = Some(rect(-8, -8, 3616, 2102));
    assert!(state_transition_settled(
        WindowStateAction::Minimize,
        true,
        false,
        normal_rect,
        normal_rect
    ));
    assert!(!state_transition_settled(
        WindowStateAction::Minimize,
        false,
        false,
        normal_rect,
        normal_rect
    ));
    assert!(!state_transition_settled(
        WindowStateAction::Maximize,
        false,
        true,
        normal_rect,
        normal_rect
    ));
    assert!(state_transition_settled(
        WindowStateAction::Maximize,
        false,
        true,
        normal_rect,
        max_rect
    ));
    assert!(!state_transition_settled(
        WindowStateAction::Maximize,
        true,
        true,
        normal_rect,
        max_rect
    ));
    assert!(!state_transition_settled(
        WindowStateAction::Restore,
        false,
        false,
        max_rect,
        max_rect
    ));
    assert!(state_transition_settled(
        WindowStateAction::Restore,
        false,
        false,
        max_rect,
        normal_rect
    ));
    assert!(!state_transition_settled(
        WindowStateAction::Restore,
        true,
        false,
        max_rect,
        normal_rect
    ));
    assert!(!state_transition_settled(
        WindowStateAction::Restore,
        false,
        true,
        max_rect,
        normal_rect
    ));
    // AUDIT-20261208-003/004 P3: missing after_rect fails closed for Maximize/Restore,
    // while Minimize still settles on authoritative IsIconic == true.
    assert!(!state_transition_settled(
        WindowStateAction::Maximize,
        false,
        true,
        normal_rect,
        None
    ));
    assert!(!state_transition_settled(
        WindowStateAction::Restore,
        false,
        false,
        max_rect,
        None
    ));
    assert!(state_transition_settled(
        WindowStateAction::Minimize,
        true,
        false,
        normal_rect,
        None
    ));
}
