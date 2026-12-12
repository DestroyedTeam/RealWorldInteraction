use super::*;
use core_graphics::event::EventField;

#[test]
fn pid_chord_key_events_strips_command_only_on_keyup_while_preserving_other_modifiers() {
    for (chord, expected_down, expected_up) in [
        (
            "cmd+c",
            CGEventFlags::CGEventFlagCommand,
            CGEventFlags::empty(),
        ),
        (
            "cmd+shift+]",
            CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift,
            CGEventFlags::CGEventFlagShift,
        ),
        (
            "ctrl+alt+shift+a",
            CGEventFlags::CGEventFlagControl
                | CGEventFlags::CGEventFlagAlternate
                | CGEventFlags::CGEventFlagShift,
            CGEventFlags::CGEventFlagControl
                | CGEventFlags::CGEventFlagAlternate
                | CGEventFlags::CGEventFlagShift,
        ),
        (
            "cmd+ctrl+alt+shift+f",
            CGEventFlags::CGEventFlagCommand
                | CGEventFlags::CGEventFlagControl
                | CGEventFlags::CGEventFlagAlternate
                | CGEventFlags::CGEventFlagShift,
            CGEventFlags::CGEventFlagControl
                | CGEventFlags::CGEventFlagAlternate
                | CGEventFlags::CGEventFlagShift,
        ),
        ("enter", CGEventFlags::empty(), CGEventFlags::empty()),
    ] {
        let (code, flags) = parse_chord(chord).unwrap();
        assert_eq!(flags, expected_down, "{chord} parsed flags");
        let (down, up) = pid_chord_key_events(code, flags).unwrap();
        assert_eq!(down.get_type() as u32, 10, "{chord} down type");
        assert_eq!(up.get_type() as u32, 11, "{chord} up type");
        assert_eq!(down.get_flags(), expected_down, "{chord} down flags");
        assert_eq!(up.get_flags(), expected_up, "{chord} up flags");
        assert_eq!(
            down.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE),
            i64::from(code)
        );
        assert_eq!(
            up.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE),
            i64::from(code)
        );
        assert_eq!(
            down.get_integer_value_field(EventField::EVENT_SOURCE_STATE_ID),
            up.get_integer_value_field(EventField::EVENT_SOURCE_STATE_ID),
            "{chord} down/up must share one private CGEventSource"
        );
    }
}
