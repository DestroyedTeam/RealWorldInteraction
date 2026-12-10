//! Native key construction and bounded text/chord parsing.
use super::*;

pub(super) fn source() -> Result<CGEventSource> {
    CGEventSource::new(CGEventSourceStateID::Private).map_err(|_| {
        fault(
            "input_source_unavailable",
            "Native event source is unavailable.",
        )
    })
}
pub(super) fn key_events(
    key: u16,
    flags: CGEventFlags,
    text: Option<&[u16]>,
) -> Result<(CGEvent, CGEvent)> {
    // One private source owns the paired key state; down/up must not use
    // unrelated private tables. Both events are allocated before any dispatch.
    let event_source = source()?;
    let down = CGEvent::new_keyboard_event(event_source.clone(), key, true)
        .map_err(|_| fault("input_allocation_failed", "Key event was not allocated."))?;
    let up = CGEvent::new_keyboard_event(event_source, key, false)
        .map_err(|_| fault("input_allocation_failed", "Key event was not allocated."))?;
    for event in [&down, &up] {
        event.set_flags(flags);
        if let Some(text) = text {
            event.set_string_from_utf16_unchecked(text);
        }
    }
    Ok((down, up))
}
/// Construct a private-source key-down/key-up pair for PID-routed chords
/// (`CGEventPostToPid`). Mac Catalyst UIKit drops PID-targeted key-up events
/// that still carry `CGEventFlagCommand`, causing `UIKeyCommand` shortcuts to
/// repeat (`RWI-PROP-20261210-002`, `trycua/cua#9347`). Preserve all flags on
/// key-down and strip only `CGEventFlagCommand` on key-up (keeping `Shift`,
/// `Alternate`, and `Control`).
pub(super) fn pid_chord_key_events(key: u16, flags: CGEventFlags) -> Result<(CGEvent, CGEvent)> {
    let (down, up) = key_events(key, flags, None)?;
    up.set_flags(flags & !CGEventFlags::CGEventFlagCommand);
    Ok((down, up))
}
pub(super) fn utf16_chunks(text: &str, limit: usize) -> Vec<Vec<u16>> {
    let mut out = Vec::new();
    let mut chunk = Vec::new();
    for c in text.chars() {
        let mut buf = [0u16; 2];
        let units = c.encode_utf16(&mut buf);
        if chunk.len() + units.len() > limit && !chunk.is_empty() {
            out.push(std::mem::take(&mut chunk));
        }
        chunk.extend_from_slice(units);
    }
    if !chunk.is_empty() {
        out.push(chunk);
    }
    out
}
/// One Unicode scalar per text pair: one or two UTF-16 units, never a split
/// surrogate. This preserves code units, not grapheme atomicity or normalization.
pub(super) fn utf16_scalar_chunks(text: &str) -> Vec<Vec<u16>> {
    utf16_chunks(text, 1)
}

