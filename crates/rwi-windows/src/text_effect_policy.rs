//! Portable pure-Rust policy and bounded state machines for Windows UIA
//! `Intent::Text` readonly `TextEffect` readback (`RWI-PROP-20261209-003`).
//!
//! Never sends, retries, or authorizes input; never serializes or logs raw text.
use rwi_core::{
    semantic_focus::EditableClass,
    text_effect::{ExpectedEdit, MAX_VALUE_BYTES, State, TextEffect, UnknownReason as Reason},
};
use std::time::Duration;

/// Soft prepare budget (ms) for Windows cross-process UIA COM reads:
/// provides >=2x headroom over `Client::MIN_TRANSACTION_TIMEOUT_MS` (50 ms)
/// while remaining strictly bounded well below UIA's 250 ms default timeout.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const PREPARE_BUDGET_MS: u64 = 100;
/// Soft post-dispatch readback budget (ms) including at most one 25 ms settle.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const READBACK_BUDGET_MS: u64 = 150;
/// Single optional readonly settle delay (ms) when the first readback observes
/// `ValueDiffersObserved` and remaining budget exceeds this threshold.
pub(crate) const SETTLE_DELAY_MS: u64 = 25;

/// Which UIA pattern family produced the initial plain-field value so post-typing
/// readback reads from the exact same coordinate/newline representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValueSource {
    ValuePattern,
    TextPattern,
}

/// Win32 `ES_PASSWORD` edit-control window style bit (`0x0020`) used for
/// optional same-process `Edit`/`RichEdit*` defense-in-depth (`P3-016`).
pub(crate) const WIN32_ES_PASSWORD: u32 = 0x0020;
/// Win32 `EM_GETPASSWORDCHAR` edit-control message (`0x00D2`) used to detect
/// runtime-masked password edits (`EM_SETPASSWORDCHAR`) in addition to `ES_PASSWORD`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const WIN32_EM_GETPASSWORDCHAR: u32 = 0x00D2;

/// Decode `(raw_style, last_error)` after `SetLastError(0); GetWindowLongW(h, GWL_STYLE)`.
/// Returns `None` on Win32 error (`raw_style == 0 && last_error != 0`) so callers fail closed.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn decode_win32_window_style(raw_style: i32, last_error: u32) -> Option<u32> {
    if raw_style == 0 && last_error != 0 {
        None
    } else {
        Some(raw_style as u32)
    }
}

/// Returns `true` when a Win32 `Edit`/`RichEdit*` `GWL_STYLE` has `ES_PASSWORD`
/// set. Only consulted when a same-process native text child HWND exists.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn has_win32_es_password_style(style: u32) -> bool {
    (style & WIN32_ES_PASSWORD) != 0
}

/// Fail-closed sensitivity verdict for one probed same-process Win32 `Edit`/`RichEdit*` HWND:
/// - `style_read == None` (`GetWindowLongW` returned 0 with nonzero `GetLastError`) -> sensitive;
/// - `style & ES_PASSWORD != 0` -> sensitive;
/// - `password_char_read == None` (`SendMessageTimeoutW(EM_GETPASSWORDCHAR)` failed/timed out) -> sensitive;
/// - `password_char != 0` (runtime `EM_SETPASSWORDCHAR` mask active) -> sensitive.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn win32_edit_is_sensitive(
    style_read: Option<u32>,
    password_char_read: Option<usize>,
) -> bool {
    match style_read {
        None => true,
        Some(style) if has_win32_es_password_style(style) => true,
        Some(_) => match password_char_read {
            None => true,
            Some(ch) => ch != 0,
        },
    }
}

/// Returns `true` if any probed same-process Win32 `Edit`/`RichEdit*` HWND
/// (the element's direct HWND or its adjacent child/parent `Edit` HWND) is
/// password-masked or fails its style/mask query (`AUDIT-20261213-005` B2).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn any_win32_text_hwnd_is_sensitive(
    probes: impl IntoIterator<Item = (Option<u32>, Option<usize>)>,
) -> bool {
    probes.into_iter().any(|(style_read, password_char_read)| {
        win32_edit_is_sensitive(style_read, password_char_read)
    })
}

