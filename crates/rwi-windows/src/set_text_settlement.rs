//! Bounded read-only `set_text` settlement collector for Windows (`W13`).
//! Mirrors the shared `rwi_core::set_text` 150 ms / max-3-reads / 20 ms-paced
//! contract used on macOS: zero default wait when the initial two reads already
//! match, strict fail-closed on unknown reads or budget exhaustion, and zero
//! setter replay.
use rwi_core::{
    Result, fault,
    set_text::{
        SET_TEXT_SETTLEMENT_BUDGET_MS, SET_TEXT_SETTLEMENT_MAX_READS,
        SET_TEXT_SETTLEMENT_POLL_INTERVAL_MS, SetTextReadback, SetTextSettlement,
        TextSettlementRead, set_text_pair_matches, set_text_settlement_needed,
        set_text_value_read_known, summarize_set_text_readback,
    },
};
use std::time::Duration;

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
}