pub(super) fn parse_chord(value: &str) -> Result<(u16, CGEventFlags)> {
    let mut flags = CGEventFlags::empty();
    let mut key = None;
    for token in rwi_core::key_names::split_chord_tokens(value)? {
        let Some(canonical) = rwi_core::key_names::canonical_key_token(&token) else {
            return Err(fault(
                "unsupported_key",
                "Use documented physical key names; do not substitute shell commands.",
            ));
        };
        let code = match canonical {
            "cmd" => {
                flags |= CGEventFlags::CGEventFlagCommand;
                continue;
            }
            "shift" => {
                flags |= CGEventFlags::CGEventFlagShift;
                continue;
            }
            "ctrl" => {
                flags |= CGEventFlags::CGEventFlagControl;
                continue;
            }
            "alt" => {
                flags |= CGEventFlags::CGEventFlagAlternate;
                continue;
            }
            "a" => 0,
            "s" => 1,
            "d" => 2,
            "f" => 3,
            "h" => 4,
            "g" => 5,
            "z" => 6,
            "x" => 7,
            "c" => 8,
            "v" => 9,
            "b" => 11,
            "q" => 12,
            "w" => 13,
            "e" => 14,
            "r" => 15,
            "y" => 16,
            "t" => 17,
            "1" => 18,
            "2" => 19,
            "3" => 20,
            "4" => 21,
            "6" => 22,
            "5" => 23,
            "equal" => 24,
            "9" => 25,
            "7" => 26,
            "minus" => 27,
            "8" => 28,
            "0" => 29,
            "rightbracket" => 30,
            "o" => 31,
            "u" => 32,
            "leftbracket" => 33,
            "i" => 34,
            "p" => 35,
            "enter" => 36,
            "l" => 37,
            "j" => 38,
            "quote" => 39,
            "k" => 40,
            "semicolon" => 41,
            "backslash" => 42,
            "comma" => 43,
            "slash" => 44,
            "n" => 45,
            "m" => 46,
            "period" => 47,
            "tab" => 48,
            "space" => 49,
            "grave" => 50,
            "backspace" => 51,
            "escape" => 53,
            // Carbon HIToolbox/Events.h: kVK_ANSI_KeypadPlus = 0x45 (69),
            // kVK_F13..kVK_F20 = 0x69, 0x6B, 0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A.
            "f17" => 64,
            "plus" => 69,
            "f18" => 79,
            "f19" => 80,
            "f20" => 90,
            "f5" => 96,
            "f6" => 97,
            "f7" => 98,
            "f3" => 99,
            "f8" => 100,
            "f9" => 101,
            "f11" => 103,
            "f13" => 105,
            "f16" => 106,
            "f14" => 107,
            "f10" => 109,
            "f12" => 111,
            "f15" => 113,
            "home" => 115,
            "pageup" => 116,
            "delete" => 117,
            "f4" => 118,
            "end" => 119,
            "f2" => 120,
            "pagedown" => 121,
            "f1" => 122,
            "left" => 123,
            "right" => 124,
            "down" => 125,
            "up" => 126,
            _ => {
                return Err(fault(
                    "unsupported_key",
                    "Use documented physical key names; do not substitute shell commands.",
                ));
            }
        };
        if key.replace(code).is_some() {
            return Err(fault(
                "invalid_chord",
                "Exactly one non-modifier key is required.",
            ));
        }
    }
    let code = key.ok_or_else(|| fault("invalid_chord", "Chord contains no key."))?;
    // Refuse macOS session-disruptive system shortcuts across all modifier/key aliases
    // (`RWI-TICKET-20261208-016`, `RWI-TICKET-20261209-006`): Cmd+Opt+Esc (Force Quit),
    // Cmd+Ctrl+Q (Lock Screen), and Cmd+Shift+Q / Cmd+Opt+Shift+Q (Log Out).
    let is_force_quit = code == 53
        && flags.contains(CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagAlternate);
    let is_lock_screen = code == 12
        && flags.contains(CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagControl);
    let is_logout = code == 12
        && flags.contains(CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift);
    if is_force_quit || is_lock_screen || is_logout {
        return Err(fault(
            "unsupported_chord",
            "Session-disruptive macOS system shortcuts (Force Quit Cmd+Opt+Esc, Lock Screen Cmd+Ctrl+Q, Log Out Cmd+Shift+Q / Cmd+Opt+Shift+Q) are refused.",
        ));
    }
    Ok((code, flags))
}

#[cfg(test)]
mod scalar_text_partition_tests {
    use super::*;

