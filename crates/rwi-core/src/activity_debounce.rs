//! Bounded, read-only debounce for cooperative yielding to recent input.
//!
//! A single stray click or keystroke must not abort a foreground action, but
//! RWI must still never dispatch while session input is fresh and must never
//! queue or replay. Before failing with `user_active`, callers sample the
//! platform's "seconds since last click/key" timer for a short, cancellable
//! window: proceed as soon as the session has been quiet for the threshold;
//! report `Sustained` only when activity keeps being renewed (repeated fresh
//! events, or still fresh when the budget expires) — a genuine takeover.
//!
//! The decision is a pure function over samples so it is unit-testable
//! without touching any OS state.
use crate::{Result, operation};
use serde::Serialize;
use std::time::{Duration, Instant};

/// Session input younger than this conflicts with a foreground action.
pub const ACTIVITY_THRESHOLD_SECONDS: f64 = 1.2;
/// Maximum total wait for the session to go quiet.
pub const DEBOUNCE_BUDGET_MS: u64 = 2_500;
/// Sampling interval (also the cancellation checkpoint cadence).
pub const DEBOUNCE_POLL_MS: u64 = 150;
/// This many *new* events observed while waiting means a sustained takeover.
pub const SUSTAINED_FRESH_EVENTS: usize = 3;
/// Clock/IPC skew tolerated before a timer drop counts as a new event.
pub const FRESH_EVENT_TOLERANCE_SECONDS: f64 = 0.06;
/// Hard cap on retained samples (budget / poll plus slack).
const MAX_SAMPLES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebouncePolicy {
    pub threshold_seconds: f64,
    pub budget_ms: u64,
    pub poll_ms: u64,
    pub sustained_fresh_events: usize,
    /// When the timer is unreadable: `true` fails closed (`Unknown`), `false`
    /// keeps the legacy "cannot attribute, proceed" policy of that call site.
    pub unknown_blocks: bool,
}

