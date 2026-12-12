//! Bounded keyboard chord parsing backed by `rwi_core::key_names`; desktop policy is supplied by the native backend.
use rwi_core::{Result, fault, key_names};

#[cfg(test)]
pub(super) fn chord(value: &str) -> Result<Vec<u16>> {
    chord_with_policy(value, false)
}

fn canonical_windows_vk(canonical: &str, desktop_keys: bool) -> Option<u16> {
    match canonical {
        "win" | "cmd" if desktop_keys => Some(0x5b),
        "enter" => Some(0x0d),
        "tab" => Some(0x09),
        "escape" => Some(0x1b),
        "space" => Some(0x20),
        "backspace" => Some(0x08),
        "delete" => Some(0x2e),
        "insert" => Some(0x2d),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "minus" => Some(0xbd),
        "equal" => Some(0xbb),
        // Physical KeypadPlus (`VK_ADD`), unambiguous across keyboard layouts (matches macOS kVK_ANSI_KeypadPlus).
        "plus" => Some(0x6b),
        "leftbracket" => Some(0xdb),
        "rightbracket" => Some(0xdd),
        "semicolon" => Some(0xba),
        "quote" => Some(0xde),
        "backslash" => Some(0xdc),
        "comma" => Some(0xbc),
        "period" => Some(0xbe),
        "slash" => Some(0xbf),
        "grave" => Some(0xc0),
        s if s.strip_prefix('f').is_some_and(|n| {
            !n.starts_with('0') && n.parse::<u16>().is_ok_and(|n| (1..=20).contains(&n))
        }) =>
        {
            Some(0x70 + s[1..].parse::<u16>().expect("validated function key") - 1)
        }
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
            Some(u16::from(s.as_bytes()[0].to_ascii_uppercase()))
        }
        _ => None,
    }
}

fn windows_extended_function_vk(raw: &str) -> Option<u16> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "f21" => Some(0x84),
        "f22" => Some(0x85),
        "f23" => Some(0x86),
        "f24" => Some(0x87),
        _ => None,
    }
}

