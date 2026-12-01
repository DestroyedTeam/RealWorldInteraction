//! Bounded sender facts. No input authority, receiver ACK, text or timing policy.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PostTiming {
    /// Raw native event clock; decimal string preserves all 64 bits in JSON.
    pub event_timestamp_ns: String,
    /// Invocation-local monotonic wall clock, immediately surrounding the post.
    pub post_start_elapsed_us: u64,
    pub post_return_elapsed_us: u64,
}
impl PostTiming {
    /// No waiting, guards, clock conversion, timestamp mutation or extra posts.
    pub fn around(timestamp: u64, mut elapsed: impl FnMut() -> u64, post: impl FnOnce()) -> Self {
        let before = elapsed();
        post();
        let after = elapsed();
        Self {
            event_timestamp_ns: timestamp.to_string(),
            post_start_elapsed_us: before,
            post_return_elapsed_us: after,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeyPost {
    pub event_type: u32,
    pub keycode: i64,
    /// The owned event's actual flags, not a physical-key/ownership assertion.
    pub flags: String,
    pub source_state_id: i64,
    pub timing: PostTiming,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeyboardDispatch {
    pub route: String,
    pub api: String,
    pub events: Vec<KeyPost>,
    pub posted_events: u64,
    pub truncated: bool,
    pub receiver_effect: crate::pointer_dispatch::ReceiverEffect,
}
impl KeyboardDispatch {
    pub fn new(route: &str, api: &str) -> Self {
        Self {
            route: route.into(),
            api: api.into(),
            events: Vec::with_capacity(4),
            posted_events: 0,
            truncated: false,
            receiver_effect: crate::pointer_dispatch::ReceiverEffect::Unobserved,
        }
    }
    pub fn record_unsampled_return(&mut self) {
        self.posted_events = self.posted_events.saturating_add(1);
        self.truncated = true;
    }
    pub fn record_returned(&mut self, event: KeyPost) {
        self.posted_events = self.posted_events.saturating_add(1);
        if self.events.len() < 4 {
            self.events.push(event);
        } else {
            self.truncated = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn f413_timing_brackets_one_post_without_faking_native_clock() {
        let calls = std::cell::RefCell::new(Vec::new());
        let mut time = 2;
        let timing = PostTiming::around(
            u64::MAX,
            || {
                calls.borrow_mut().push("clock");
                let value = time;
                time += 3;
                value
            },
            || calls.borrow_mut().push("post"),
        );
        assert_eq!(*calls.borrow(), ["clock", "post", "clock"]);
        assert_eq!(timing.event_timestamp_ns, u64::MAX.to_string());
        assert_eq!(
            (timing.post_start_elapsed_us, timing.post_return_elapsed_us),
            (2, 5)
        );
    }
    #[test]
    fn f413_key_trace_bounds_metadata_not_the_post_sequence() {
        let mut trace = KeyboardDispatch::new("fixture", "mock_post");
        for key in 0..10 {
            trace.record_returned(KeyPost {
                event_type: 10,
                keycode: key,
                flags: u64::MAX.to_string(),
                source_state_id: -2,
                timing: PostTiming::around(key as u64, || 0, || {}),
            });
        }
        assert_eq!(trace.events.len(), 4);
        assert_eq!(trace.posted_events, 10);
        assert!(trace.truncated);
        assert_eq!(trace.events[3].keycode, 3);
        let json = serde_json::to_value(&trace).unwrap();
        assert_eq!(json["receiver_effect"], "unobserved");
        assert_eq!(json["events"][0]["flags"], u64::MAX.to_string());
        for private in ["text", "unicode", "title", "clipboard", "goal_verified"] {
            assert!(!json.to_string().contains(&format!("\"{private}\"")));
        }
    }
}
