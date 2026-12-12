//! Comprehensive offline contract matrix for core identity, input and lease boundaries.
use rwi_core::{ScrollDelta, device::valid_id, digest, key_names};

#[test]
fn core_digest_case_0() {
    let a = digest("".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, digest("".as_bytes()));
}

#[test]
fn core_digest_case_1() {
    let a = digest("a".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, digest("a".as_bytes()));
}

#[test]
fn core_digest_case_2() {
    let a = digest("abc".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, digest("abc".as_bytes()));
}

#[test]
fn core_digest_case_3() {
    let a = digest("unicode-中文".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, digest("unicode-中文".as_bytes()));
}

#[test]
fn core_digest_case_4() {
    let a = digest("00000000000000000000000000000000".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, digest("00000000000000000000000000000000".as_bytes()));
}

#[test]
fn core_digest_case_5() {
    let a = digest("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, digest("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx".as_bytes()));
}

#[test]
fn core_digest_case_6() {
    let a = digest(b"newline\n");
    assert_eq!(a.len(), 64);
    assert_ne!(a, digest(b"newline\\n"));
}

#[test]
fn core_digest_case_7() {
    let a = digest(b"null\0");
    assert_eq!(a.len(), 64);
    assert_ne!(a, digest(b"null\\0"));
}

#[test]
fn core_digest_case_8() {
    let a = digest("emoji🙂".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, digest("emoji🙂".as_bytes()));
}

#[test]
fn core_digest_case_9() {
    let a = digest("AaZz09_-".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, digest("AaZz09_-".as_bytes()));
}

#[test]
fn core_valid_id_positive_0() {
    assert!(valid_id("a"));
}

#[test]
fn core_valid_id_positive_1() {
    assert!(valid_id("A1"));
}

#[test]
fn core_valid_id_positive_2() {
    assert!(valid_id("device-1"));
}

#[test]
fn core_valid_id_positive_3() {
    assert!(valid_id("device_1"));
}

#[test]
fn core_valid_id_positive_4() {
    assert!(valid_id(
        "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
    ));
}

#[test]
fn core_valid_id_positive_5() {
    assert!(valid_id("0"));
}

#[test]
fn core_valid_id_positive_6() {
    assert!(valid_id("z_9"));
}

#[test]
fn core_valid_id_negative_0() {
    assert!(!valid_id(""));
}

#[test]
fn core_valid_id_negative_1() {
    assert!(!valid_id("a b"));
}

#[test]
fn core_valid_id_negative_2() {
    assert!(!valid_id("a/b"));
}
#[test]
fn core_valid_id_negative_4() {
    assert!(!valid_id("a+b"));
}

#[test]
fn core_valid_id_negative_5() {
    assert!(!valid_id("🙂"));
}
#[test]
fn core_valid_id_negative_7() {
    assert!(!valid_id("a\n"));
}
#[test]
fn core_key_aliases_normalize_modifiers_and_navigation() {
    for (input, expected) in [
        ("ctrl", "ctrl"),
        ("control", "ctrl"),
        ("cmd", "cmd"),
        ("command", "cmd"),
        ("page_up", "pageup"),
        ("pagedown", "pagedown"),
    ] {
        assert_eq!(
            key_names::canonical_key_token(input),
            Some(expected),
            "{input}"
        );
    }
}

#[test]
fn core_key_aliases_normalize_editing_keys() {
    for (input, expected) in [
        ("return", "enter"),
        ("ret", "enter"),
        ("esc", "escape"),
        ("del", "delete"),
        ("ins", "insert"),
        ("spc", "space"),
    ] {
        assert_eq!(
            key_names::canonical_key_token(input),
            Some(expected),
            "{input}"
        );
    }
}

#[test]
fn core_key_aliases_normalize_case_without_guessing_layout() {
    assert_eq!(key_names::canonical_key_token("CTRL"), Some("ctrl"));
    assert_eq!(key_names::canonical_key_token("Arrow_Left"), Some("left"));
    assert_eq!(key_names::canonical_key_token("asterisk"), None);
    assert_eq!(key_names::canonical_key_token("!"), None);
}

#[test]
fn core_key_punctuation_is_physical_and_explicit() {
    for (input, expected) in [
        ("+", "plus"),
        ("-", "minus"),
        ("=", "equal"),
        ("[", "leftbracket"),
        ("\\", "backslash"),
        (".", "period"),
    ] {
        assert_eq!(
            key_names::canonical_key_token(input),
            Some(expected),
            "{input}"
        );
    }
}

#[test]
fn core_key_function_and_letter_tokens_are_bounded() {
    assert_eq!(key_names::canonical_key_token("f1"), Some("f1"));
    assert_eq!(key_names::canonical_key_token("F20"), Some("f20"));
    assert_eq!(key_names::canonical_key_token("z"), Some("z"));
    assert_eq!(key_names::canonical_key_token("f21"), None);
}

#[test]
fn core_key_unknown_and_empty_tokens_remain_untrusted() {
    for input in ["", " ", "unknown", "cmd+v", "🙂"] {
        assert_eq!(key_names::canonical_key_token(input), None, "{input:?}");
    }
}

#[test]
fn core_keycap_labels_use_canonical_hud_names() {
    assert_eq!(key_names::keycap_label("control"), "CTRL");
    assert_eq!(key_names::keycap_label("return"), "RET");
    assert_eq!(key_names::keycap_label("page_down"), "PGDN");
    assert_eq!(key_names::keycap_label("unknown"), "UNKNOW");
}

#[test]
fn core_chord_tokens_preserve_order_and_alias_spelling() {
    assert_eq!(
        key_names::split_chord_tokens("control+shift+s").unwrap(),
        ["control", "shift", "s"]
    );
    assert_eq!(
        key_names::split_chord_tokens("cmd+v").unwrap(),
        ["cmd", "v"]
    );
}

#[test]
fn core_chord_tokens_trim_each_component() {
    assert_eq!(
        key_names::split_chord_tokens("  ctrl + a  ").unwrap(),
        ["ctrl", "a"]
    );
    assert_eq!(
        key_names::split_chord_tokens("alt + f4").unwrap(),
        ["alt", "f4"]
    );
}

#[test]
fn core_chord_tokens_support_literal_plus_key() {
    assert_eq!(key_names::split_chord_tokens("+").unwrap(), ["+"]);
    assert_eq!(
        key_names::split_chord_tokens("ctrl+shift++").unwrap(),
        ["ctrl", "shift", "+"]
    );
}

#[test]
fn core_chord_tokens_reject_empty_and_missing_components() {
    for input in ["", "   ", "ctrl+", "+a", "++", "ctrl+++", "ctrl+\n"] {
        assert_eq!(
            key_names::split_chord_tokens(input).unwrap_err().code,
            "invalid_chord",
            "{input:?}"
        );
    }
}

#[test]
fn core_chord_tokens_do_not_canonicalize_unknown_layout_symbols() {
    assert_eq!(
        key_names::split_chord_tokens("asterisk").unwrap(),
        ["asterisk"]
    );
    assert_eq!(key_names::canonical_key_token("asterisk"), None);
}

#[test]
fn core_scroll_case_0() {
    let r = ScrollDelta::new(0, -120, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_1() {
    let r = ScrollDelta::new(0, 120, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_2() {
    let r = ScrollDelta::new(120, 0, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}