pub(super) fn chord_with_policy(value: &str, desktop_keys: bool) -> Result<Vec<u16>> {
    let parts = key_names::split_chord_tokens(value)?;
    if parts.is_empty() || parts.len() > 5 {
        return Err(fault(
            "unsupported_chord",
            "Use nonduplicate Ctrl/Alt/Shift modifiers plus one key; Win and desktop switching require desktop policy.",
        ));
    }
    let mut keys = Vec::new();
    for part in &parts[..parts.len() - 1] {
        let key = match key_names::canonical_key_token(part) {
            Some("ctrl") => 0x11,
            Some("alt") => 0x12,
            Some("shift") => 0x10,
            Some("win" | "cmd") if desktop_keys => 0x5b,
            _ => {
                return Err(fault(
                    "unsupported_chord",
                    "Unknown modifier or desktop shortcut outside desktop policy.",
                ));
            }
        };
        if keys.contains(&key) {
            return Err(fault(
                "unsupported_chord",
                "Duplicate modifiers are rejected.",
            ));
        }
        keys.push(key);
    }
    let last_raw = parts.last().expect("nonempty chord tokens");
    let key = key_names::canonical_key_token(last_raw)
        .and_then(|canonical| canonical_windows_vk(canonical, desktop_keys))
        .or_else(|| windows_extended_function_vk(last_raw))
        .ok_or_else(|| {
            fault(
                "unsupported_chord",
                "Supported: letters/digits, Enter/Tab/Escape/Space, editing/navigation keys (including Insert), KeypadPlus, F1..F24.",
            )
        })?;
    // Secure attention (Ctrl+Alt+Delete) and workstation lock (Win+L) are never
    // SendInput. Ordinary shell/window switching is available only under desktop
    // policy; reobserve after the one balanced chord.
    if (key == 0x2e && keys.contains(&0x11) && keys.contains(&0x12))
        || (key == 0x4c && keys.contains(&0x5b))
        || (!desktop_keys
            && ((key == 0x09 && keys.contains(&0x12)) || (key == 0x1b && keys.contains(&0x11))))
        || keys.contains(&key)
    {
        return Err(fault(
            "unsupported_chord",
            "Secure attention, workstation lock (Win+L), duplicate keys, or desktop switching outside desktop policy are unsupported.",
        ));
    }
    keys.push(key);
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::chord_with_policy;

    #[test]
    fn hotkey_chord_aliases_preserve_desktop_policy_and_reject_secure_attention() {
        assert_eq!(
            chord_with_policy("Control+Shift+S", true).unwrap(),
            vec![0x11, 0x10, 0x53]
        );
        assert_eq!(
            chord_with_policy("Super+Shift+Space", true).unwrap(),
            vec![0x5b, 0x10, 0x20]
        );
        assert_eq!(
            chord_with_policy("Windows+E", true).unwrap(),
            vec![0x5b, 0x45]
        );
        assert_eq!(chord_with_policy("Esc", true).unwrap(), vec![0x1b]);
        assert_eq!(chord_with_policy("Return", true).unwrap(), vec![0x0d]);
        for (input, expected) in [
            ("[", vec![0xdb]),
            ("]", vec![0xdd]),
            ("-", vec![0xbd]),
            ("=", vec![0xbb]),
            ("equal", vec![0xbb]),
            ("+", vec![0x6b]),
            ("plus", vec![0x6b]),
            ("numpad_add", vec![0x6b]),
            ("Ctrl++", vec![0x11, 0x6b]),
            ("Ctrl+Shift++", vec![0x11, 0x10, 0x6b]),
            ("Ctrl+]", vec![0x11, 0xdd]),
            ("ForwardDelete", vec![0x2e]),
            ("Del", vec![0x2e]),
            ("forward_delete", vec![0x2e]),
            ("Insert", vec![0x2d]),
            ("Ins", vec![0x2d]),
            ("Ctrl+Insert", vec![0x11, 0x2d]),
            ("Shift+Ins", vec![0x10, 0x2d]),
            ("Page_Up", vec![0x21]),
            ("PgUp", vec![0x21]),
            ("Page_Down", vec![0x22]),
            ("PgDn", vec![0x22]),
            ("Arrow_Left", vec![0x25]),
            ("Arrow_Up", vec![0x26]),
            ("Arrow_Right", vec![0x27]),
            ("Arrow_Down", vec![0x28]),
            ("Option+Arrow_Right", vec![0x12, 0x27]),
            ("F13", vec![0x7c]),
            ("F20", vec![0x83]),
            ("F21", vec![0x84]),
            ("F24", vec![0x87]),
        ] {
            assert_eq!(
                chord_with_policy(input, false).unwrap(),
                expected,
                "{input}"
            );
        }
        // Desktop policy guards & secure attention rejection hold across all aliases.
        for rejected in [
            "Super+E",
            "Windows+E",
            "Win+E",
            "Meta+E",
            "Cmd+E",
            "Win",
            "Option+Tab",
            "Control+Esc",
            "Ctrl+Alt+Delete",
            "Control+Alt+Del",
            "Ctrl+Option+Forward_Delete",
            "Ctrl+Ctrl+A",
            "asterisk",
            "*",
            "!",
            "?",
            "_",
            "f0",
            "f25",
            "",
            "Ctrl+",
            "++",
        ] {
            assert!(
                chord_with_policy(rejected, false).is_err(),
                "must reject {rejected:?} without desktop_keys"
            );
        }
        for rejected_even_with_desktop in [
            "Ctrl+Alt+Delete",
            "Control+Alt+Del",
            "Ctrl+Option+Forward_Delete",
            "Win+L",
            "Windows+L",
            "Super+L",
            "Meta+L",
            "Cmd+L",
            "LWin+L",
            "RWin+L",
            "lwin+l",
            "rwin+l",
            "Win+Shift+l",
            "Win+Cmd+E",
            "Win+Win",
            "asterisk",
            "*",
            "Ctrl",
            "Alt",
            "Shift",
        ] {
            let err = chord_with_policy(rejected_even_with_desktop, true)
                .expect_err("must reject forbidden chord even with desktop_keys");
            assert_eq!(
                err.code, "unsupported_chord",
                "must reject {rejected_even_with_desktop:?} with unsupported_chord"
            );
        }
    }
}