    #[test]
    fn parse_chord_supports_digits_brackets_punctuation_navigation_and_function_keys() {
        for (input, code, flags) in [
            ("0", 29, CGEventFlags::empty()),
            ("1", 18, CGEventFlags::empty()),
            ("9", 25, CGEventFlags::empty()),
            ("[", 33, CGEventFlags::empty()),
            ("]", 30, CGEventFlags::empty()),
            ("leftbracket", 33, CGEventFlags::empty()),
            ("rightbracket", 30, CGEventFlags::empty()),
            ("=", 24, CGEventFlags::empty()),
            (",", 43, CGEventFlags::empty()),
            (".", 47, CGEventFlags::empty()),
            ("/", 44, CGEventFlags::empty()),
            ("delete", 117, CGEventFlags::empty()),
            ("home", 115, CGEventFlags::empty()),
            ("end", 119, CGEventFlags::empty()),
            ("pageup", 116, CGEventFlags::empty()),
            ("page_up", 116, CGEventFlags::empty()),
            ("pgup", 116, CGEventFlags::empty()),
            ("pagedown", 121, CGEventFlags::empty()),
            ("page_down", 121, CGEventFlags::empty()),
            ("pgdn", 121, CGEventFlags::empty()),
            ("arrow_left", 123, CGEventFlags::empty()),
            ("arrow_right", 124, CGEventFlags::empty()),
            ("arrow_down", 125, CGEventFlags::empty()),
            ("arrow_up", 126, CGEventFlags::empty()),
            ("del", 117, CGEventFlags::empty()),
            ("plus", 69, CGEventFlags::empty()),
            ("+", 69, CGEventFlags::empty()),
            ("cmd++", 69, CGEventFlags::CGEventFlagCommand),
            ("cmd+plus", 69, CGEventFlags::CGEventFlagCommand),
            ("f1", 122, CGEventFlags::empty()),
            ("f5", 96, CGEventFlags::empty()),
            ("f12", 111, CGEventFlags::empty()),
            ("f13", 105, CGEventFlags::empty()),
            ("f14", 107, CGEventFlags::empty()),
            ("f15", 113, CGEventFlags::empty()),
            ("f16", 106, CGEventFlags::empty()),
            ("f17", 64, CGEventFlags::empty()),
            ("f18", 79, CGEventFlags::empty()),
            ("f19", 80, CGEventFlags::empty()),
            ("f20", 90, CGEventFlags::empty()),
            ("cmd+0", 29, CGEventFlags::CGEventFlagCommand),
            (
                "cmd+shift+]",
                30,
                CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift,
            ),
        ] {
            assert_eq!(parse_chord(input).unwrap(), (code, flags), "{input}");
        }
        for rejected in [
            "f21", "asterisk", "*", "insert", "ins", "a+b", "cmd", "cmd+",
        ] {
            assert!(parse_chord(rejected).is_err(), "must reject {rejected}");
        }
        for dangerous in [
            "cmd+opt+esc",
            "command+option+escape",
            "super+alt+esc",
            "meta+opt+escape",
            "cmd+opt+shift+esc",
            "cmd+ctrl+q",
            "command+control+q",
            "super+ctrl+q",
            "meta+control+q",
            "cmd+ctrl+shift+q",
            "cmd+shift+q",
            "command+shift+q",
            "super+shift+q",
            "meta+shift+q",
            "cmd+opt+shift+q",
            "command+option+shift+q",
            "super+alt+shift+q",
        ] {
            assert_eq!(
                parse_chord(dangerous).unwrap_err().code,
                "unsupported_chord",
                "dangerous shortcut {dangerous} must fail with unsupported_chord"
            );
        }
        // Adjacent non-disruptive chords stay permitted.
        for safe in [
            "cmd+q",
            "cmd+esc",
            "ctrl+q",
            "opt+esc",
            "shift+q",
            "opt+shift+q",
        ] {
            assert!(
                parse_chord(safe).is_ok(),
                "safe chord {safe} must remain allowed"
            );
        }
        // Verify cross-crate keycap parity between rwi-core::key_names and rwi-pointer::live_hud.
        for chord in [
            "cmd++",
            "cmd+page_down",
            "ctrl+arrow_left",
            "alt+del",
            "f13",
        ] {
            let core_caps: Vec<String> = rwi_core::key_names::split_chord_tokens(chord)
                .unwrap()
                .iter()
                .map(|t| rwi_core::key_names::keycap_label(t))
                .collect();
            assert_eq!(
                rwi_pointer::live_hud::parse_hotkey_keycaps(chord),
                core_caps,
                "live_hud parity for {chord}"
            );
        }
    }

