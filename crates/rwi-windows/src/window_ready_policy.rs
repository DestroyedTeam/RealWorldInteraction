//! Portable pre-dispatch window-readiness and SendInput failure/cleanup policies
//! (`RWI-TICKET-20261208-013` & `RWI-TICKET-20261208-014`).
use rwi_core::{Fault, Result, fault};
use serde_json::json;

/// Reject foreground hotkeys when the target window is disabled (`!IsWindowEnabled`)
/// or blocked by an active owned popup (`GetLastActivePopup != hwnd`).
pub(crate) fn check_hotkey_foreground_ready(
    window: &str,
    enabled: bool,
    active_owned_popup: Option<&str>,
) -> Result<()> {
    if !enabled || active_owned_popup.is_some() {
        let mut err = fault(
            "window_disabled_or_modal_blocked",
            if !enabled {
                "Foreground window is disabled (for example by an owned modal dialog); inspect active_owned_popup before sending hotkeys."
            } else {
                "Foreground window has an active owned popup; inspect or bind the popup before sending hotkeys."
            },
        );
        err.diagnostic = Some(Box::new(json!({
            "window": window,
            "enabled": enabled,
            "active_owned_popup": active_owned_popup,
            "blocked_by_owned_popup": active_owned_popup.is_some(),
        })));
        return Err(err);
    }
    Ok(())
}

/// Reject native UIA semantic actions when the bound window is disabled
/// (`!IsWindowEnabled`), without touching `SendInput` or UIA mutation.
pub(crate) fn check_semantic_window_enabled(window: &str, enabled: bool) -> Result<()> {
    if !enabled {
        let mut err = fault(
            "window_disabled",
            "Target window is disabled (for example by a modal dialog); no native UIA action dispatched.",
        );
        err.diagnostic = Some(Box::new(json!({
            "window": window,
            "enabled": false,
        })));
        return Err(err);
    }
    Ok(())
}

/// Only post release-only cleanup events when at least one input event was
/// inserted (`inserted > 0`). When `inserted == 0`, zero events entered the OS
/// input stream so posting synthetic key-up/button-up cleanup is skipped.
pub(crate) fn should_post_release_cleanup(inserted: u32, release_len: usize) -> bool {
    inserted > 0 && release_len > 0
}

/// Only post synthetic `MOUSEEVENTF_LEFTUP` during drag release cleanup when
/// `press_left` actually inserted at least one event into the OS input stream
/// (`RWI-TICKET-20261209-015`). When `press_left` failed before `SendInput` or
/// `SendInput` returned `0`, skipping `LEFTUP` avoids injecting an orphan click
/// release.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn should_release_drag_left(left_press_dispatched: bool) -> bool {
    left_press_dispatched
}

/// Build an `input_partial_unconfirmed` fault carrying `win32_error` from
/// `GetLastError()`, optional `release_win32_error` if cleanup short-wrote, and
/// exact insertion/cleanup counts. Never authorizes replay.
pub(crate) fn sendinput_partial_fault(
    kind: &str,
    inserted: u32,
    requested: usize,
    released: u32,
    release_requested: usize,
    win32_error: u32,
    release_win32_error: Option<u32>,
) -> Fault {
    let release_cleanup_attempted = should_post_release_cleanup(inserted, release_requested);
    let release_suffix = match release_win32_error {
        Some(code) => format!(" (release_win32_error={code})"),
        None => String::new(),
    };
    let mut err = fault(
        "input_partial_unconfirmed",
        &format!(
            "{kind} inserted {inserted}/{requested} events (win32_error={win32_error}); release-only cleanup inserted {released}/{release_requested}{release_suffix}. Effect and UIPI cause are not inferred. No replay."
        ),
    );
    err.diagnostic = Some(Box::new(json!({
        "win32_error": win32_error,
        "release_win32_error": release_win32_error,
        "inserted": inserted,
        "requested": requested,
        "release_cleanup_attempted": release_cleanup_attempted,
        "released": released,
        "release_requested": release_requested,
        "replay_allowed": false,
    })));
    err
}

/// Build a `drag_release_unconfirmed` fault carrying `win32_error`.
pub(crate) fn drag_release_fault(win32_error: u32) -> Fault {
    let mut err = fault(
        "drag_release_unconfirmed",
        &format!(
            "SendInput did not acknowledge the release (win32_error={win32_error}); inspect native state, never replay."
        ),
    );
    err.diagnostic = Some(Box::new(json!({
        "win32_error": win32_error,
        "replay_allowed": false,
    })));
    err
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
