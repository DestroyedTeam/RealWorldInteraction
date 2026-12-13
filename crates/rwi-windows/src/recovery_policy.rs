//! Fail-closed classification and portable state machine for stale single
//! ordinary Win32 virtual-key latches reported by `GetAsyncKeyState` (e.g.
//! remote desktop / VM input transport dropping a single `KEYUP` for
//! `VK_SPACE = 0x20` while the session has been idle for minutes).
//!
//! Mirrors macOS `crates/rwi-macos/src/recovery_policy.rs` (`RWI-TICKET-20261213-001`):
//! never injects synthetic `KEYEVENTF_KEYUP` release events; mouse buttons,
//! modifiers, `VK_ESCAPE`, lock keys, multi-key holds, reserved/unassigned VKs,
//! and recent or unreadable `GetLastInputInfo` activity always fail closed.
use std::time::Instant;

/// Minimum sustained `GetLastInputInfo` inactivity (seconds) required before a
/// single ordinary non-modifier/non-mouse/non-escape/non-lock virtual key in
/// `GetAsyncKeyState` can be classified as a stale virtual/VM latch rather than
/// an active human hold (GitHub Issue #63).
pub(crate) const STALE_VK_LATCH_IDLE_SECS: f64 = 10.0;

/// Small forward `LASTINPUTINFO.dwTime > GetTickCount64()` skew tolerance (ms)
/// clamped to `0.0` seconds (fail-closed `< 10s`) rather than underflowing `u32`
/// into ~49.7 days of fake idle time (e.g. `timeBeginPeriod(1)` vs 15.6 ms ticks).
pub(crate) const FORWARD_TICK_SKEW_CLAMP_MS: u32 = 250;

/// Upper bound (ms) for anomalous future `LASTINPUTINFO.dwTime` timestamps
/// rejected as unreadable (`None`, fail-closed) instead of wrapping as ~49.7 days.
pub(crate) const FUTURE_TICK_REJECT_MAX_MS: u32 = 3_600_000;

/// Tight backward tick-quantization tolerance (ms) for Windows's 15.6 ms system
/// timer when validating `post_last_input_tick` against `start_tick`.
pub(crate) const OWN_SEND_INPUT_PRE_SKEW_MS: u32 = 25;

/// Tight forward tick-quantization tolerance (ms) when validating
/// `post_last_input_tick` immediately after `SendInput` returns (15.625 ms tick).
pub(crate) const OWN_SEND_INPUT_TICK_QUANT_MS: u32 = 16;

/// Upper bound on an individual `SendInput` duration (ms) eligible to match as
/// RWI's own post; a stalled/anomalous call never carries over.
pub(crate) const OWN_SEND_INPUT_MAX_SPAN_MS: u32 = 5_000;