/// Fail-closed wrapper over `any_win32_text_hwnd_is_sensitive`: if live HWND
/// discovery itself fails (`None` — e.g. COM error on `CurrentNativeWindowHandle`
/// or `client.related`, or unreadable class on a non-null HWND), treat the target
/// as sensitive rather than failing open (`AUDIT-20261213-005`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn win32_hwnd_discovery_is_sensitive(
    probes: Option<impl IntoIterator<Item = (Option<u32>, Option<usize>)>>,
) -> bool {
    match probes {
        None => true,
        Some(iter) => any_win32_text_hwnd_is_sensitive(iter),
    }
}

/// Strictly fail-closed gate: only `EditableClass::PlainEditable` may proceed
/// to value/selection readback. Passwords (`Secure`), non-text controls,
/// read-only fields, and unknown controls refuse with `NotPlainField`.
pub(crate) fn require_plain_editable_class(
    class: EditableClass,
) -> std::result::Result<(), Reason> {
    if class == EditableClass::PlainEditable {
        Ok(())
    } else {
        Err(Reason::NotPlainField)
    }
}

/// Validate a UTF-16 `(location, length)` selection against a bounded `before`
/// value, ensuring no overflow, no out-of-bounds offset, and no `MAX_VALUE_BYTES`
/// violation.
pub(crate) fn validate_utf16_selection(
    before: &str,
    location: u64,
    length: u64,
) -> std::result::Result<(u64, u64), Reason> {
    if before.len() > MAX_VALUE_BYTES {
        return Err(Reason::ValueTooLarge);
    }
    let total = before.encode_utf16().count() as u64;
    let end = location
        .checked_add(length)
        .ok_or(Reason::InvalidUtf16Range)?;
    if end > total {
        return Err(Reason::InvalidUtf16Range);
    }
    Ok((location, length))
}

/// Bracketed prepare check: reads `(before, selection, source)` twice to detect
/// pre-dispatch drift, without claiming OS atomicity.
pub(crate) fn bracketed_prepare<S: Copy + PartialEq>(
    text: &str,
    mut read_pair: impl FnMut() -> std::result::Result<(String, (u64, u64), S), Reason>,
) -> std::result::Result<(ExpectedEdit, S), Reason> {
    let (before1, sel1, src1) = read_pair()?;
    let (before2, sel2, src2) = read_pair()?;
    if before1 != before2 || sel1 != sel2 || src1 != src2 {
        return Err(Reason::ReadbackUnavailable);
    }
    let validated = validate_utf16_selection(&before1, sel1.0, sel1.1)?;
    let expected = ExpectedEdit::new(&before1, Some(validated), text)?;
    Ok((expected, src1))
}

/// Resolve the final `TextEffect` from a prepared witness outcome and dispatch
/// completion flag. Preserves explicit pre-dispatch `NotPlainField` refusal even
/// when password guards subsequently block `SendInput` (zero input sent).
pub(crate) fn resolve_text_effect<W>(
    attempt: std::result::Result<W, Reason>,
    dispatch_complete: bool,
    finish: impl FnOnce(W) -> TextEffect,
) -> TextEffect {
    match attempt {
        Err(Reason::NotPlainField) => TextEffect::unknown(Reason::NotPlainField),
        Err(reason) if dispatch_complete => TextEffect::unknown(reason),
        Err(_) => TextEffect::unknown(Reason::DispatchIncomplete),
        Ok(_) if !dispatch_complete => TextEffect::unknown(Reason::DispatchIncomplete),
        Ok(witness) => finish(witness),
    }
}

