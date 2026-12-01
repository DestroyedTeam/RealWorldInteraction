//! Observe only invocation-owned event fields; no taps, probes, writes or retries.
use super::*;
use rwi_core::post_evidence::{KeyPost, KeyboardDispatch, PostTiming};

unsafe extern "C" {
    fn CGEventGetTimestamp(event: *const std::ffi::c_void) -> u64;
}

pub(super) fn timed(event: &CGEvent, started: Instant, post: impl FnOnce()) -> PostTiming {
    // Read the raw timestamp BEFORE post. Do not confuse it with post wall time.
    let timestamp = unsafe { CGEventGetTimestamp(event.as_ptr().cast()) };
    PostTiming::around(
        timestamp,
        || started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64,
        post,
    )
}
pub(super) fn key(
    trace: &mut KeyboardDispatch,
    event: &CGEvent,
    started: Instant,
    post: impl FnOnce(),
) {
    if trace.events.len() >= 4 {
        post();
        trace.record_unsampled_return();
        return;
    }
    let kind = event.get_type() as u32;
    let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
    let flags = event.get_flags().bits().to_string();
    let source = event.get_integer_value_field(EventField::EVENT_SOURCE_STATE_ID);
    let timing = timed(event, started, post);
    trace.record_returned(KeyPost {
        event_type: kind,
        keycode,
        flags,
        source_state_id: source,
        timing,
    });
}