/// Maximum age (seconds) of an `OwnSendInputWindow` carry-over match. Beyond
/// this bound, `STALE_VK_LATCH_IDLE_SECS` (10 s) proves inactivity natively
/// without carry-over, eliminating 49.7-day `u32` tick wraparound collisions.
pub(crate) const OWN_SEND_INPUT_CARRY_WINDOW_SECS: u64 = 15;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct WindowsIdleSample {
    /// Elapsed seconds since `GetLastInputInfo().dwTime` (`None` if unreadable).
    pub(crate) raw_idle_secs: Option<f64>,
    /// `true` ONLY when `GetLastInputInfo().dwTime` exactly equals RWI's own
    /// immediately preceding clean `SendInput` `post_last_input_tick`.
    pub(crate) last_input_matches_own_send_input: bool,
    /// Single ordinary virtual key previously proven stale-latched by a raw
    /// `>= 10.0s` idle sample, carried across immediate follow-up RWI own posts.
    pub(crate) prior_proven_stale_vk: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OwnSendInputWindow {
    pub(crate) start_tick: u32,
    pub(crate) end_tick: u32,
    pub(crate) post_last_input_tick: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeldKeysDecision {
    /// Zero keys or buttons reported down.
    Clear,
    /// Strictly one ordinary virtual key proven stale-latched; exempt without
    /// injecting any synthetic `KEYUP`.
    StaleLatched(i32),
    /// Active or uncertain physical occupancy; always fail closed.
    Blocked { clear_prior_stale: bool },
}

/// Convert `(now_tick, dw_time)` from `GetTickCount64() as u32` and
/// `LASTINPUTINFO.dwTime` into fail-closed elapsed idle seconds.
///
/// Guards against `u32::wrapping_sub` underflow when `dw_time` is slightly ahead
/// of `now_tick` (e.g. 1 ms `timeBeginPeriod(1)` input stamps vs 15.6 ms ticks):
/// - `0..=250 ms` ahead -> `Some(0.0)` (fails closed `< 10.0s`)
/// - `251 ms..=1 hour` ahead -> `None` (anomalous future timestamp; fails closed)
/// - otherwise -> `Some(now_tick.wrapping_sub(dw_time) / 1000.0)` (wrap-safe).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn idle_seconds_from_ticks(now_tick: u32, dw_time: u32) -> Option<f64> {
    let ahead_ms = dw_time.wrapping_sub(now_tick);
    if ahead_ms <= FORWARD_TICK_SKEW_CLAMP_MS {
        return Some(0.0);
    }
    if ahead_ms <= FUTURE_TICK_REJECT_MAX_MS {
        return None;
    }
    Some(f64::from(now_tick.wrapping_sub(dw_time)) / 1000.0)
}

/// Strict check proving `LASTINPUTINFO.dwTime` (`dw_time`) has not advanced
/// since RWI's own immediately preceding clean `SendInput` call.
///
/// Enforces age (`< 15s`), span (`<= 5000ms`), and **exact equality** with
/// `window.post_last_input_tick` (no post-return skew fallthrough), so even a
/// 1 ms subsequent human mouse move or keypress fails closed immediately.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn own_send_input_matches_last_input(
    dw_time: u32,
    window: OwnSendInputWindow,
    age_secs: u64,
) -> bool {
    if age_secs >= OWN_SEND_INPUT_CARRY_WINDOW_SECS {
        return false;
    }
    if window.end_tick.wrapping_sub(window.start_tick) > OWN_SEND_INPUT_MAX_SPAN_MS {
        return false;
    }
    window.post_last_input_tick == Some(dw_time)
}

fn post_tick_valid_for_send_input(
    post_tick: u32,
    pre_dw_time: u32,
    start_tick: u32,
    end_tick: u32,
) -> bool {
    let span = end_tick.wrapping_sub(start_tick);
    if span > OWN_SEND_INPUT_MAX_SPAN_MS {
        return false;
    }
    if post_tick == pre_dw_time {
        return true;
    }
    let lo = start_tick.wrapping_sub(OWN_SEND_INPUT_PRE_SKEW_MS);
    let max_offset = span
        .saturating_add(OWN_SEND_INPUT_PRE_SKEW_MS)
        .saturating_add(OWN_SEND_INPUT_TICK_QUANT_MS);
    post_tick.wrapping_sub(lo) <= max_offset
}

