//! Portable physical key and chord normalization shared across platforms (`PROP-008`).
//!
//! Normalizes unambiguous physical key aliases (`page_down`, `pgdn`, `arrow_left`,
//! `del`, `plus`, `ins`, `cmd++`, `f13`..`f20`, etc.) into canonical names while
//! refusing layout-dependent shifted symbols (such as `asterisk`, `*`, `!`, `?`, `_`).
use crate::{Result, fault};

/// Split a key-chord string on `+` while preserving trailing physical `+` chords
/// such as `"+"`, `"cmd++"`, and `"ctrl+shift++"`. Rejects empty tokens (`""`,
/// `"cmd+"`, `"+a"`, `"++"`).
pub fn split_chord_tokens(chord: &str) -> Result<Vec<String>> {
    let trimmed = chord.trim();
    if trimmed.is_empty() {
        return Err(fault("invalid_chord", "Chord contains no key."));
    }
    if trimmed == "+" {
        return Ok(vec!["+".into()]);
    }
    let (prefix, trailing_plus) = if let Some(rest) = trimmed.strip_suffix("++") {
        (rest, true)
    } else {
        (trimmed, false)
    };
    let mut tokens = Vec::new();
    for part in prefix.split('+') {
        let token = part.trim();
        if token.is_empty() {
            return Err(fault("invalid_chord", "Chord contains an empty key token."));
        }
        tokens.push(token.to_owned());
    }
    if trailing_plus {
        tokens.push("+".into());
    }
    Ok(tokens)
}

/// Normalize one chord token to its canonical portable physical key or modifier name.
/// Returns `None` for unknown or layout-dependent shifted symbols (never guesses
/// keyboard-layout Shift mappings like `asterisk` -> `Shift+8`).
pub fn canonical_key_token(token: &str) -> Option<&'static str> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed {
        "+" => return Some("plus"),
        "-" => return Some("minus"),
        "=" => return Some("equal"),
        "[" => return Some("leftbracket"),
        "]" => return Some("rightbracket"),
        "'" => return Some("quote"),
        ";" => return Some("semicolon"),
        "\\" => return Some("backslash"),
        "," => return Some("comma"),
        "." => return Some("period"),
        "/" => return Some("slash"),
        "`" => return Some("grave"),
        _ => {}
    }
    let lower = trimmed.to_ascii_lowercase();
    let canonical = match lower.as_str() {
        // Modifiers
        "cmd" | "command" | "super" | "meta" => "cmd",
        "win" | "windows" => "win",
        "shift" => "shift",
        "ctrl" | "control" => "ctrl",
        "alt" | "option" | "opt" => "alt",
        // Letters
        "a" => "a",
        "b" => "b",
        "c" => "c",
        "d" => "d",
        "e" => "e",
        "f" => "f",
        "g" => "g",
        "h" => "h",
        "i" => "i",
        "j" => "j",
        "k" => "k",
        "l" => "l",
        "m" => "m",
        "n" => "n",
        "o" => "o",
        "p" => "p",
        "q" => "q",
        "r" => "r",
        "s" => "s",
        "t" => "t",
        "u" => "u",
        "v" => "v",
        "w" => "w",
        "x" => "x",
        "y" => "y",
        "z" => "z",
        // Digits
        "0" => "0",
        "1" => "1",
        "2" => "2",
        "3" => "3",
        "4" => "4",
        "5" => "5",
        "6" => "6",
        "7" => "7",
        "8" => "8",
        "9" => "9",
        // Unshifted punctuation & KeypadPlus
        "equal" | "equals" => "equal",
        "plus" | "add" | "kp_add" | "keypad_plus" | "keypadplus" | "numpad_add" | "numpadadd" => {
            "plus"
        }
        "minus" | "hyphen" => "minus",
        "leftbracket" | "left_bracket" | "left-bracket" | "lbracket" => "leftbracket",
        "rightbracket" | "right_bracket" | "right-bracket" | "rbracket" => "rightbracket",
        "quote" | "apostrophe" => "quote",
        "semicolon" => "semicolon",
        "backslash" => "backslash",
        "comma" => "comma",
        "slash" | "forwardslash" | "forward_slash" | "forward-slash" => "slash",
        "period" | "dot" => "period",
        "grave" | "backquote" | "backtick" => "grave",
        // Editing & Navigation
        "enter" | "return" | "ret" => "enter",
        "tab" => "tab",
        "space" | "spacebar" | "spc" => "space",
        "backspace" | "bksp" => "backspace",
        "escape" | "esc" => "escape",
        "delete" | "del" | "forwarddelete" | "forward_delete" | "forward-delete" => "delete",
        "insert" | "ins" => "insert",
        "home" => "home",
        "end" => "end",
        "pageup" | "page_up" | "page-up" | "pgup" | "pg_up" => "pageup",
        "pagedown" | "page_down" | "page-down" | "pgdn" | "pg_dn" | "pgdown" | "pg_down" => {
            "pagedown"
        }
        "left" | "arrowleft" | "arrow_left" | "arrow-left" => "left",
        "right" | "arrowright" | "arrow_right" | "arrow-right" => "right",
        "up" | "arrowup" | "arrow_up" | "arrow-up" => "up",
        "down" | "arrowdown" | "arrow_down" | "arrow-down" => "down",
        // Function keys F1..=F20
        "f1" => "f1",
        "f2" => "f2",
        "f3" => "f3",
        "f4" => "f4",
        "f5" => "f5",
        "f6" => "f6",
        "f7" => "f7",
        "f8" => "f8",
        "f9" => "f9",
        "f10" => "f10",
        "f11" => "f11",
        "f12" => "f12",
        "f13" => "f13",
        "f14" => "f14",
        "f15" => "f15",
        "f16" => "f16",
        "f17" => "f17",
        "f18" => "f18",
        "f19" => "f19",
        "f20" => "f20",
        _ => return None,
    };
    Some(canonical)
}

