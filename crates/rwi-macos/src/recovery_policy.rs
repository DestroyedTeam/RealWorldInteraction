//! Fail-closed classification of stale single ordinary HID-latched keys
//! (e.g. remote desktop / virtual HID latching `kVK_ANSI_A` while idle for minutes).
//! Never injects release events; modifiers, buttons, multi-key holds, and recent
//! or unreadable HID activity always remain hard-blocked.

/// Minimum sustained HID inactivity (seconds) required before a single ordinary
/// non-modifier key bit in `HIDSystemState` (with zero buttons and zero modifiers)
/// can be classified as a stale virtual/remote-desktop HID latch rather than an
/// active human hold (`RWI-TICKET-20261213-001`).
pub(crate) const STALE_HID_LATCH_IDLE_SECS: f64 = 10.0;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HidIdleSample {
    /// Effective seconds since the last non-RWI HID click/key event.
    pub(crate) effective_hid_idle_secs: Option<f64>,
    /// Raw unfiltered seconds since the last HID-system `kCGEventKeyDown`.
    pub(crate) raw_hid_key_down_secs: Option<f64>,
    /// Single ordinary keycode previously proven stale-latched by a raw >= 10s
    /// HID-idle sample, carried across immediate follow-up RWI own HID posts.
    pub(crate) prior_proven_stale_key: Option<u16>,
}

/// macOS Carbon virtual keycodes for physical modifiers, Caps Lock, and Fn (54..=63).
pub(crate) fn is_modifier_or_function_keycode(keycode: u16) -> bool {
    (54..=63).contains(&keycode)
}

/// Standard non-modifier macOS physical keycodes (0..=126 excluding 54..=63).
pub(crate) fn is_ordinary_hid_keycode(keycode: u16) -> bool {
    keycode <= 126 && !is_modifier_or_function_keycode(keycode)
}

/// Pure fail-closed predicate for classifying a single latched ordinary HID key.
/// Returns `Some(keycode)` ONLY when:
/// 1. `hid_keys` contains strictly one ordinary non-modifier keycode (`<= 126`, not `54..=63`),
/// 2. `effective_hid_idle_secs` is finite and `>= STALE_HID_LATCH_IDLE_SECS` (proving no recent
///    human HID click/key input), AND
/// 3. Either `raw_hid_key_down_secs` is finite and `>= STALE_HID_LATCH_IDLE_SECS` (fresh raw
///    proof that zero HID KeyDown events occurred at all in the window), OR `prior_proven_stale_key`
///    equals this exact keycode (preventing RWI's own immediately preceding `press_hotkey` from
///    re-deadlocking on an already-proven stale latch).
pub(crate) fn stale_hid_latched_ordinary_key(hid_keys: &[u16], idle: HidIdleSample) -> Option<u16> {
    let [key] = *hid_keys else {
        return None;
    };
    if !is_ordinary_hid_keycode(key) {
        return None;
    }
    let eff_idle = idle
        .effective_hid_idle_secs
        .filter(|s| s.is_finite() && *s >= STALE_HID_LATCH_IDLE_SECS)?;
    let _ = eff_idle;
    let raw_proven = idle
        .raw_hid_key_down_secs
        .is_some_and(|s| s.is_finite() && s >= STALE_HID_LATCH_IDLE_SECS);
    let carry_over = idle.prior_proven_stale_key == Some(key);
    (raw_proven || carry_over).then_some(key)
}