/// Atomic, session-bound portable state machine for Windows stale-latch
/// carry-over across consecutive RWI `SendInput` calls.
#[derive(Debug, Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct StaleLatchState {
    session_key: Option<String>,
    proven_stale_vk: Option<i32>,
    last_own_send_input: Option<(OwnSendInputWindow, Instant)>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl StaleLatchState {
    fn clear(&mut self) {
        self.proven_stale_vk = None;
        self.last_own_send_input = None;
    }

    pub(crate) fn has_proven_stale_vk(&self) -> bool {
        self.proven_stale_vk.is_some()
    }

    fn matches_own_window(&self, dw_time: u32, now: Instant) -> bool {
        self.last_own_send_input.is_some_and(|(win, posted_at)| {
            now.checked_duration_since(posted_at)
                .is_some_and(|d| own_send_input_matches_last_input(dw_time, win, d.as_secs()))
        })
    }

    /// Evaluate held virtual keys for the given session identity and update
    /// carry-over state atomically.
    pub(crate) fn evaluate(
        &mut self,
        session_key: Option<&str>,
        held: &[i32],
        last_input: Option<(u32, f64)>,
        now: Instant,
    ) -> (HeldKeysDecision, WindowsIdleSample) {
        if held.is_empty() {
            self.clear();
            return (
                HeldKeysDecision::Clear,
                WindowsIdleSample {
                    raw_idle_secs: last_input.map(|(_, secs)| secs),
                    last_input_matches_own_send_input: false,
                    prior_proven_stale_vk: None,
                },
            );
        }
        let Some(sk) = session_key else {
            self.clear();
            self.session_key = None;
            return (
                HeldKeysDecision::Blocked {
                    clear_prior_stale: true,
                },
                WindowsIdleSample {
                    raw_idle_secs: last_input.map(|(_, secs)| secs),
                    last_input_matches_own_send_input: false,
                    prior_proven_stale_vk: None,
                },
            );
        };
        if self.session_key.as_deref() != Some(sk) {
            self.clear();
            self.session_key = Some(sk.to_owned());
        }
        let last_input_matches_own_send_input =
            last_input.is_some_and(|(dw_time, _)| self.matches_own_window(dw_time, now));
        let sample = WindowsIdleSample {
            raw_idle_secs: last_input.map(|(_, secs)| secs),
            last_input_matches_own_send_input,
            prior_proven_stale_vk: self.proven_stale_vk,
        };
        let decision = classify_held_virtual_keys(held, sample);
        match decision {
            HeldKeysDecision::Clear => self.clear(),
            HeldKeysDecision::StaleLatched(vk) => self.proven_stale_vk = Some(vk),
            HeldKeysDecision::Blocked {
                clear_prior_stale: true,
            } => self.clear(),
            HeldKeysDecision::Blocked {
                clear_prior_stale: false,
            } => {}
        }
        (decision, sample)
    }

    /// Pre-`SendInput` continuity verification: runs **before** `SendInput`
    /// overwrites kernel `LASTINPUTINFO.dwTime`. Returns `Some(pre_dw_time)`
    /// ONLY when carry-over is eligible to be recorded after a clean complete
    /// `SendInput`; clears state immediately on `!allow_carry_over`, session
    /// drift, own touch of `prior_vk`, or intervening human input.
    pub(crate) fn prepare_own_send_input(
        &mut self,
        session_key: Option<&str>,
        pre_last_input: Option<(u32, f64)>,
        touched_vks: &[i32],
        allow_carry_over: bool,
        now: Instant,
    ) -> Option<u32> {
        if !allow_carry_over {
            self.clear();
            return None;
        }
        let Some(prior_vk) = self.proven_stale_vk else {
            self.last_own_send_input = None;
            return None;
        };
        if session_key.is_none() || self.session_key.as_deref() != session_key {
            self.clear();
            return None;
        }
        if touched_vks.contains(&prior_vk) {
            self.clear();
            return None;
        }
        let Some((pre_dw_time, pre_idle_secs)) =
            pre_last_input.filter(|(_, s)| s.is_finite() && *s >= 0.0)
        else {
            self.clear();
            return None;
        };
        let continuous =
            pre_idle_secs >= STALE_VK_LATCH_IDLE_SECS || self.matches_own_window(pre_dw_time, now);
        if !continuous {
            self.clear();
            return None;
        }
        Some(pre_dw_time)
    }

    /// Post-`SendInput` recording: updates `last_own_send_input` ONLY when
    /// pre-`SendInput` continuity was proven, `SendInput` completed cleanly,
    /// span is bounded (`<= 5000ms`), and `post_last_input_tick` is valid.
    pub(crate) fn finish_own_send_input(
        &mut self,
        carry_pre_dw_time: Option<u32>,
        complete: bool,
        start_tick: u32,
        end_tick: u32,
        post_last_input_tick: Option<u32>,
        now: Instant,
    ) {
        if !complete {
            self.clear();
            return;
        }
        let Some(pre_dw_time) = carry_pre_dw_time else {
            self.last_own_send_input = None;
            return;
        };
        let Some(post_tick) = post_last_input_tick else {
            self.clear();
            return;
        };
        if !post_tick_valid_for_send_input(post_tick, pre_dw_time, start_tick, end_tick) {
            self.clear();
            return;
        }
        self.last_own_send_input = Some((
            OwnSendInputWindow {
                start_tick,
                end_tick,
                post_last_input_tick: Some(post_tick),
            },
            now,
        ));
    }
}

