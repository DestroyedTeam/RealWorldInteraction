//! Bounded read-only `set_text` settlement collector for Windows (`W13`).
//! Mirrors the shared `rwi_core::set_text` 150 ms / max-3-reads / 20 ms-paced
//! contract used on macOS: zero default wait when the initial two reads already
//! match, strict fail-closed on unknown reads or budget exhaustion, and zero
//! setter replay.
use rwi_core::{
    Result, fault,
    operation::{checkpoint, dispatch_budget},
    set_text::{
        SET_TEXT_SETTLEMENT_BUDGET_MS, SET_TEXT_SETTLEMENT_MAX_READS,
        SET_TEXT_SETTLEMENT_POLL_INTERVAL_MS, SetTextReadback, SetTextSettlement,
        TextSettlementRead, set_text_pair_matches, set_text_settlement_needed,
        set_text_value_read_known, summarize_set_text_readback,
    },
};
use std::time::{Duration, Instant};

/// Compute the remaining readonly probe budget while always enforcing cooperative
/// cancellation and active dispatch-lease expiry—even on the initial fast path
/// where no bounded settlement `deadline` is supplied (`deadline == None`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn remaining_text_probe_budget(
    deadline: Option<Instant>,
    fallback: Duration,
) -> Result<Duration> {
    checkpoint("windows_set_text_probe_budget")?;
    match deadline {
        Some(dl) => {
            let rem = dl
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
                .ok_or_else(|| {
                    fault(
                        "set_text_settlement_budget_expired",
                        "Readonly settlement budget expired; no replay.",
                    )
                })?;
            Ok(rem.min(dispatch_budget()?))
        }
        None => match dispatch_budget() {
            Ok(rem) => Ok(rem.min(fallback)),
            Err(err) if err.code == "dispatch_budget_unavailable" => Ok(fallback),
            Err(err) => Err(err),
        },
    }
}