    #[test]
    fn scalar_text_partition_preserves_exact_utf16_and_bounded_scalar_payloads() {
        let long = "λ🙂".repeat(512);
        for text in [
            "RWI-S17-b07fb1046",
            "RWI-DIAG-focus-diag-native-9bced78ebf-唯一",
            "中文漢字",
            "🙂𝄞𐐷",
            "",
            long.as_str(),
        ] {
            let chunks = utf16_scalar_chunks(text);
            assert_eq!(chunks.len(), text.chars().count());
            assert_eq!(chunks.concat(), text.encode_utf16().collect::<Vec<_>>());
            assert!(chunks.iter().all(|chunk| {
                (1..=2).contains(&chunk.len())
                    && String::from_utf16(chunk).is_ok_and(|text| text.chars().count() == 1)
            }));
        }
    }

    #[test]
    fn scalar_text_partition_keeps_surrogates_at_the_old_twenty_unit_boundary() {
        let text = "1234567890123456789🙂B";
        let chunks = utf16_scalar_chunks(text);
        assert_eq!(chunks.len(), 21);
        assert_eq!(chunks[19], vec![0xd83d, 0xde42]);
        assert_eq!(String::from_utf16(&chunks.concat()).unwrap(), text);
    }

    #[test]
    fn scalar_text_partition_is_not_grapheme_segmentation_or_normalization() {
        for (text, scalars) in [("e\u{301}", 2), ("👩\u{200d}👩\u{200d}👧\u{200d}👦", 7)] {
            let chunks = utf16_scalar_chunks(text);
            assert_eq!(chunks.len(), scalars);
            assert_eq!(String::from_utf16(&chunks.concat()).unwrap(), text);
        }
        assert_ne!(utf16_scalar_chunks("é"), utf16_scalar_chunks("e\u{301}"));
    }

    #[test]
    fn scalar_text_partition_does_not_change_old_helper_zero_limit_semantics() {
        let expected = vec![vec![65], vec![0xd83d, 0xde42], vec![66]];
        assert_eq!(utf16_chunks("A🙂B", 0), expected);
        assert_eq!(utf16_chunks("A🙂B", 1), expected);
    }
}

#[cfg(test)]
mod f27_key_constructor_memory_tests {
    use super::*;

    #[test]
    fn f27_key_constructor_memory_actual_default_pair_and_public_factory_matrix() {
        let mut reports = Vec::new();
        for text in ["A", "后", "\u{301}", "🙂", "𝄞", "👩", "\u{200d}", "💻"] {
            let units: Vec<u16> = text.encode_utf16().collect();
            let (down, up) = key_events(0, CGEventFlags::empty(), Some(&units)).unwrap();
            for (kind, event) in [(10, &down), (11, &up)] {
                let report = crate::nsevent_probe::probe_key_constructor(event, text).unwrap();
                assert_eq!(report["public_nsevent"]["constructed"]["event_type"], kind);
                assert_eq!(report["expected_utf16"], serde_json::json!(units));
                assert_eq!(report["post_calls"], 0);
                assert_eq!(report["window_created"], false);
                assert_eq!(report["receiver_effect_verified"], false);
                reports.push(report);
            }
        }
        assert_eq!(reports.len(), 16);
        println!("F27_KEY_MEMORY {}", serde_json::json!({"cases":reports}));
    }

    #[test]
    fn f27_key_constructor_memory_invalid_payloads_refused_before_factory() {
        let (down, _) = key_events(0, CGEventFlags::empty(), Some(&[65])).unwrap();
        for text in ["", "AB", "🙂🙂"] {
            assert_eq!(
                crate::nsevent_probe::probe_key_constructor(&down, text),
                Err("invalid_key_constructor_fixture")
            );
        }
        assert_eq!(
            crate::nsevent_probe::probe_key_constructor(&down, "后"),
            Err("key_probe_current_payload_differs")
        );
    }
}

