//! Recent session activity for cooperative yielding. A CoreGraphics state
//! table is not a physical-human attestation and carries no receiving window.
use core_graphics::event::{CGEvent, CGEventType};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: u32, event_type: u32) -> f64;
}

/// kCGEventSourceStateCombinedSessionState: *all* sources in this session.
const COMBINED_SESSION: u32 = 0;
const HID_SYSTEM: u32 = 1;
/// kCGEventLeftMouseDown, kCGEventRightMouseDown, kCGEventOtherMouseDown,
/// kCGEventKeyDown. Motion alone does not gate: a jiggler must not block work.
const CLICKS_AND_KEYS: [u32; 4] = [1, 3, 25, 10];
/// Tight WindowServer IPC skew tolerance when matching RWI's own synthetic
/// post timestamp against CGEventSourceSecondsSinceLastEventType.
const OWN_POST_DISPATCH_SKEW_SECS: f64 = 0.050;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PostScope {
    CombinedOnly,
    HidAndCombined,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActivitySlot {
    LeftMouseDown = 0,
    RightMouseDown = 1,
    OtherMouseDown = 2,
    KeyDown = 3,
}

impl ActivitySlot {
    fn from_event_type(kind: CGEventType) -> Option<Self> {
        match kind as u32 {
            1 => Some(Self::LeftMouseDown),
            3 => Some(Self::RightMouseDown),
            25 => Some(Self::OtherMouseDown),
            10 => Some(Self::KeyDown),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct OwnPostTable {
    combined: [Option<(u64, u64)>; 4],
    hid: [Option<(u64, u64)>; 4],
}

fn clock_origin() -> &'static Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now)
}

fn monotonic_ns() -> u64 {
    let elapsed = clock_origin().elapsed().as_nanos();
    u64::try_from(elapsed).unwrap_or(u64::MAX).max(1)
}

fn own_posts() -> &'static Mutex<OwnPostTable> {
    static TABLE: OnceLock<Mutex<OwnPostTable>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(OwnPostTable::default()))
}

/// Record the monotonic interval of an RWI synthetic CGEvent post when its
/// event type resets one of CLICKS_AND_KEYS so subsequent RWI actions do not
/// self-yield on their own synthetic input. Human input of any other class or
/// any newer timestamp still immediately yields.
pub(crate) fn record_cg_event_post<R>(
    scope: PostScope,
    event: &CGEvent,
    post: impl FnOnce() -> R,
) -> R {
    let Some(slot) = ActivitySlot::from_event_type(event.get_type()) else {
        return post();
    };
    let start_ns = monotonic_ns();
    let result = post();
    let end_ns = monotonic_ns().max(start_ns);
    if let Ok(mut table) = own_posts().lock() {
        let index = slot as usize;
        table.combined[index] = Some((start_ns, end_ns));
        if matches!(scope, PostScope::HidAndCombined) {
            table.hid[index] = Some((start_ns, end_ns));
        }
    }
    result
}

fn matches_own_post(seconds: f64, window: Option<(u64, u64)>, now_ns: u64) -> bool {
    let Some((start_ns, end_ns)) = window else {
        return false;
    };
    if end_ns < start_ns || now_ns < start_ns {
        return false;
    }
    let min_age =
        (now_ns.saturating_sub(end_ns) as f64 / 1e9 - OWN_POST_DISPATCH_SKEW_SECS).max(0.0);
    let max_age = (now_ns.saturating_sub(start_ns) as f64 / 1e9) + OWN_POST_DISPATCH_SKEW_SECS;
    seconds >= min_age && seconds <= max_age
}

fn effective_seconds_since_input(
    samples: [f64; 4],
    own_windows: [Option<(u64, u64)>; 4],
    now_ns: u64,
) -> Option<f64> {
    let mut minimum = f64::INFINITY;
    for (seconds, window) in samples.into_iter().zip(own_windows) {
        if !seconds.is_finite() || seconds < 0.0 {
            continue;
        }
        if matches_own_post(seconds, window, now_ns) {
            continue;
        }
        minimum = minimum.min(seconds);
    }
    minimum.is_finite().then_some(minimum)
}

/// Seconds since the last session click/key; source and receiver are unknown.
pub(crate) fn seconds_since_user_input() -> Option<f64> {
    seconds_since_input(COMBINED_SESSION)
}

pub(crate) fn seconds_since_hid_input() -> Option<f64> {
    seconds_since_input(HID_SYSTEM)
}

fn seconds_since_input(state: u32) -> Option<f64> {
    let samples = CLICKS_AND_KEYS
        .map(|event_type| unsafe { CGEventSourceSecondsSinceLastEventType(state, event_type) });
    let now_ns = monotonic_ns();
    let windows = own_posts()
        .lock()
        .map(|table| match state {
            COMBINED_SESSION => table.combined,
            HID_SYSTEM => table.hid,
            _ => [None; 4],
        })
        .unwrap_or([None; 4]);
    effective_seconds_since_input(samples, windows, now_ns)
}

/// Pure policy: recent activity in the selected resource still yields.
pub(crate) fn gate(seconds: Option<f64>, threshold_seconds: f64) -> Option<f64> {
    let seconds = seconds?;
    (seconds.is_finite() && seconds >= 0.0 && seconds < threshold_seconds).then_some(seconds)
}

/// The yield decision for the current session.
pub(crate) fn user_active(threshold_seconds: f64) -> Option<f64> {
    gate(seconds_since_user_input(), threshold_seconds)
}

/// Another exact window of the same application is not this input resource.
/// Unknown window identity retains the previous conservative PID-level yield.
pub(crate) fn same_input_resource(
    selected_pid: u32,
    selected_window: u32,
    foreground_pid: Option<u32>,
    focused_window: Option<u32>,
    native_window_isolated: bool,
) -> bool {
    foreground_pid == Some(selected_pid)
        && (!native_window_isolated
            || focused_window.is_none_or(|window| window == selected_window))
}

#[cfg(test)]
mod tests {
    use super::{effective_seconds_since_input, gate, same_input_resource};

    #[test]
    fn the_gate_yields_only_for_finite_recent_activity() {
        assert_eq!(gate(Some(0.2), 1.2), Some(0.2));
        assert_eq!(gate(Some(1.19), 1.2), Some(1.19));
        assert_eq!(gate(Some(1.2), 1.2), None);
        assert_eq!(gate(Some(30.0), 1.2), None);
        assert_eq!(gate(None, 1.2), None);
        assert_eq!(gate(Some(f64::NAN), 1.2), None);
        assert_eq!(gate(Some(-1.0), 1.2), None);
    }

    #[test]
    fn exact_sibling_window_does_not_inherit_the_selected_windows_activity() {
        assert!(same_input_resource(7, 10, Some(7), Some(10), true));
        assert!(!same_input_resource(7, 10, Some(7), Some(11), true));
        assert!(!same_input_resource(7, 10, Some(8), Some(10), true));
        assert!(same_input_resource(7, 10, Some(7), None, true));
        assert!(!same_input_resource(7, 10, None, None, true));
        // Synthetic delivery may prepare this application's keyboard receiver;
        // do not waive a possible same-app conflict without isolation evidence.
        assert!(same_input_resource(7, 10, Some(7), Some(11), false));
    }

    #[test]
    fn own_recent_post_is_discounted_without_masking_newer_or_other_class_human_input() {
        let now_ns = 10_000_000_000u64;
        // RWI posted KeyDown 250ms ago (window [9.749s, 9.750s]).
        let own_key = [None, None, None, Some((9_749_000_000, 9_750_000_000))];
        // Same-class KeyDown at 0.245s (within IPC skew) is discounted; idle mouse dominates.
        assert_eq!(
            effective_seconds_since_input([15.0, 40.0, 90.0, 0.245], own_key, now_ns),
            Some(15.0)
        );
        // Newer human KeyDown 80ms ago (< 0.250 - 0.050 = 0.200) is NOT discounted.
        assert_eq!(
            effective_seconds_since_input([15.0, 40.0, 90.0, 0.080], own_key, now_ns),
            Some(0.080)
        );
        // Opposite-class human LeftMouseDown 200ms ago is NOT discounted.
        assert_eq!(
            effective_seconds_since_input([0.200, 40.0, 90.0, 0.250], own_key, now_ns),
            Some(0.200)
        );
        // Older human KeyDown (0.80s) when own post was 0.10s ago is NOT discounted.
        let recent_key = [None, None, None, Some((9_899_000_000, 9_900_000_000))];
        assert_eq!(
            effective_seconds_since_input([15.0, 40.0, 90.0, 0.800], recent_key, now_ns),
            Some(0.800)
        );
        // Inverted/anomalous clock never discounts.
        let future_key = [None, None, None, Some((10_500_000_000, 10_501_000_000))];
        assert_eq!(
            effective_seconds_since_input([15.0, 40.0, 90.0, 0.100], future_key, now_ns),
            Some(0.100)
        );
        // If all non-own event types are unreadable (NaN/negative), fail closed (None).
        assert_eq!(
            effective_seconds_since_input([f64::NAN, -1.0, f64::INFINITY, 0.250], own_key, now_ns),
            None
        );
    }
}