/// Compact uppercase keycap label for Live View HUD pills.
pub fn keycap_label(token: &str) -> String {
    match canonical_key_token(token) {
        Some("cmd") => "CMD".into(),
        Some("win") => "WIN".into(),
        Some("ctrl") => "CTRL".into(),
        Some("alt") => "ALT".into(),
        Some("shift") => "SHFT".into(),
        Some("enter") => "RET".into(),
        Some("escape") => "ESC".into(),
        Some("backspace") => "BKSP".into(),
        Some("delete") => "DEL".into(),
        Some("insert") => "INS".into(),
        Some("space") => "SPC".into(),
        Some("pageup") => "PGUP".into(),
        Some("pagedown") => "PGDN".into(),
        Some("plus") => "+".into(),
        Some("minus") => "-".into(),
        Some("equal") => "=".into(),
        Some("leftbracket") => "[".into(),
        Some("rightbracket") => "]".into(),
        Some(other) => other
            .chars()
            .take(6)
            .collect::<String>()
            .to_ascii_uppercase(),
        None => token
            .trim()
            .chars()
            .take(6)
            .collect::<String>()
            .to_ascii_uppercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_chord_tokens_handles_plus_chords_and_rejects_malformed() {
        assert_eq!(split_chord_tokens("+").unwrap(), vec!["+"]);
        assert_eq!(split_chord_tokens("cmd++").unwrap(), vec!["cmd", "+"]);
        assert_eq!(
            split_chord_tokens("ctrl+shift++").unwrap(),
            vec!["ctrl", "shift", "+"]
        );
        assert_eq!(
            split_chord_tokens("cmd + shift + page_down").unwrap(),
            vec!["cmd", "shift", "page_down"]
        );
        for bad in ["", "   ", "cmd+", "+a", "++", "cmd+++", "cmd+\n"] {
            assert_eq!(
                split_chord_tokens(bad).unwrap_err().code,
                "invalid_chord",
                "expected invalid_chord for {bad:?}"
            );
        }
    }

    #[test]
    fn canonical_key_token_normalizes_unambiguous_aliases_and_rejects_shifted_symbols() {
        for (input, expected) in [
            ("page_down", "pagedown"),
            ("page-down", "pagedown"),
            ("pgdn", "pagedown"),
            ("pgdown", "pagedown"),
            ("page_up", "pageup"),
            ("pgup", "pageup"),
            ("arrow_left", "left"),
            ("arrow-right", "right"),
            ("ArrowUp", "up"),
            ("arrow_down", "down"),
            ("del", "delete"),
            ("forward_delete", "delete"),
            ("ins", "insert"),
            ("insert", "insert"),
            ("+", "plus"),
            ("plus", "plus"),
            ("keypad_plus", "plus"),
            ("numpad_add", "plus"),
            ("ret", "enter"),
            ("bksp", "backspace"),
            ("opt", "alt"),
            ("f13", "f13"),
            ("f20", "f20"),
        ] {
            assert_eq!(canonical_key_token(input), Some(expected), "{input}");
        }
        // Layout-dependent shifted symbols and unsupported keys MUST return None.
        for rejected in [
            "asterisk",
            "*",
            "exclamation",
            "!",
            "?",
            "@",
            "#",
            "$",
            "%",
            "^",
            "&",
            "(",
            ")",
            "_",
            "underscore",
            "colon",
            ":",
            "tilde",
            "~",
            "f21",
        ] {
            assert_eq!(
                canonical_key_token(rejected),
                None,
                "must reject layout-dependent or unknown key {rejected:?}"
            );
        }
    }
}
