use super::*;

#[test]
fn encoded_batches_are_balanced_and_no_clipboard_or_focus_api_is_needed() {
    let (unicode, cleanup) = events(&Batch::Unicode(vec![0xd83e, 0xdd80]), [0., 0.]).unwrap();
    assert_eq!(unicode.len(), 4);
    assert_eq!(cleanup.len(), 2);
    assert_eq!(unsafe { unicode[0].Anonymous.ki.wVk }.0, 0);
    assert_eq!(
        unsafe { unicode[1].Anonymous.ki.dwFlags },
        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
    );
    let (chord, cleanup) = events(&Batch::Chord(vec![0x11, 0x53]), [0., 0.]).unwrap();
    assert_eq!(chord.len(), 4);
    assert_eq!(cleanup.len(), 2);
    assert_eq!(unsafe { chord[2].Anonymous.ki.wVk }.0, 0x53);
    assert_eq!(unsafe { chord[3].Anonymous.ki.wVk }.0, 0x11);
    let (shell, cleanup) = events(&Batch::Chord(vec![0x5b, 0x45]), [0., 0.]).unwrap();
    assert_eq!(shell.len(), 4);
    assert_eq!(cleanup.len(), 2);
    assert_eq!(
        unsafe { shell[0].Anonymous.ki.dwFlags },
        KEYEVENTF_EXTENDEDKEY
    );
    assert_eq!(
        unsafe { shell[3].Anonymous.ki.dwFlags },
        KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
    );
}

#[test]
fn move_modifier_click_and_horizontal_wheel_encode_balanced_win32_inputs() {
    let _ = Batch::Move;
    // Smoke-check move_to flags via mouse helper without requiring live display metrics.
    let m = mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        0,
        100,
        200,
    );
    assert_eq!(m.r#type, INPUT_MOUSE);
    let flags = unsafe { m.Anonymous.mi.dwFlags };
    assert!(flags.contains(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK));
    assert!(!flags.contains(MOUSEEVENTF_LEFTDOWN));
    assert!(!flags.contains(MOUSEEVENTF_RIGHTDOWN));

    let (mod_ev, mod_rel) = encode_batch(
        &Batch::Click {
            right: false,
            modifiers: vec![0x5b, 0x11, 0x10],
        },
        Some(m),
    );
    assert_eq!(mod_ev.len(), 9);
    assert_eq!(mod_rel.len(), 4);
    assert_eq!(unsafe { mod_ev[1].Anonymous.ki.wVk }.0, 0x5b);
    assert_eq!(
        unsafe { mod_ev[1].Anonymous.ki.dwFlags },
        KEYEVENTF_EXTENDEDKEY
    );
    assert_eq!(
        unsafe { mod_rel[0].Anonymous.mi.dwFlags },
        MOUSEEVENTF_LEFTUP
    );
    assert_eq!(unsafe { mod_rel[1].Anonymous.ki.wVk }.0, 0x10);
    assert_eq!(unsafe { mod_rel[2].Anonymous.ki.wVk }.0, 0x11);
    assert_eq!(unsafe { mod_rel[3].Anonymous.ki.wVk }.0, 0x5b);
    assert_eq!(
        unsafe { mod_rel[3].Anonymous.ki.dwFlags },
        KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
    );

    let (hw, hw_rel) = encode_batch(
        &Batch::Wheel {
            delta_x: -240,
            delta_y: 120,
        },
        Some(m),
    );
    assert_eq!(hw.len(), 3);
    assert!(hw_rel.is_empty());
    assert_eq!(unsafe { hw[1].Anonymous.mi.dwFlags }, MOUSEEVENTF_WHEEL);
    assert_eq!(unsafe { hw[1].Anonymous.mi.mouseData }, 120u32);
    assert_eq!(unsafe { hw[2].Anonymous.mi.dwFlags }, MOUSEEVENTF_HWHEEL);
    assert_eq!(unsafe { hw[2].Anonymous.mi.mouseData }, (-240i32) as u32);
}