/// Before emitting `set_text_settlement_context_changed`, re-check cooperative
/// cancellation and active dispatch/settlement budget so an abort or lease
/// expiry occurring during a preceding native probe is never downgraded into
/// an ordinary context-change error.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn context_changed_unless_aborted(
    deadline: Option<Instant>,
    fallback: Duration,
    detail: &str,
) -> rwi_core::Fault {
    if let Err(err) = checkpoint("windows_set_text_context_verify") {
        return err;
    }
    if let Err(err) = remaining_text_probe_budget(deadline, fallback) {
        return err;
    }
    fault("set_text_settlement_context_changed", detail)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn collect_set_text_settlement(
    initial: &SetTextReadback,
    mut elapsed: impl FnMut() -> Duration,
    mut wait: impl FnMut(Duration) -> Result<()>,
    mut read: impl FnMut(Duration) -> Result<TextSettlementRead>,
) -> Result<Option<SetTextSettlement>> {
    // Fast path: when initial two reads already match (or setter/context failed),
    // never touch the clock, never sleep, and issue zero extra reads.
    if !set_text_settlement_needed(initial) {
        return Ok(None);
    }
    let budget = Duration::from_millis(SET_TEXT_SETTLEMENT_BUDGET_MS);
    let mut reads = Vec::new();
    let fail = |mut error: rwi_core::Fault, reads: &[TextSettlementRead], spent: Duration| {
        let probe_error = error.clone();
        error.diagnostic = Some(Box::new(serde_json::json!({
            "initial_readback": summarize_set_text_readback(initial.clone()),
            "settlement": {
                "state": "unknown",
                "reads": reads,
                "elapsed_ms": spent.as_secs_f64() * 1000.0,
                "budget_ms": SET_TEXT_SETTLEMENT_BUDGET_MS,
                "context_verified": false,
                "probe_error": probe_error,
            },
            "replay_allowed": false,
            "setter_attempts": initial.setter_attempts,
        })));
        error
    };
    let mut previous = initial.second.clone();
    for _ in 0..SET_TEXT_SETTLEMENT_MAX_READS {
        let spent = elapsed();
        let remaining = budget
            .checked_sub(spent)
            .filter(|d| !d.is_zero())
            .ok_or_else(|| {
                fail(
                    fault(
                        "set_text_settlement_budget_expired",
                        "Readonly settlement budget exhausted; preserve initial evidence, no replay.",
                    ),
                    &reads,
                    spent,
                )
            })?;
        let delay = Duration::from_millis(SET_TEXT_SETTLEMENT_POLL_INTERVAL_MS);
        if remaining <= delay {
            return Err(fail(
                fault(
                    "set_text_settlement_budget_expired",
                    "No budget for another paced readonly read; no replay.",
                ),
                &reads,
                spent,
            ));
        }
        wait(delay).map_err(|e| fail(e, &reads, elapsed()))?;
        let spent = elapsed();
        let remaining = budget
            .checked_sub(spent)
            .filter(|d| !d.is_zero())
            .ok_or_else(|| {
                fail(
                    fault(
                        "set_text_settlement_budget_expired",
                        "Paced wait exhausted readonly settlement budget; no read or replay.",
                    ),
                    &reads,
                    spent,
                )
            })?;
        let sample = read(remaining).map_err(|e| fail(e, &reads, elapsed()))?;
        let matched = set_text_pair_matches(&previous, &sample.value);
        previous = sample.value.clone();
        reads.push(sample);
        if !set_text_value_read_known(&previous) {
            return Err(fail(
                fault(
                    "set_text_settlement_read_unknown",
                    "Extra Windows text read status/value is unknown; stop observation, no replay.",
                ),
                &reads,
                elapsed(),
            ));
        }
        let spent = elapsed();
        if spent >= budget {
            return Err(fail(
                fault(
                    "set_text_settlement_budget_expired",
                    "Native readonly text read exceeded settlement budget; no replay.",
                ),
                &reads,
                spent,
            ));
        }
        if matched {
            return Ok(Some(SetTextSettlement {
                reads,
                elapsed_ms: spent.as_secs_f64() * 1000.0,
                budget_ms: SET_TEXT_SETTLEMENT_BUDGET_MS,
                context_verified: true,
                stop_reason: "matched_pair".into(),
            }));
        }
    }
    Ok(Some(SetTextSettlement {
        reads,
        elapsed_ms: elapsed().as_secs_f64() * 1000.0,
        budget_ms: SET_TEXT_SETTLEMENT_BUDGET_MS,
        context_verified: true,
        stop_reason: "read_limit".into(),
    }))
}

/// Build the structured `set_text_unconfirmed` fault carrying the exact
/// no-held-input proof (`version: 1`, `operation_kind: "set_text"`,
/// `held_input_resources: false`, `replay_allowed: false`, dispatch counts)
/// expected by `rwi-agent` (`fence.rs::set_text_no_held_input_proof`), mirroring
/// macOS `set_text.rs`. Used for both setter failure and post-setter readonly
/// settlement failure (such as `set_text_settlement_budget_expired` when a
/// background occluded Chromium window throttles AXTree flush past 150 ms).
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn set_text_unconfirmed_fault(
    api: &str,
    attribute: &str,
    native_status: i32,
    before_count: u64,
    after_count: u64,
    next_step: &str,
    initial_readback: Option<&SetTextReadback>,
    readback_error: Option<&rwi_core::Fault>,
) -> rwi_core::Fault {
    let mut error = fault("set_text_unconfirmed", next_step);
    let mut diag = serde_json::json!({
        "version": 1,
        "operation_kind": "set_text",
        "native_setter_attempts": 1,
        "native_dispatch_counter_known": true,
        "api": api,
        "attribute": attribute,
        "native_setter_attempted": true,
        "native_status": native_status,
        "native_dispatch_count_before": before_count,
        "native_dispatch_count_after": after_count,
        "held_input_resources": false,
        "replay_allowed": false,
    });
    if let Some(raw) = initial_readback {
        diag["initial_readback"] = summarize_set_text_readback(raw.clone());
    }
    if let Some(err) = readback_error {
        diag["readback_error"] = serde_json::json!(err);
    }
    error.diagnostic = Some(Box::new(diag));
    error
}

#[cfg(test)]
mod tests {
    use super::*;
    use rwi_core::set_text::TextValueRead;
    use std::cell::Cell;

    fn known_read(matched: bool, sha: &str) -> TextValueRead {
        TextValueRead {
            native_status: 0,
            cf_string: Some(true),
            matches_requested: Some(matched),
            utf8_bytes: Some(5),
            sha256: Some(sha.into()),
        }
    }

    fn base_readback(first_match: bool, second_match: bool) -> SetTextReadback {
        SetTextReadback {
            setter_attempts: 1,
            setter_status: 0,
            first: known_read(first_match, if first_match { "ok-sha" } else { "old-sha" }),
            second: known_read(
                second_match,
                if second_match { "ok-sha" } else { "old-sha" },
            ),
            context_verified: true,
            focus_readback: None,
            settlement: None,
        }
    }

    #[test]
    fn fast_path_skips_clock_wait_and_reads_when_initial_pair_matches() {
        let initial = base_readback(true, true);
        let out = collect_set_text_settlement(
            &initial,
            || panic!("clock must not be called on fast path"),
            |_| panic!("wait must not be called on fast path"),
            |_| panic!("read must not be called on fast path"),
        )
        .unwrap();
        assert!(out.is_none());
    }

    #[test]
    fn settles_after_transient_mismatch_and_summarizes_observed_after_readonly_settlement() {
        let mut raw = base_readback(false, false);
        let clock_ms = Cell::new(0u64);
        let call_n = Cell::new(0usize);
        let settlement = collect_set_text_settlement(
            &raw,
            || Duration::from_millis(clock_ms.get()),
            |d| {
                clock_ms.set(clock_ms.get() + d.as_millis() as u64);
                Ok(())
            },
            |_| {
                let n = call_n.get() + 1;
                call_n.set(n);
                clock_ms.set(clock_ms.get() + 5);
                Ok(TextSettlementRead {
                    value: known_read(true, "ok-sha"),
                    offset_since_setter_return_ms: (clock_ms.get() + 2) as f64,
                    read_elapsed_ms: 5.0,
                })
            },
        )
        .unwrap()
        .expect("settlement expected");
        assert_eq!(settlement.stop_reason, "matched_pair");
        assert_eq!(settlement.reads.len(), 2);
        raw.settlement = Some(settlement);
        let summary = summarize_set_text_readback(raw);
        assert_eq!(summary["state"], "observed_after_readonly_settlement");
        assert_eq!(summary["observed_ax_replacement"], true);
    }

    #[test]
    fn stops_at_read_limit_after_three_persistent_mismatches() {
        let mut raw = base_readback(false, false);
        let clock_ms = Cell::new(0u64);
        let settlement = collect_set_text_settlement(
            &raw,
            || Duration::from_millis(clock_ms.get()),
            |d| {
                clock_ms.set(clock_ms.get() + d.as_millis() as u64);
                Ok(())
            },
            |_| {
                clock_ms.set(clock_ms.get() + 5);
                Ok(TextSettlementRead {
                    value: known_read(false, "reverted-sha"),
                    offset_since_setter_return_ms: clock_ms.get() as f64,
                    read_elapsed_ms: 5.0,
                })
            },
        )
        .unwrap()
        .expect("settlement expected");
        assert_eq!(settlement.stop_reason, "read_limit");
        assert_eq!(settlement.reads.len(), SET_TEXT_SETTLEMENT_MAX_READS);
        raw.settlement = Some(settlement);
        let summary = summarize_set_text_readback(raw);
        assert_eq!(summary["state"], "partial");
        assert_eq!(summary["observed_ax_replacement"], false);
    }

    #[test]
    fn fails_closed_on_unknown_read_and_budget_exhaustion_without_replay() {
        let raw = base_readback(false, false);
        let clock_ms = Cell::new(0u64);
        let err_unknown = collect_set_text_settlement(
            &raw,
            || Duration::from_millis(clock_ms.get()),
            |d| {
                clock_ms.set(clock_ms.get() + d.as_millis() as u64);
                Ok(())
            },
            |_| {
                clock_ms.set(clock_ms.get() + 5);
                Ok(TextSettlementRead {
                    value: TextValueRead {
                        native_status: -1,
                        cf_string: None,
                        matches_requested: None,
                        utf8_bytes: None,
                        sha256: None,
                    },
                    offset_since_setter_return_ms: 25.0,
                    read_elapsed_ms: 5.0,
                })
            },
        )
        .unwrap_err();
        assert_eq!(err_unknown.code, "set_text_settlement_read_unknown");
        assert_eq!(err_unknown.diagnostic.unwrap()["replay_allowed"], false);

        let err_budget = collect_set_text_settlement(
            &raw,
            || Duration::from_millis(SET_TEXT_SETTLEMENT_BUDGET_MS - 10),
            |_| Ok(()),
            |_| unreachable!(),
        )
        .unwrap_err();
        assert_eq!(err_budget.code, "set_text_settlement_budget_expired");
        assert_eq!(err_budget.diagnostic.unwrap()["replay_allowed"], false);
    }

    #[test]
    fn settlement_budget_expiry_wraps_into_fence_exempt_set_text_unconfirmed_proof() {
        let raw = base_readback(false, false);
        let err_budget = collect_set_text_settlement(
            &raw,
            || Duration::from_millis(SET_TEXT_SETTLEMENT_BUDGET_MS - 10),
            |_| Ok(()),
            |_| unreachable!(),
        )
        .unwrap_err();
        assert_eq!(err_budget.code, "set_text_settlement_budget_expired");

        let wrapped = set_text_unconfirmed_fault(
            "IUIAutomationValuePattern::SetValue",
            "UIAValue",
            raw.setter_status,
            7,
            8,
            "IUIAutomationValuePattern::SetValue returned S_OK, but readonly settlement expired; reobserve without replaying.",
            Some(&raw),
            Some(&err_budget),
        );
        assert_eq!(wrapped.code, "set_text_unconfirmed");
        let proof = wrapped.diagnostic.expect("proof diagnostic");
        assert_eq!(proof["version"], 1);
        assert_eq!(proof["operation_kind"], "set_text");
        assert_eq!(proof["native_setter_attempts"], 1);
        assert_eq!(proof["native_dispatch_counter_known"], true);
        assert_eq!(proof["api"], "IUIAutomationValuePattern::SetValue");
        assert_eq!(proof["attribute"], "UIAValue");
        assert_eq!(proof["native_setter_attempted"], true);
        assert_eq!(proof["native_status"], 0);
        assert_eq!(proof["native_dispatch_count_before"], 7);
        assert_eq!(proof["native_dispatch_count_after"], 8);
        assert_eq!(proof["held_input_resources"], false);
        assert_eq!(proof["replay_allowed"], false);
        assert_eq!(
            proof["readback_error"]["code"],
            "set_text_settlement_budget_expired"
        );
        assert_eq!(proof["initial_readback"]["state"], "partial");
        assert_eq!(proof["initial_readback"]["observed_ax_replacement"], false);

        // Win32 WM_SETTEXT preserves its exact native API/attribute without spoofing ValuePattern.
        let win32_wrapped = set_text_unconfirmed_fault(
            "SendMessageTimeoutW(WM_SETTEXT)",
            "WM_SETTEXT",
            0,
            8,
            9,
            "Win32 WM_SETTEXT settlement expired; reobserve without replaying.",
            Some(&raw),
            Some(&err_budget),
        );
        let win32_proof = win32_wrapped.diagnostic.expect("win32 diagnostic");
        assert_eq!(win32_wrapped.code, "set_text_unconfirmed");
        assert_eq!(win32_proof["api"], "SendMessageTimeoutW(WM_SETTEXT)");
        assert_eq!(win32_proof["attribute"], "WM_SETTEXT");
        assert_eq!(win32_proof["held_input_resources"], false);
        assert_eq!(win32_proof["replay_allowed"], false);
    }

    #[test]
    fn remaining_text_probe_budget_enforces_cancel_and_lease_even_without_settlement_deadline() {
        use rwi_core::operation::{Registry, run, with_dispatch_deadline};
        let fallback = Duration::from_millis(50);

        // 1. Active non-leased context returns fallback cleanly.
        let op = Registry::default().begin(None).unwrap();
        let active = run(&op, || remaining_text_probe_budget(None, fallback)).unwrap();
        assert_eq!(active, fallback);

        // 2. Active leased context clamps fallback when remaining lease < fallback.
        let short_lease = Instant::now() + Duration::from_millis(15);
        let clamped = run(&op, || {
            with_dispatch_deadline(short_lease, || remaining_text_probe_budget(None, fallback))
        })
        .unwrap();
        assert!(clamped <= Duration::from_millis(15) && !clamped.is_zero());

        // 3. Cancelled operation fails closed even when `deadline == None`.
        op.cancel();
        let cancel_err = run(&op, || remaining_text_probe_budget(None, fallback)).unwrap_err();
        assert_eq!(cancel_err.code, "operation_cancelled");

        // 4. Expired dispatch lease fails closed even when `deadline == None`.
        let op2 = Registry::default().begin(None).unwrap();
        let past_lease = Instant::now() - Duration::from_millis(1);
        let lease_err = run(&op2, || {
            with_dispatch_deadline(past_lease, || remaining_text_probe_budget(None, fallback))
        })
        .unwrap_err();
        assert_eq!(lease_err.code, "lease_expired_during_dispatch");

        // 5. Expired explicit settlement deadline fails closed with settlement budget error.
        let past_dl = Instant::now() - Duration::from_millis(1);
        let dl_err = run(&op2, || {
            with_dispatch_deadline(Instant::now() + Duration::from_secs(5), || {
                remaining_text_probe_budget(Some(past_dl), fallback)
            })
        })
        .unwrap_err();
        assert_eq!(dl_err.code, "set_text_settlement_budget_expired");

        // 6. Early context-changed paths preserve cancel/lease expiry instead of downgrading.
        let normal_ctx = run(&op2, || {
            context_changed_unless_aborted(None, fallback, "pid changed")
        });
        assert_eq!(normal_ctx.code, "set_text_settlement_context_changed");

        let cancelled_ctx = run(&op, || {
            context_changed_unless_aborted(None, fallback, "pid changed during cancel")
        });
        assert_eq!(cancelled_ctx.code, "operation_cancelled");

        let expired_lease_ctx = run(&op2, || {
            with_dispatch_deadline(past_lease, || {
                context_changed_unless_aborted(None, fallback, "pid changed after lease expiry")
            })
        });
        assert_eq!(expired_lease_ctx.code, "lease_expired_during_dispatch");
    }
}
