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

#[test]
fn win32_hwnd_discovery_state_machine_respects_budget_container_boundary_and_fail_closed() {
    // Edit (50004), Document (50030), and unknown (None) may wrap a child Edit HWND;
    // non-text containers (Pane=50033, Window=50032, Group=50026, Button=50000) must not.
    assert!(win32_control_may_wrap_child_edit(Some(50004)));
    assert!(win32_control_may_wrap_child_edit(Some(50030)));
    assert!(win32_control_may_wrap_child_edit(None));
    for ct in [50000, 50026, 50032, 50033] {
        assert!(!win32_control_may_wrap_child_edit(Some(ct)), "ct={ct}");
    }

    // 1. Windowless non-Edit control with missing adjacent nodes -> Some([]) -> non-sensitive.
    let empty = collect_win32_text_hwnd_candidates::<u64, u64>(
        false,
        || false,
        || Win32HwndInspection::NotWin32Text,
        |_| Ok(None),
        |_| Win32HwndInspection::NotWin32Text,
    );
    assert_eq!(empty, Some(vec![]));

    // 2. Login dialog Pane whose first child (rel=0) is a password Edit HWND:
    //    must NOT query rel=0 and must NOT flag the parent container as sensitive.
    let mut queried_rels = Vec::new();
    let pane = collect_win32_text_hwnd_candidates::<u64, u64>(
        win32_control_may_wrap_child_edit(Some(50033)),
        || false,
        || Win32HwndInspection::NotWin32Text,
        |rel| {
            queried_rels.push(rel);
            if rel == 0 {
                Ok(Some(999))
            } else {
                Ok(Some(100))
            }
        },
        |&node| {
            if node == 999 {
                Win32HwndInspection::TextHwnd(0xBEEF)
            } else {
                Win32HwndInspection::NotWin32Text
            }
        },
    );
    assert_eq!(queried_rels, vec![2]);
    assert_eq!(pane, Some(vec![]));

    // 3. Edit/Document wrapper whose first child (rel=0) is a password Edit HWND + dedup.
    let edit_wrap = collect_win32_text_hwnd_candidates::<u64, u64>(
        win32_control_may_wrap_child_edit(Some(50004)),
        || false,
        || Win32HwndInspection::TextHwnd(0x1111),
        |rel| Ok(Some(u64::from(rel))),
        |&node| {
            if node == 0 {
                Win32HwndInspection::TextHwnd(0x1111) // duplicate of self
            } else {
                Win32HwndInspection::TextHwnd(0x2222)
            }
        },
    );
    assert_eq!(edit_wrap, Some(vec![0x1111, 0x2222]));

    // 4. Inner non-Edit sub-element inside a password RichEdit parent (rel=2) is still caught.
    let inner = collect_win32_text_hwnd_candidates::<u64, u64>(
        win32_control_may_wrap_child_edit(Some(50020)),
        || false,
        || Win32HwndInspection::NotWin32Text,
        |rel| Ok((rel == 2).then_some(2)),
        |_| Win32HwndInspection::TextHwnd(0xCAFE),
    );
    assert_eq!(inner, Some(vec![0xCAFE]));

    // 5. COM / probe failure returns None (fail-closed).
    assert_eq!(
        collect_win32_text_hwnd_candidates::<u64, u64>(
            true,
            || false,
            || Win32HwndInspection::ProbeFailed,
            |_| Ok(None),
            |_| Win32HwndInspection::NotWin32Text,
        ),
        None
    );
    assert_eq!(
        collect_win32_text_hwnd_candidates::<u64, u64>(
            true,
            || false,
            || Win32HwndInspection::NotWin32Text,
            |_| Err(()),
            |_| Win32HwndInspection::NotWin32Text,
        ),
        None
    );

    // 6. Budget expiry at first check or after empty discovery returns None (fail-closed).
    let mut self_called = false;
    assert_eq!(
        collect_win32_text_hwnd_candidates::<u64, u64>(
            true,
            || true,
            || {
                self_called = true;
                Win32HwndInspection::NotWin32Text
            },
            |_| Ok(None),
            |_| Win32HwndInspection::NotWin32Text,
        ),
        None
    );
    assert!(!self_called);

    let mut checks = 0usize;
    assert_eq!(
        collect_win32_text_hwnd_candidates::<u64, u64>(
            false,
            || {
                checks += 1;
                checks >= 3 // expires right after empty rel=2 discovery
            },
            || Win32HwndInspection::NotWin32Text,
            |_| Ok(None),
            |_| Win32HwndInspection::NotWin32Text,
        ),
        None
    );
}
