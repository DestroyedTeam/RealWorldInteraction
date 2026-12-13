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

/// Returns `true` when a UIA control type (`Edit = 50004`, `Document = 50030`,
/// or unknown `None`) may wrap a child Win32 `Edit`/`RichEdit*` HWND (`rel = 0`).
/// Non-text containers (`Window`, `Pane`, `Group`, `Button`, ...) return `false`
/// so a login dialog/pane whose first child is a password `Edit` is not falsely
/// classified as sensitive (`RWI-TICKET-20261213-009`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn win32_control_may_wrap_child_edit(control_type: Option<i32>) -> bool {
    matches!(control_type, Some(50004 | 50030) | None)
}

/// Outcome of inspecting one live UIA element's `CurrentNativeWindowHandle` for
/// a same-PID Win32 `Edit`/`RichEdit*` HWND (`RWI-TICKET-20261213-009`).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Win32HwndInspection<H> {
    /// Windowless control (`HWND(0)`), foreign-PID HWND, or non-Edit/RichEdit class.
    NotWin32Text,
    /// Verified same-PID `Edit` / `RichEdit*` HWND.
    TextHwnd(H),
    /// UIA COM failure, destroyed/invalid non-null HWND (`pid == 0`), or failed `GetClassNameW`.
    ProbeFailed,
}

/// Pure-Rust candidate HWND discovery state machine shared by Win32 password
/// guards and `WM_SETTEXT` target resolution (`RWI-TICKET-20261213-009`).
/// Enforces `budget_expired()` before every hop and after discovery (including
/// when zero candidates were found), returning `None` on timeout or probe error
/// so security callers fail closed.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn collect_win32_text_hwnd_candidates<H: Copy + PartialEq, Node>(
    include_first_child: bool,
    mut budget_expired: impl FnMut() -> bool,
    mut inspect_self: impl FnMut() -> Win32HwndInspection<H>,
    mut related_node: impl FnMut(u8) -> std::result::Result<Option<Node>, ()>,
    mut inspect_related: impl FnMut(&Node) -> Win32HwndInspection<H>,
) -> Option<Vec<H>> {
    if budget_expired() {
        return None;
    }
    let mut candidates = Vec::with_capacity(3);
    match inspect_self() {
        Win32HwndInspection::TextHwnd(h) => candidates.push(h),
        Win32HwndInspection::NotWin32Text => {}
        Win32HwndInspection::ProbeFailed => return None,
    }
    let rels: &[u8] = if include_first_child { &[0, 2] } else { &[2] };
    for &rel in rels {
        if budget_expired() {
            return None;
        }
        match related_node(rel) {
            Ok(Some(adj)) => {
                if budget_expired() {
                    return None;
                }
                match inspect_related(&adj) {
                    Win32HwndInspection::TextHwnd(h) => {
                        if !candidates.contains(&h) {
                            candidates.push(h);
                        }
                    }
                    Win32HwndInspection::NotWin32Text => {}
                    Win32HwndInspection::ProbeFailed => return None,
                }
            }
            Ok(None) => {}
            Err(()) => return None,
        }
    }
    if budget_expired() {
        return None;
    }
    Some(candidates)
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
mod tests;