/// Human-readable macOS virtual keycode name for diagnostic output.
pub(crate) fn keycode_name(keycode: u16) -> String {
    let static_name = match keycode {
        0 => Some("a"),
        1 => Some("s"),
        2 => Some("d"),
        3 => Some("f"),
        4 => Some("h"),
        5 => Some("g"),
        6 => Some("z"),
        7 => Some("x"),
        8 => Some("c"),
        9 => Some("v"),
        11 => Some("b"),
        12 => Some("q"),
        13 => Some("w"),
        14 => Some("e"),
        15 => Some("r"),
        16 => Some("y"),
        17 => Some("t"),
        18 => Some("1"),
        19 => Some("2"),
        20 => Some("3"),
        21 => Some("4"),
        22 => Some("6"),
        23 => Some("5"),
        24 => Some("equal"),
        25 => Some("9"),
        26 => Some("7"),
        27 => Some("minus"),
        28 => Some("8"),
        29 => Some("0"),
        30 => Some("right_bracket"),
        31 => Some("o"),
        32 => Some("u"),
        33 => Some("left_bracket"),
        34 => Some("i"),
        35 => Some("p"),
        36 => Some("return"),
        37 => Some("l"),
        38 => Some("j"),
        39 => Some("quote"),
        40 => Some("k"),
        41 => Some("semicolon"),
        42 => Some("backslash"),
        43 => Some("comma"),
        44 => Some("slash"),
        45 => Some("n"),
        46 => Some("m"),
        47 => Some("period"),
        48 => Some("tab"),
        49 => Some("space"),
        50 => Some("grave"),
        51 => Some("delete"),
        53 => Some("escape"),
        54 => Some("right_command"),
        55 => Some("command"),
        56 => Some("shift"),
        57 => Some("caps_lock"),
        58 => Some("option"),
        59 => Some("control"),
        60 => Some("right_shift"),
        61 => Some("right_option"),
        62 => Some("right_control"),
        63 => Some("fn"),
        117 => Some("forward_delete"),
        123 => Some("left"),
        124 => Some("right"),
        125 => Some("down"),
        126 => Some("up"),
        _ => None,
    };
    static_name.map_or_else(|| format!("keycode_{keycode}"), str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_hid_latch_allows_only_idle_single_ordinary_key_and_fails_closed_otherwise() {
        let idle_fresh = HidIdleSample {
            effective_hid_idle_secs: Some(540.0),
            raw_hid_key_down_secs: Some(540.0),
            prior_proven_stale_key: None,
        };
        // Exact Nexus Droid escape case: kVK_ANSI_A (0) latched while idle 9 minutes.
        assert_eq!(stale_hid_latched_ordinary_key(&[0], idle_fresh), Some(0));
        assert_eq!(keycode_name(0), "a");
        assert_eq!(keycode_name(55), "command");
        assert_eq!(keycode_name(200), "keycode_200");

        // Boundary: 9.99s fails closed, 10.0s passes.
        assert_eq!(
            stale_hid_latched_ordinary_key(
                &[0],
                HidIdleSample {
                    effective_hid_idle_secs: Some(9.99),
                    raw_hid_key_down_secs: Some(9.99),
                    prior_proven_stale_key: None,
                }
            ),
            None
        );
        assert_eq!(
            stale_hid_latched_ordinary_key(
                &[0],
                HidIdleSample {
                    effective_hid_idle_secs: Some(10.0),
                    raw_hid_key_down_secs: Some(10.0),
                    prior_proven_stale_key: None,
                }
            ),
            Some(0)
        );

        // Multi-key hold ALWAYS fails closed even after long idle.
        assert_eq!(stale_hid_latched_ordinary_key(&[0, 1], idle_fresh), None);
        assert_eq!(stale_hid_latched_ordinary_key(&[], idle_fresh), None);

        // All modifier/lock/Fn keycodes (54..=63) and exotic keycodes (>126) ALWAYS fail closed.
        for key in (54..=63).chain([127, 200, 255]) {
            assert_eq!(
                stale_hid_latched_ordinary_key(&[key], idle_fresh),
                None,
                "keycode {key} must never be waived"
            );
        }

        // Unreadable/NaN/negative idle ALWAYS fails closed.
        for bad in [None, Some(f64::NAN), Some(-1.0), Some(f64::INFINITY)] {
            assert_eq!(
                stale_hid_latched_ordinary_key(
                    &[0],
                    HidIdleSample {
                        effective_hid_idle_secs: bad,
                        raw_hid_key_down_secs: Some(540.0),
                        prior_proven_stale_key: Some(0),
                    }
                ),
                None
            );
        }

        // Follow-up after own RWI press_hotkey: raw key_down reset to 0.2s, effective still 540s.
        let followup = HidIdleSample {
            effective_hid_idle_secs: Some(540.0),
            raw_hid_key_down_secs: Some(0.2),
            prior_proven_stale_key: Some(0),
        };
        assert_eq!(stale_hid_latched_ordinary_key(&[0], followup), Some(0));
        // A DIFFERENT key during follow-up NEVER inherits the prior stale latch!
        assert_eq!(stale_hid_latched_ordinary_key(&[11], followup), None);
        // Human pressing a key drops effective_hid_idle_secs < 10s -> immediately blocks even for key 0!
        assert_eq!(
            stale_hid_latched_ordinary_key(
                &[0],
                HidIdleSample {
                    effective_hid_idle_secs: Some(0.5),
                    raw_hid_key_down_secs: Some(0.5),
                    prior_proven_stale_key: Some(0),
                }
            ),
            None
        );
    }
}
