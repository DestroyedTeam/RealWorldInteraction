use super::*;

#[test]
fn window_responsive_policy_rejects_hung_and_wm_null_timeout_without_queuing_input() {
    use std::time::Duration;

    const {
        assert!(WINDOW_RESPONSIVE_PROBE_TIMEOUT_MS == 150);
        assert!(WIN32_ERROR_ACCESS_DENIED == 5);
        assert!(WIN32_ERROR_TIMEOUT == 1460);
    }
    assert_eq!(
        classify_window_responsiveness(true, None, None),
        ResponsiveProbe::IsHungAppWindow
    );
    assert_eq!(
        classify_window_responsiveness(true, Some(true), None),
        ResponsiveProbe::IsHungAppWindow
    );
    assert_eq!(
        classify_window_responsiveness(false, Some(false), Some(WIN32_ERROR_TIMEOUT)),
        ResponsiveProbe::WmNullTimeout
    );
    assert_eq!(
        classify_window_responsiveness(false, Some(false), Some(0)),
        ResponsiveProbe::WmNullTimeout
    );
    assert_eq!(
        classify_window_responsiveness(false, None, None),
        ResponsiveProbe::WmNullTimeout
    );
    assert_eq!(
        classify_window_responsiveness(false, Some(false), Some(1400)),
        ResponsiveProbe::InvalidWindowHandle
    );
    assert_eq!(
        classify_window_responsiveness(false, Some(false), Some(87)),
        ResponsiveProbe::WmNullError
    );
    assert_eq!(
        classify_window_responsiveness(false, Some(false), Some(WIN32_ERROR_ACCESS_DENIED)),
        ResponsiveProbe::UipiAccessDenied
    );
    assert_eq!(
        classify_window_responsiveness(false, Some(true), None),
        ResponsiveProbe::Responsive
    );

    assert!(
        check_window_responsive(
            "hwnd:1",
            true,
            ResponsiveProbe::Responsive.as_str(),
            Some(150),
            None,
        )
        .is_ok()
    );

    let hung = check_window_responsive(
        "hwnd:42",
        false,
        ResponsiveProbe::IsHungAppWindow.as_str(),
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(hung.code, "window_unresponsive");
    let hdiag = hung.diagnostic.as_deref().unwrap();
    assert_eq!(hdiag["window"], "hwnd:42");
    assert_eq!(hdiag["responsive"], false);
    assert_eq!(hdiag["probe"], ResponsiveProbe::IsHungAppWindow.as_str());
    assert!(hdiag["timeout_ms"].is_null());
    assert!(hdiag["win32_error"].is_null());
    assert_eq!(hdiag["input_sent"], false);
    assert_eq!(hdiag["replay_allowed"], false);

    // P2-1: ERROR_INVALID_WINDOW_HANDLE (1400) classifies as window_gone, not window_unresponsive.
    let gone = check_window_responsive(
        "hwnd:42",
        false,
        ResponsiveProbe::InvalidWindowHandle.as_str(),
        Some(42),
        Some(WIN32_ERROR_INVALID_WINDOW_HANDLE),
    )
    .unwrap_err();
    assert_eq!(gone.code, "window_gone");
    let gdiag = gone.diagnostic.as_deref().unwrap();
    assert_eq!(gdiag["window_gone"], true);
    assert_eq!(
        gdiag["probe"],
        ResponsiveProbe::InvalidWindowHandle.as_str()
    );
    assert_eq!(gdiag["timeout_ms"], 42);
    assert_eq!(gdiag["win32_error"], WIN32_ERROR_INVALID_WINDOW_HANDLE);
    assert_eq!(gdiag["input_sent"], false);
    assert_eq!(gdiag["replay_allowed"], false);

    // Other non-timeout Win32 errors retain WmNullError -> window_unresponsive.
    let win_err = check_window_responsive(
        "hwnd:42",
        false,
        ResponsiveProbe::WmNullError.as_str(),
        Some(42),
        Some(87),
    )
    .unwrap_err();
    assert_eq!(win_err.code, "window_unresponsive");
    let ediag = win_err.diagnostic.as_deref().unwrap();
    assert_eq!(ediag["probe"], ResponsiveProbe::WmNullError.as_str());
    assert_eq!(ediag["timeout_ms"], 42);
    assert_eq!(ediag["win32_error"], 87);

    // B2: pre-probe expired dispatch_budget must fail BEFORE IsHungAppWindow.
    let mut is_hung_calls = 0;
    let pre_lease = run_window_responsive_probe(
        "hwnd:1",
        |_| Ok(()),
        || Some(80),
        || Err(fault("lease_expired_during_dispatch", "expired")),
        || {
            is_hung_calls += 1;
            true
        },
        |_| unreachable!("probe must not run"),
    )
    .unwrap_err();
    assert_eq!(pre_lease.code, "lease_expired_during_dispatch");
    assert_eq!(is_hung_calls, 0);

    // B2: post-probe dispatch_budget expiry must NOT be masked as window_unresponsive.
    let mut budget_reads = 0;
    let mut observed_cap = 0;
    let post_lease = run_window_responsive_probe(
        "hwnd:1",
        |_| Ok(()),
        || Some(120),
        || {
            budget_reads += 1;
            if budget_reads == 1 {
                Ok(Duration::from_millis(35))
            } else {
                Err(fault("lease_expired_during_dispatch", "expired in probe"))
            }
        },
        || false,
        |cap| {
            observed_cap = cap;
            Ok((false, Some(WIN32_ERROR_TIMEOUT)))
        },
    )
    .unwrap_err();
    assert_eq!(observed_cap, 35);
    assert_eq!(budget_reads, 2);
    assert_eq!(post_lease.code, "lease_expired_during_dispatch");

    // Unleased hotkey path (dispatch_budget_unavailable): falls back to 150ms,
    // does not fail post-probe on dispatch_budget_unavailable, and classifies
    // ERROR_ACCESS_DENIED (5) as `uipi_blocked` (not `window_unresponsive`).
    let mut hotkey_cap = 0;
    let hotkey_err = run_window_responsive_probe(
        "hwnd:9",
        |_| Ok(()),
        || None,
        || Err(fault("dispatch_budget_unavailable", "no lease")),
        || false,
        |cap| {
            hotkey_cap = cap;
            Ok((false, Some(WIN32_ERROR_ACCESS_DENIED)))
        },
    )
    .unwrap_err();
    assert_eq!(hotkey_cap, 150);
    assert_eq!(hotkey_err.code, "uipi_blocked");
    let hkd = hotkey_err.diagnostic.as_deref().unwrap();
    assert_eq!(hkd["uipi_blocked"], true);
    assert_eq!(hkd["probe"], ResponsiveProbe::UipiAccessDenied.as_str());
    assert_eq!(hkd["win32_error"], WIN32_ERROR_ACCESS_DENIED);
    assert_eq!(hkd["input_sent"], false);
    assert_eq!(hkd["replay_allowed"], false);

    // AUDIT-20261213-012 P3 #1: post-probe `windows_after_responsive_probe` checkpoint failure
    // must propagate directly rather than being masked as `window_unresponsive`.
    let post_cp = run_window_responsive_probe(
        "hwnd:10",
        |stage| {
            if stage == "windows_after_responsive_probe" {
                Err(fault("operation_cancelled", "cancelled during probe"))
            } else {
                Ok(())
            }
        },
        || Some(120),
        || Ok(Duration::from_millis(120)),
        || false,
        |_| Ok((false, Some(WIN32_ERROR_TIMEOUT))),
    )
    .unwrap_err();
    assert_eq!(post_cp.code, "operation_cancelled");

    // AUDIT-20261213-012 P3 #2: post-probe `grant_remaining_ms() == Some(0)` must return
    // `input_grant_expired` rather than being masked as `window_unresponsive`.
    let mut grant_reads = 0;
    let post_grant = run_window_responsive_probe(
        "hwnd:11",
        |_| Ok(()),
        || {
            grant_reads += 1;
            if grant_reads == 1 { Some(50) } else { Some(0) }
        },
        || Ok(Duration::from_millis(120)),
        || false,
        |_| Ok((false, Some(WIN32_ERROR_TIMEOUT))),
    )
    .unwrap_err();
    assert_eq!(grant_reads, 2);
    assert_eq!(post_grant.code, "input_grant_expired");
}

#[test]
fn hotkey_ready_rejects_disabled_and_active_owned_popup_with_diagnostic() {
    assert!(check_hotkey_foreground_ready("hwnd:1", true, None).is_ok());

    let disabled = check_hotkey_foreground_ready("hwnd:1", false, Some("hwnd:2")).unwrap_err();
    assert_eq!(disabled.code, "window_disabled_or_modal_blocked");
    let diag = disabled.diagnostic.as_deref().unwrap();
    assert_eq!(diag["enabled"], false);
    assert_eq!(diag["active_owned_popup"], "hwnd:2");
    assert_eq!(diag["blocked_by_owned_popup"], true);

    let disabled_no_popup = check_hotkey_foreground_ready("hwnd:1", false, None).unwrap_err();
    assert_eq!(disabled_no_popup.code, "window_disabled_or_modal_blocked");
    assert!(disabled_no_popup.diagnostic.as_deref().unwrap()["active_owned_popup"].is_null());

    let popup = check_hotkey_foreground_ready("hwnd:1", true, Some("hwnd:3")).unwrap_err();
    assert_eq!(popup.code, "window_disabled_or_modal_blocked");
    assert_eq!(
        popup.diagnostic.as_deref().unwrap()["active_owned_popup"],
        "hwnd:3"
    );
}

#[test]
fn semantic_window_enabled_rejects_disabled_window() {
    assert!(check_semantic_window_enabled("hwnd:1", true).is_ok());
    let err = check_semantic_window_enabled("hwnd:1", false).unwrap_err();
    assert_eq!(err.code, "window_disabled");
    assert_eq!(err.diagnostic.as_deref().unwrap()["enabled"], false);
}

#[test]
fn sendinput_cleanup_skips_when_zero_inserted_and_records_win32_error() {
    assert!(!should_post_release_cleanup(0, 2));
    assert!(!should_post_release_cleanup(1, 0));
    assert!(should_post_release_cleanup(1, 2));
    assert!(!should_release_drag_left(false));
    assert!(should_release_drag_left(true));

    let zero = sendinput_partial_fault("SendInput", 0, 4, 0, 2, 5, None);
    assert_eq!(zero.code, "input_partial_unconfirmed");
    let zdiag = zero.diagnostic.as_deref().unwrap();
    assert_eq!(zdiag["win32_error"], 5);
    assert!(zdiag["release_win32_error"].is_null());
    assert_eq!(zdiag["inserted"], 0);
    assert_eq!(zdiag["release_cleanup_attempted"], false);
    assert_eq!(zdiag["replay_allowed"], false);

    let partial = sendinput_partial_fault("SendInput", 2, 4, 2, 2, 1816, None);
    let pdiag = partial.diagnostic.as_deref().unwrap();
    assert_eq!(pdiag["win32_error"], 1816);
    assert!(pdiag["release_win32_error"].is_null());
    assert_eq!(pdiag["release_cleanup_attempted"], true);
    assert_eq!(pdiag["released"], 2);

    let partial_release_short = sendinput_partial_fault("SendInput", 2, 4, 1, 2, 1816, Some(5));
    let rdiag = partial_release_short.diagnostic.as_deref().unwrap();
    assert_eq!(rdiag["win32_error"], 1816);
    assert_eq!(rdiag["release_win32_error"], 5);
    assert_eq!(rdiag["released"], 1);
    assert!(
        partial_release_short
            .next_step
            .contains("release_win32_error=5")
    );

    let rel = drag_release_fault(5);
    assert_eq!(rel.code, "drag_release_unconfirmed");
    assert_eq!(rel.diagnostic.as_deref().unwrap()["win32_error"], 5);
}

#[test]
fn drag_trajectory_skips_leftup_when_press_inserted_zero_and_releases_when_nonzero() {
    use rwi_core::{
        input_trajectory::{TrajectorySink, execute},
        trajectory::{DragPath, Waypoint},
    };

    #[derive(Clone, Copy)]
    enum PressMode {
        FailBeforeSendInput,
        InsertedZero,
        InsertedPartial,
        InsertedFullThenMoveFails,
    }

    struct MockDragSink {
        mode: PressMode,
        now: u64,
        left_press_dispatched: bool,
        release_sendinput_calls: u64,
    }

    impl TrajectorySink for MockDragSink {
        fn now_ms(&self) -> u64 {
            self.now
        }
        fn sleep_ms(&mut self, ms: u64) {
            self.now += ms;
        }
        fn validate_point(&mut self, _: [f64; 2]) -> Result<()> {
            Ok(())
        }
        fn guard_point(&mut self, _: [f64; 2], _: bool) -> Result<()> {
            Ok(())
        }
        fn press_left(&mut self, _: [f64; 2]) -> Result<()> {
            match self.mode {
                PressMode::FailBeforeSendInput => {
                    Err(fault("operation_cancelled", "cancelled before SendInput"))
                }
                PressMode::InsertedZero => {
                    let inserted = 0u32;
                    if inserted > 0 {
                        self.left_press_dispatched = true;
                    }
                    Err(sendinput_partial_fault(
                        "Drag SendInput",
                        0,
                        2,
                        0,
                        0,
                        5,
                        None,
                    ))
                }
                PressMode::InsertedPartial => {
                    let inserted = 1u32;
                    if inserted > 0 {
                        self.left_press_dispatched = true;
                    }
                    Err(sendinput_partial_fault(
                        "Drag SendInput",
                        1,
                        2,
                        0,
                        0,
                        5,
                        None,
                    ))
                }
                PressMode::InsertedFullThenMoveFails => {
                    self.left_press_dispatched = true;
                    Ok(())
                }
            }
        }
        fn move_held(&mut self, _: [f64; 2]) -> Result<()> {
            Err(sendinput_partial_fault("Drag move", 0, 1, 0, 0, 5, None))
        }
        fn release_left(&mut self) -> Result<()> {
            if !should_release_drag_left(self.left_press_dispatched) {
                return Ok(());
            }
            self.left_press_dispatched = false;
            self.release_sendinput_calls += 1;
            Ok(())
        }
    }

    let path = DragPath {
        waypoints: vec![
            Waypoint {
                offset: [0.0, 0.0],
                at_ms: 0,
            },
            Waypoint {
                offset: [20.0, 0.0],
                at_ms: 16,
            },
        ],
    };

    for (mode, expected_releases, expected_code) in [
        (PressMode::FailBeforeSendInput, 0, "operation_cancelled"),
        (PressMode::InsertedZero, 0, "input_partial_unconfirmed"),
        (PressMode::InsertedPartial, 1, "input_partial_unconfirmed"),
        (
            PressMode::InsertedFullThenMoveFails,
            1,
            "input_partial_unconfirmed",
        ),
    ] {
        let mut sink = MockDragSink {
            mode,
            now: 0,
            left_press_dispatched: false,
            release_sendinput_calls: 0,
        };
        let err = execute(&path, [100.0, 100.0], &mut sink).unwrap_err();
        assert_eq!(err.code, expected_code);
        assert_eq!(sink.release_sendinput_calls, expected_releases);
        assert!(!sink.left_press_dispatched);
    }
}