/// Execute bounded post-dispatch readback with at most ONE readonly `25 ms`
/// settle pause when the first sample observes `ValueDiffersObserved` and
/// remaining budget strictly exceeds `SETTLE_DELAY_MS`. Never retries input.
pub(crate) fn finish_readback_with(
    expected: &ExpectedEdit,
    mut sample_once: impl FnMut() -> TextEffect,
    mut remaining: impl FnMut() -> Duration,
    mut checkpoint_ok: impl FnMut() -> bool,
    mut sleep: impl FnMut(Duration),
) -> TextEffect {
    let first = sample_once();
    let settle = Duration::from_millis(SETTLE_DELAY_MS);
    if first.state != State::ValueDiffersObserved || remaining() <= settle {
        return first;
    }
    if !checkpoint_ok() {
        return expected.sample(Err(Reason::ReadbackUnavailable));
    }
    sleep(settle);
    sample_once()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_editable_gate_rejects_password_and_non_plain_classes() {
        const {
            assert!(PREPARE_BUDGET_MS == 100);
            assert!(READBACK_BUDGET_MS == 150);
            assert!(SETTLE_DELAY_MS == 25);
        }
        assert!(require_plain_editable_class(EditableClass::PlainEditable).is_ok());
        for rejected in [
            EditableClass::Secure,
            EditableClass::NotText,
            EditableClass::PlainReadOnly,
            EditableClass::Unknown,
        ] {
            assert_eq!(
                require_plain_editable_class(rejected),
                Err(Reason::NotPlainField),
                "{rejected:?}"
            );
        }
    }

    #[test]
    fn bracketed_prepare_detects_drift_and_computes_expected_utf16_edit() {
        let mut calls = 0;
        let (expected, src) = bracketed_prepare("世界", || {
            calls += 1;
            Ok(("hello 🙂!".to_owned(), (6, 2), ValueSource::TextPattern))
        })
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(src, ValueSource::TextPattern);
        let effect = expected.sample(Ok("hello 世界!"));
        assert_eq!(effect.state, State::ValueMatchesExpected);
        assert_eq!(effect.expected_utf16_units, Some(9));
        assert_eq!(effect.observed_utf16_units, Some(9));

        // Drift between the two bracketed reads fails closed.
        let mut step = 0;
        let drift = bracketed_prepare("a", || {
            step += 1;
            Ok((
                if step == 1 { "x".into() } else { "xy".into() },
                (1, 0),
                ValueSource::ValuePattern,
            ))
        });
        assert_eq!(drift.err(), Some(Reason::ReadbackUnavailable));

        // Out-of-bounds UTF-16 selection fails closed.
        assert_eq!(
            validate_utf16_selection("abc", 2, 5),
            Err(Reason::InvalidUtf16Range)
        );
    }

    #[test]
    fn finish_readback_settles_at_most_once_and_respects_budget_and_checkpoint() {
        let expected = ExpectedEdit::new("ab", Some((2, 0)), "cd").unwrap();

        // Fast-path match: zero sleep, 1 read.
        let mut reads = 0;
        let mut sleeps = 0;
        let matched = finish_readback_with(
            &expected,
            || {
                reads += 1;
                expected.sample(Ok("abcd"))
            },
            || Duration::from_millis(70),
            || true,
            |_| sleeps += 1,
        );
        assert_eq!(matched.state, State::ValueMatchesExpected);
        assert_eq!((reads, sleeps), (1, 0));

        // Delayed app update: 1 settle sleep of 25ms, then match.
        let mut reads = 0;
        let mut sleeps = Vec::new();
        let settled = finish_readback_with(
            &expected,
            || {
                reads += 1;
                if reads == 1 {
                    expected.sample(Ok("ab"))
                } else {
                    expected.sample(Ok("abcd"))
                }
            },
            || Duration::from_millis(60),
            || true,
            |d| sleeps.push(d),
        );
        assert_eq!(settled.state, State::ValueMatchesExpected);
        assert_eq!(reads, 2);
        assert_eq!(sleeps, vec![Duration::from_millis(SETTLE_DELAY_MS)]);

        // Remaining budget <= 25ms: no settle sleep, return first mismatch.
        let mut reads = 0;
        let mut sleeps = 0;
        let expired = finish_readback_with(
            &expected,
            || {
                reads += 1;
                expected.sample(Ok("ab"))
            },
            || Duration::from_millis(25),
            || true,
            |_| sleeps += 1,
        );
        assert_eq!(expired.state, State::ValueDiffersObserved);
        assert_eq!((reads, sleeps), (1, 0));

        // Failed checkpoint before settle returns ReadbackUnavailable without sleeping.
        let mut sleeps = 0;
        let cancelled = finish_readback_with(
            &expected,
            || expected.sample(Ok("ab")),
            || Duration::from_millis(60),
            || false,
            |_| sleeps += 1,
        );
        assert_eq!(cancelled.state, State::Unknown);
        assert_eq!(cancelled.reason, Some(Reason::ReadbackUnavailable));
        assert_eq!(sleeps, 0);
    }

    #[test]
    fn resolve_text_effect_preserves_not_plain_field_and_dispatch_incomplete() {
        let pw = resolve_text_effect::<()>(Err(Reason::NotPlainField), false, |_| {
            unreachable!("not called")
        });
        assert_eq!(pw.state, State::Unknown);
        assert_eq!(pw.reason, Some(Reason::NotPlainField));

        let inc = resolve_text_effect(Ok(()), false, |_| unreachable!("not called"));
        assert_eq!(inc.state, State::Unknown);
        assert_eq!(inc.reason, Some(Reason::DispatchIncomplete));

        let pre_err = resolve_text_effect::<()>(Err(Reason::SelectionUnknown), true, |_| {
            unreachable!("not called")
        });
        assert_eq!(pre_err.reason, Some(Reason::SelectionUnknown));
    }

    #[test]
    fn win32_es_password_and_mask_char_policy_fails_closed_without_false_positives() {
        const {
            assert!(WIN32_ES_PASSWORD == 0x0020);
            assert!(WIN32_EM_GETPASSWORDCHAR == 0x00D2);
        }
        assert!(has_win32_es_password_style(WIN32_ES_PASSWORD));
        assert!(has_win32_es_password_style(0x5001_0020));
        assert!(!has_win32_es_password_style(0));
        // Typical Win32 multiline RichEdit/Notepad style bits (ES_MULTILINE|ES_AUTOVSCROLL|ES_AUTOHSCROLL|ES_WANTRETURN).
        assert!(!has_win32_es_password_style(0x5020_10C4));

        // GetWindowLongW error decoding (SetLastError(0) + GetLastError() != 0 -> None).
        assert_eq!(decode_win32_window_style(0, 1400), None);
        assert_eq!(decode_win32_window_style(0, 5), None);
        assert_eq!(decode_win32_window_style(0, 0), Some(0));
        assert_eq!(
            decode_win32_window_style(0x8000_0020_u32 as i32, 0),
            Some(0x8000_0020)
        );
        assert_eq!(
            decode_win32_window_style(0x5020_10C4_u32 as i32, 0),
            Some(0x5020_10C4)
        );

        // Single-HWND fail-closed matrix.
        assert!(win32_edit_is_sensitive(None, Some(0)));
        assert!(win32_edit_is_sensitive(Some(0x5001_0020), Some(0)));
        assert!(win32_edit_is_sensitive(Some(0x5020_10C4), None));
        assert!(win32_edit_is_sensitive(Some(0x5020_10C4), Some(0x25CF)));
        assert!(win32_edit_is_sensitive(Some(0x5020_10C4), Some(0x002A)));
        assert!(!win32_edit_is_sensitive(Some(0x5020_10C4), Some(0)));
        assert!(!win32_edit_is_sensitive(Some(0), Some(0)));

        // Multi-candidate (direct + adjacent child/parent HWND) policy.
        assert!(!any_win32_text_hwnd_is_sensitive([]));
        assert!(!any_win32_text_hwnd_is_sensitive([
            (Some(0x5020_10C4), Some(0)),
            (Some(0x5001_0080), Some(0)),
        ]));
        assert!(any_win32_text_hwnd_is_sensitive([
            (Some(0x5001_0080), Some(0)),
            (Some(0x5001_0020), Some(0)),
        ]));
        assert!(any_win32_text_hwnd_is_sensitive([
            (Some(0x5001_0080), Some(0)),
            (None, Some(0)),
        ]));
        assert!(any_win32_text_hwnd_is_sensitive([
            (Some(0x5001_0080), Some(0)),
            (Some(0x5001_0080), Some(0x25CF)),
        ]));
        assert!(any_win32_text_hwnd_is_sensitive([
            (Some(0x5001_0080), Some(0)),
            (Some(0x5001_0080), None),
        ]));

        // Discovery failure (`None`) or budget exhaustion (`(None, None)`) must fail closed.
        assert!(win32_hwnd_discovery_is_sensitive(
            None::<[(Option<u32>, Option<usize>); 0]>
        ));
        assert!(!win32_hwnd_discovery_is_sensitive(Some(
            [] as [(Option<u32>, Option<usize>); 0]
        )));
        assert!(!win32_hwnd_discovery_is_sensitive(Some([(
            Some(0x5020_10C4),
            Some(0),
        )])));
        assert!(win32_hwnd_discovery_is_sensitive(Some([
            (Some(0x5020_10C4), Some(0)),
            (None, None),
        ])));
    }
}