/// Strict allowlist of ordinary non-modifier, non-mouse, non-escape, non-lock
/// Win32 virtual-key codes eligible for idle stale-latch classification.
pub(crate) fn is_ordinary_virtual_key(vk: i32) -> bool {
    matches!(
        vk,
        0x08 // VK_BACK
            | 0x09 // VK_TAB
            | 0x0D // VK_RETURN
            | 0x20..=0x28 // VK_SPACE, PageUp/Down, End, Home, Left/Up/Right/Down
            | 0x2D..=0x2E // VK_INSERT, VK_DELETE
            | 0x30..=0x39 // '0'..'9'
            | 0x41..=0x5A // 'A'..'Z'
            | 0x60..=0x6F // Numpad 0..9, *, +, Separator, -, ., /
            | 0x70..=0x87 // F1..F24
            | 0xBA..=0xC0 // OEM ; = , - . / `
            | 0xDB..=0xDE // OEM [ \ ] '
            | 0xE2 // VK_OEM_102
    )
}

/// Pure fail-closed classifier for `GetAsyncKeyState(1..=254)` held virtual keys.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn classify_held_virtual_keys(
    held: &[i32],
    idle: WindowsIdleSample,
) -> HeldKeysDecision {
    if held.is_empty() {
        return HeldKeysDecision::Clear;
    }
    let [vk] = *held else {
        return HeldKeysDecision::Blocked {
            clear_prior_stale: true,
        };
    };
    if !is_ordinary_virtual_key(vk) {
        return HeldKeysDecision::Blocked {
            clear_prior_stale: true,
        };
    }
    let Some(raw_idle) = idle.raw_idle_secs.filter(|s| s.is_finite() && *s >= 0.0) else {
        return HeldKeysDecision::Blocked {
            clear_prior_stale: true,
        };
    };
    if raw_idle >= STALE_VK_LATCH_IDLE_SECS {
        return HeldKeysDecision::StaleLatched(vk);
    }
    if idle.prior_proven_stale_vk == Some(vk) && idle.last_input_matches_own_send_input {
        return HeldKeysDecision::StaleLatched(vk);
    }
    HeldKeysDecision::Blocked {
        clear_prior_stale: true,
    }
}

/// Human-readable Win32 virtual-key name for transparent diagnostic reporting.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn virtual_key_name(vk: i32) -> String {
    let static_name = match vk {
        0x01 => Some("lbutton"),
        0x02 => Some("rbutton"),
        0x04 => Some("mbutton"),
        0x05 => Some("xbutton1"),
        0x06 => Some("xbutton2"),
        0x08 => Some("backspace"),
        0x09 => Some("tab"),
        0x0D => Some("return"),
        0x10 => Some("shift"),
        0x11 => Some("control"),
        0x12 => Some("alt"),
        0x14 => Some("caps_lock"),
        0x1B => Some("escape"),
        0x20 => Some("space"),
        0x21 => Some("page_up"),
        0x22 => Some("page_down"),
        0x23 => Some("end"),
        0x24 => Some("home"),
        0x25 => Some("left"),
        0x26 => Some("up"),
        0x27 => Some("right"),
        0x28 => Some("down"),
        0x2D => Some("insert"),
        0x2E => Some("delete"),
        0x5B => Some("lwin"),
        0x5C => Some("rwin"),
        0x90 => Some("num_lock"),
        0x91 => Some("scroll_lock"),
        0xA0 => Some("lshift"),
        0xA1 => Some("rshift"),
        0xA2 => Some("lcontrol"),
        0xA3 => Some("rcontrol"),
        0xA4 => Some("lalt"),
        0xA5 => Some("ralt"),
        _ => None,
    };
    if let Some(name) = static_name {
        return name.to_owned();
    }
    if (0x30..=0x39).contains(&vk) {
        return (vk as u8 as char).to_string();
    }
    if (0x41..=0x5A).contains(&vk) {
        return (vk as u8 as char).to_ascii_lowercase().to_string();
    }
    if (0x70..=0x87).contains(&vk) {
        return format!("f{}", vk - 0x6F);
    }
    format!("vk_0x{vk:02x}")
}

#[cfg(test)]
mod tests;