impl DebouncePolicy {
    pub const fn foreground(unknown_blocks: bool) -> Self {
        Self {
            threshold_seconds: ACTIVITY_THRESHOLD_SECONDS,
            budget_ms: DEBOUNCE_BUDGET_MS,
            poll_ms: DEBOUNCE_POLL_MS,
            sustained_fresh_events: SUSTAINED_FRESH_EVENTS,
            unknown_blocks,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ActivitySample {
    /// Milliseconds since the debounce started.
    pub elapsed_ms: u64,
    /// Platform "seconds since last click/key"; `None` when unreadable.
    pub seconds_since_input: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct DebounceEvidence {
    pub last_seconds_since_input: Option<f64>,
    pub fresh_events: usize,
    pub observed_ms: u64,
    pub samples: usize,
    pub threshold_seconds: f64,
    pub budget_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DebounceDecision {
    /// Quiet for at least the threshold (or unreadable under a permissive policy).
    Proceed(DebounceEvidence),
    /// Still fresh but not yet sustained; sample again.
    Wait,
    /// Repeated fresh activity or still fresh at budget expiry.
    Sustained(DebounceEvidence),
    /// Unreadable timer under a fail-closed policy.
    Unknown(DebounceEvidence),
}

impl DebounceDecision {
    pub fn evidence(&self) -> Option<&DebounceEvidence> {
        match self {
            Self::Proceed(e) | Self::Sustained(e) | Self::Unknown(e) => Some(e),
            Self::Wait => None,
        }
    }
}

fn readable(seconds: Option<f64>) -> Option<f64> {
    seconds.filter(|s| s.is_finite() && *s >= 0.0)
}

/// Count timer resets between consecutive readable samples: if no new event
/// occurred, `seconds` grows by the elapsed wall time; a clear drop below
/// that expectation means a newer click/key arrived.
pub fn fresh_events(samples: &[ActivitySample]) -> usize {
    samples
        .windows(2)
        .filter(|pair| {
            let (Some(a), Some(b)) = (
                readable(pair[0].seconds_since_input),
                readable(pair[1].seconds_since_input),
            ) else {
                return false;
            };
            let dt = pair[1].elapsed_ms.saturating_sub(pair[0].elapsed_ms) as f64 / 1000.0;
            b + FRESH_EVENT_TOLERANCE_SECONDS < a + dt
        })
        .count()
}

/// Pure debounce decision over the samples collected so far.
pub fn decide(samples: &[ActivitySample], policy: &DebouncePolicy) -> DebounceDecision {
    let Some(last) = samples.last() else {
        return DebounceDecision::Wait;
    };
    let fresh = fresh_events(samples);
    let evidence = DebounceEvidence {
        last_seconds_since_input: readable(last.seconds_since_input),
        fresh_events: fresh,
        observed_ms: last.elapsed_ms,
        samples: samples.len(),
        threshold_seconds: policy.threshold_seconds,
        budget_ms: policy.budget_ms,
    };
    match readable(last.seconds_since_input) {
        None if policy.unknown_blocks => DebounceDecision::Unknown(evidence),
        None => DebounceDecision::Proceed(evidence),
        Some(seconds) if seconds >= policy.threshold_seconds => DebounceDecision::Proceed(evidence),
        Some(_)
            if fresh >= policy.sustained_fresh_events
                || last.elapsed_ms >= policy.budget_ms
                || samples.len() >= MAX_SAMPLES =>
        {
            DebounceDecision::Sustained(evidence)
        }
        Some(_) => DebounceDecision::Wait,
    }
}

/// Live driver: read-only sampling with sleeps, cancellable through
/// `operation::checkpoint`. Returns immediately (no sleep) when the first
/// sample is already quiet. Never `Wait`.
pub fn settle(
    policy: &DebouncePolicy,
    stage: &str,
    mut read_seconds_since_input: impl FnMut() -> Option<f64>,
) -> Result<DebounceDecision> {
    let started = Instant::now();
    let mut samples: Vec<ActivitySample> = Vec::with_capacity(20);
    loop {
        operation::checkpoint(stage)?;
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        samples.push(ActivitySample {
            elapsed_ms,
            seconds_since_input: read_seconds_since_input(),
        });
        match decide(&samples, policy) {
            DebounceDecision::Wait => {
                let remaining = policy.budget_ms.saturating_sub(elapsed_ms).max(1);
                std::thread::sleep(Duration::from_millis(policy.poll_ms.min(remaining).max(1)));
            }
            decided => return Ok(decided),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(elapsed_ms: u64, seconds: f64) -> ActivitySample {
        ActivitySample {
            elapsed_ms,
            seconds_since_input: Some(seconds),
        }
    }
    const P: DebouncePolicy = DebouncePolicy::foreground(true);

    #[test]
    fn quiet_session_proceeds_immediately() {
        assert!(matches!(
            decide(&[s(0, 30.0)], &P),
            DebounceDecision::Proceed(_)
        ));
        assert!(matches!(
            decide(&[s(0, 1.2)], &P),
            DebounceDecision::Proceed(_)
        ));
    }

    #[test]
    fn a_single_blip_waits_then_proceeds_once_quiet() {
        // Click 0.1 s before start; nothing new afterwards.
        let mut samples = vec![s(0, 0.1)];
        let mut t = 0;
        loop {
            match decide(&samples, &P) {
                DebounceDecision::Wait => {
                    t += DEBOUNCE_POLL_MS;
                    samples.push(s(t, 0.1 + t as f64 / 1000.0));
                }
                DebounceDecision::Proceed(e) => {
                    assert_eq!(e.fresh_events, 0);
                    assert!(e.observed_ms <= 1_200);
                    break;
                }
                other => panic!("unexpected {other:?}"),
            }
        }
    }

    #[test]
    fn two_isolated_blips_still_proceed_within_budget() {
        // Blip at start, second blip at ~600 ms, then quiet.
        let samples = [
            s(0, 0.05),
            s(150, 0.20),
            s(300, 0.35),
            s(450, 0.50),
            s(600, 0.02), // new event
            s(750, 0.17),
            s(1_800, 1.22),
        ];
        match decide(&samples, &P) {
            DebounceDecision::Proceed(e) => assert_eq!(e.fresh_events, 1),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn repeated_fresh_events_are_a_sustained_takeover_before_budget() {
        let samples = [s(0, 0.05), s(150, 0.03), s(300, 0.04), s(450, 0.02)];
        match decide(&samples, &P) {
            DebounceDecision::Sustained(e) => {
                assert_eq!(e.fresh_events, 3);
                assert_eq!(e.observed_ms, 450);
            }
            other => panic!("unexpected {other:?}"),
        }
        // Two fresh events alone keep waiting.
        assert_eq!(decide(&samples[..3], &P), DebounceDecision::Wait);
    }

    #[test]
    fn still_fresh_at_budget_is_sustained() {
        let samples = [s(0, 0.1), s(1_000, 0.5), s(DEBOUNCE_BUDGET_MS, 0.9)];
        assert!(matches!(
            decide(&samples, &P),
            DebounceDecision::Sustained(_)
        ));
    }

    #[test]
    fn natural_timer_growth_with_skew_is_not_a_fresh_event() {
        let samples = [s(0, 0.10), s(150, 0.21), s(300, 0.40)];
        assert_eq!(fresh_events(&samples), 0);
    }

    #[test]
    fn unreadable_timer_follows_the_call_site_policy() {
        let unknown = [ActivitySample {
            elapsed_ms: 0,
            seconds_since_input: None,
        }];
        assert!(matches!(
            decide(&unknown, &DebouncePolicy::foreground(true)),
            DebounceDecision::Unknown(_)
        ));
        assert!(matches!(
            decide(&unknown, &DebouncePolicy::foreground(false)),
            DebounceDecision::Proceed(_)
        ));
        let nan = [ActivitySample {
            elapsed_ms: 0,
            seconds_since_input: Some(f64::NAN),
        }];
        assert!(matches!(
            decide(&nan, &DebouncePolicy::foreground(true)),
            DebounceDecision::Unknown(_)
        ));
        assert_eq!(decide(&[], &P), DebounceDecision::Wait);
    }

    #[test]
    fn live_driver_returns_without_sleeping_when_quiet_and_is_bounded_when_busy() {
        let started = Instant::now();
        let decided = settle(&P, "test_quiet", || Some(10.0)).unwrap();
        assert!(matches!(decided, DebounceDecision::Proceed(_)));
        assert!(started.elapsed() < Duration::from_millis(100));

        // Synthetic reader that reports a brand-new event every sample.
        let fast = DebouncePolicy {
            poll_ms: 5,
            budget_ms: 200,
            ..P
        };
        let decided = settle(&fast, "test_busy", || Some(0.0)).unwrap();
        match decided {
            DebounceDecision::Sustained(e) => assert!(e.samples <= MAX_SAMPLES),
            other => panic!("unexpected {other:?}"),
        }
    }
}