#[cfg(test)]
mod f28_key_pair_source_tests {
    use super::*;
    use core_graphics::event::EventField;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventKeyboardGetUnicodeString(
            event: *const std::ffi::c_void,
            max_length: std::os::raw::c_ulong,
            actual_length: *mut std::os::raw::c_ulong,
            units: *mut u16,
        );
    }

    #[test]
    fn f28_key_pair_source_private_table_is_shared_only_with_its_own_pair() {
        let (down, up) = key_events(0, CGEventFlags::empty(), Some(&[65])).unwrap();
        let first = down.get_integer_value_field(EventField::EVENT_SOURCE_STATE_ID);
        assert_eq!(
            first,
            up.get_integer_value_field(EventField::EVENT_SOURCE_STATE_ID)
        );
        assert_ne!(first, CGEventSourceStateID::CombinedSessionState as i64);
        assert_ne!(first, CGEventSourceStateID::HIDSystemState as i64);
        let (other_down, other_up) = key_events(0, CGEventFlags::empty(), Some(&[65])).unwrap();
        let other = other_down.get_integer_value_field(EventField::EVENT_SOURCE_STATE_ID);
        assert_eq!(
            other,
            other_up.get_integer_value_field(EventField::EVENT_SOURCE_STATE_ID)
        );
        assert_ne!(first, other);
    }

    #[test]
    fn f28_key_pair_source_flags_phase_and_full_unicode_are_unchanged() {
        for flags in [
            CGEventFlags::empty(),
            CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift,
        ] {
            let units: Vec<u16> = "🙂".encode_utf16().collect();
            let (down, up) = key_events(0, flags, Some(&units)).unwrap();
            for (kind, event) in [(10, &down), (11, &up)] {
                assert_eq!(event.get_type() as u32, kind);
                assert_eq!(event.get_flags(), flags);
                assert_eq!(
                    event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE),
                    0
                );
                let mut observed = [0u16; 64];
                let mut length: std::os::raw::c_ulong = 0;
                // Quartz-only inspection: AppKit characters can enter TIS/TSM,
                // which must not race the independent F27 constructor matrix.
                unsafe {
                    CGEventKeyboardGetUnicodeString(
                        event.as_ptr().cast(),
                        64,
                        &mut length,
                        observed.as_mut_ptr(),
                    );
                }
                assert!(length <= 64);
                assert_eq!(&observed[..length as usize], units);
            }
        }
    }
}

#[cfg(test)]
mod f29_key_serialization_tests {
    use super::*;

    #[test]
    fn f29_key_serialization_default_and_factory_override_actual_memory_matrix() {
        let mut reports = Vec::new();
        for text in ["A", "后", "\u{301}", "🙂", "𝄞", "👩", "\u{200d}", "💻"] {
            let units: Vec<u16> = text.encode_utf16().collect();
            let (down, up) = key_events(0, CGEventFlags::empty(), Some(&units)).unwrap();
            for event in [&down, &up] {
                let report = crate::nsevent_probe::probe_key_constructor(event, text).unwrap();
                assert_eq!(report["default_serialized"]["independent_memory"], true);
                assert_eq!(
                    report["factory_copy_unicode_override"]["independent_copy"],
                    true
                );
                assert_eq!(
                    report["factory_copy_unicode_override"]["original_factory_quartz_unchanged"],
                    true
                );
                assert_eq!(
                    report["factory_copy_unicode_override"]["unicode_override_only"],
                    true
                );
                assert_eq!(
                    report["current"]["quartz"]["unicode_utf16"],
                    serde_json::json!(units)
                );
                assert_eq!(report["post_calls"], 0);
                assert_eq!(report["window_created"], false);
                assert_eq!(report["receiver_effect_verified"], false);
                reports.push(report);
            }
        }
        assert_eq!(reports.len(), 16);
        println!(
            "F29_KEY_SERIALIZATION {}",
            serde_json::json!({"cases":reports})
        );
    }

    #[test]
    fn f29_key_serialization_rejects_wrong_or_multiscalar_fixture_before_appkit() {
        let (down, _) = key_events(0, CGEventFlags::empty(), Some(&[65])).unwrap();
        for text in ["", "AB", "🙂🙂"] {
            assert_eq!(
                crate::nsevent_probe::probe_key_constructor(&down, text),
                Err("invalid_key_constructor_fixture")
            );
        }
        assert_eq!(
            crate::nsevent_probe::probe_key_constructor(&down, "后"),
            Err("key_probe_current_payload_differs")
        );
    }
}

#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod pid_chord_keyup_tests;
