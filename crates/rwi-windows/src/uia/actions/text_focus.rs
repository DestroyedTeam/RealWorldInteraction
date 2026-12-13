//! Background-first Windows UIA SetFocus and ValuePattern::SetValue mutations.
use super::{
    text_settlement::{
        classify_initial_context_check, run_windows_set_text_settlement,
        verify_windows_text_context,
    },
    win32_text::{
        is_win32_password_edit_hwnd, is_win32_password_edit_hwnd_within, native_win32_text_hwnd,
        notify_win32_edit_value_changed, set_hwnd_text_execute, unknown_text_read,
    },
    *,
};
use crate::{desktop, input::Counters, set_text_settlement::set_text_unconfirmed_fault};
use rwi_core::{
    Resolved,
    semantic_focus::{
        ApplicationFocusCustody, EditableClass, ExactEvidence, FocusBooleanRead, FocusNativeFacts,
        FocusPlatform, FocusReadback, FocusSetterAttempt, FocusWritePlan, ProbeOrigin,
    },
    set_text::{SetTextNativeFacts, SetTextReadback, TextValueRead},
};
use windows::core::BSTR;

fn bool_read(res: windows::core::Result<windows::core::BOOL>) -> FocusBooleanRead {
    match res {
        Ok(b) => FocusBooleanRead {
            native_status: 0,
            value: Some(b.as_bool()),
        },
        Err(err) => FocusBooleanRead {
            native_status: err.code().0,
            value: None,
        },
    }
}

pub(in crate::uia) fn classify_editable_and_writable(
    client: &Client,
    e: &IUIAutomationElement,
    pid: u32,
    probe_budget: Option<Duration>,
) -> Result<(EditableClass, bool, bool)> {
    let win32_sensitive = match probe_budget {
        Some(budget) => is_win32_password_edit_hwnd_within(client, e, pid, budget),
        None => is_win32_password_edit_hwnd(client, e, pid),
    };
    if api("uia_password_unknown", unsafe { e.CurrentIsPassword() })?.as_bool() || win32_sensitive {
        return Ok((EditableClass::Secure, false, false));
    }
    let kind = api("uia_control_type_unknown", unsafe {
        e.CurrentControlType()
    })?;
    if kind != UIA_EditControlTypeId && kind != UIA_DocumentControlTypeId {
        return Ok((EditableClass::NotText, false, false));
    }
    if let Some(value) = pattern::<IUIAutomationValuePattern>(e, UIA_ValuePatternId)? {
        let readonly = api("uia_readonly_unknown", unsafe { value.CurrentIsReadOnly() })?.as_bool();
        if readonly {
            Ok((EditableClass::PlainReadOnly, false, false))
        } else {
            Ok((EditableClass::PlainEditable, true, true))
        }
    } else if let Some(text) = pattern::<IUIAutomationTextPattern>(e, UIA_TextPatternId)? {
        let range = api("uia_text_range_unavailable", unsafe {
            text.DocumentRange()
        })?;
        let val = api("uia_readonly_unknown", unsafe {
            range.GetAttributeValue(UIA_IsReadOnlyAttributeId)
        })?;
        if unsafe { val.Anonymous.Anonymous.vt } != VT_BOOL {
            return Ok((EditableClass::Unknown, false, false));
        }
        let readonly = unsafe { val.Anonymous.Anonymous.Anonymous.boolVal }.as_bool();
        if readonly {
            Ok((EditableClass::PlainReadOnly, false, false))
        } else {
            let has_hwnd_writer = native_win32_text_hwnd(client, e, pid).is_some();
            Ok((EditableClass::PlainEditable, true, has_hwnd_writer))
        }
    } else {
        Ok((EditableClass::Unknown, false, false))
    }
}

pub(crate) fn focus_element_preflight(
    w: HWND,
    pid: u32,
    epoch: &str,
    target: &Resolved,
    input_authorized: bool,
) -> Result<FocusNativeFacts> {
    let wanted = target.scope.element.as_deref().ok_or_else(|| {
        fault(
            "exact_element_required",
            "Semantic focus requires an exact observed element ID.",
        )
    })?;
    let start = Instant::now();
    let client = Client::new()?;
    let root = client.root(w)?;
    let (e, _, _) =
        locate_exact_element(&client, &root, w, pid, epoch, wanted, target.point, start)?;
    verify_actionable_element(&client, &root, w, pid, epoch, wanted, &e)?;
    let (editable_class, value_writable, _) =
        classify_editable_and_writable(&client, &e, pid, None)?;
    let focusable = bool_read(unsafe { e.CurrentIsKeyboardFocusable() });
    let focused = bool_read(unsafe { e.CurrentHasKeyboardFocus() });
    let uipi = desktop::integrity::inspect_target_process(pid);
    Ok(FocusNativeFacts {
        platform: FocusPlatform::Windows,
        application_focus_custody: ApplicationFocusCustody::NoActiveForeignSibling,
        input_principal: if input_authorized && uipi.uipi_blocked != Some(true) {
            ExactEvidence::Verified
        } else {
            ExactEvidence::Different
        },
        accessibility_permission: ExactEvidence::Verified,
        retained_element: ExactEvidence::Verified,
        element_window_cf: ExactEvidence::Verified,
        process_lifetime: ExactEvidence::Verified,
        cg_window_binding: ExactEvidence::Verified,
        native_context: ExactEvidence::Verified,
        editable_class,
        probe_origin: ProbeOrigin::FreshExactObject,
        value_writable: FocusBooleanRead {
            native_status: 0,
            value: Some(value_writable),
        },
        focused_writable: focusable,
        focused,
    })
}

pub(crate) fn set_text_preflight(
    w: HWND,
    pid: u32,
    epoch: &str,
    target: &Resolved,
    input_authorized: bool,
) -> Result<SetTextNativeFacts> {
    let wanted = target.scope.element.as_deref().ok_or_else(|| {
        fault(
            "exact_element_required",
            "Whole text replacement requires an exact observed element ID.",
        )
    })?;
    let start = Instant::now();
    let client = Client::new()?;
    let root = client.root(w)?;
    let (e, _, _) =
        locate_exact_element(&client, &root, w, pid, epoch, wanted, target.point, start)?;
    verify_actionable_element(&client, &root, w, pid, epoch, wanted, &e)?;
    let (_, _, has_writable_value_pattern) =
        classify_editable_and_writable(&client, &e, pid, None)?;
    let mut exact = focus_element_preflight(w, pid, epoch, target, input_authorized)?;
    // ValuePattern::SetValue and same-process Win32 WM_SETTEXT do not require keyboard focusability in background.
    if has_writable_value_pattern {
        exact.value_writable = FocusBooleanRead {
            native_status: 0,
            value: Some(true),
        };
        exact.focused_writable = FocusBooleanRead {
            native_status: 0,
            value: Some(true),
        };
    }
    Ok(SetTextNativeFacts {
        exact,
        ordinary_string_value: has_writable_value_pattern,
    })
}

pub(crate) fn focus_element_execute(
    w: HWND,
    pid: u32,
    epoch: &str,
    target: &Resolved,
    plan: FocusWritePlan,
    counters: &mut Counters,
) -> Result<FocusReadback> {
    let wanted = target.scope.element.as_deref().ok_or_else(|| {
        fault(
            "exact_element_required",
            "Semantic focus requires an exact observed element ID.",
        )
    })?;
    require_uipi_compatible(pid)?;
    let start = Instant::now();
    let client = Client::new()?;
    let root = client.root(w)?;
    let (e, _, _) =
        locate_exact_element(&client, &root, w, pid, epoch, wanted, target.point, start)?;
    verify_actionable_element(&client, &root, w, pid, epoch, wanted, &e)?;
    let os_foreground_before = desktop::activity::current_foreground_state().ok();
    let already_focused = unsafe { e.CurrentHasKeyboardFocus() }
        .ok()
        .is_some_and(|b| b.as_bool());
    let (actual_plan, setter_attempt, setter_status) = if plan
        == FocusWritePlan::NoWriteAlreadyFocused
        || already_focused
    {
        (
            FocusWritePlan::NoWriteAlreadyFocused,
            FocusSetterAttempt::NotAttempted,
            None,
        )
    } else {
        checkpoint("before_uia_set_focus")?;
        let before_count = counters.total_dispatches();
        let _call = native_call("uia_element_set_focus")?;
        counters.uia_actions += 1;
        let after_count = counters.total_dispatches();
        match unsafe { e.SetFocus() } {
            Ok(()) => (
                FocusWritePlan::SetAXFocusedTrueOnce,
                FocusSetterAttempt::Attempted,
                Some(0),
            ),
            Err(err) => {
                let mut error = fault(
                    "semantic_focus_unconfirmed",
                    "IUIAutomationElement::SetFocus returned an error; reobserve without replaying.",
                );
                error.diagnostic = Some(Box::new(serde_json::json!({
                    "version": 1,
                    "operation_kind": "semantic_focus",
                    "native_setter_attempts": 1,
                    "native_dispatch_counter_known": true,
                    "native_call_pending": false,
                    "native_resources_released": true,
                    "api": "IUIAutomationElement::SetFocus",
                    "attribute": "UIAHasKeyboardFocus",
                    "native_setter_attempted": true,
                    "native_status": err.code().0,
                    "native_dispatch_count_before": before_count,
                    "native_dispatch_count_after": after_count,
                    "held_input_resources": false,
                    "replay_allowed": false,
                })));
                return Err(error);
            }
        }
    };
    let element_focused = bool_read(unsafe { e.CurrentHasKeyboardFocus() });
    let focused_match = match unsafe { client.automation.GetFocusedElement() } {
        Ok(cur) => bool_read(unsafe { client.automation.CompareElements(&cur, &e) }),
        Err(err) => FocusBooleanRead {
            native_status: err.code().0,
            value: None,
        },
    };
    let under_window = match client.under_root(&root, &e) {
        Ok(()) => FocusBooleanRead {
            native_status: 0,
            value: Some(true),
        },
        Err(_) => FocusBooleanRead {
            native_status: -1,
            value: Some(false),
        },
    };
    let os_foreground_after = desktop::activity::current_foreground_state().ok();
    Ok(FocusReadback {
        write_plan: actual_plan,
        setter_attempt,
        setter_status,
        element_focused,
        focused_ui_element_cf_match: focused_match,
        application_focused_window_cf_match: under_window,
        os_foreground_before,
        os_foreground_after,
        readback_diagnostics: None,
    })
}

fn read_value_once(pat: &IUIAutomationValuePattern, expected: &str) -> TextValueRead {
    match unsafe { pat.CurrentValue() } {
        Ok(bstr) => {
            let actual = bstr.to_string();
            TextValueRead {
                native_status: 0,
                cf_string: Some(true),
                matches_requested: Some(actual == expected),
                utf8_bytes: Some(actual.len()),
                sha256: Some(digest(actual.as_bytes())),
            }
        }
        Err(err) => TextValueRead {
            native_status: err.code().0,
            ..unknown_text_read()
        },
    }
}

pub(crate) fn set_text_execute(
    w: HWND,
    pid: u32,
    epoch: &str,
    target: &Resolved,
    text: &str,
    counters: &mut Counters,
) -> Result<SetTextReadback> {
    let wanted = target.scope.element.as_deref().ok_or_else(|| {
        fault(
            "exact_element_required",
            "Whole text replacement requires an exact observed element ID.",
        )
    })?;
    require_uipi_compatible(pid)?;
    let start = Instant::now();
    let client = Client::new()?;
    let root = client.root(w)?;
    let (e, _, _) =
        locate_exact_element(&client, &root, w, pid, epoch, wanted, target.point, start)?;
    verify_actionable_element(&client, &root, w, pid, epoch, wanted, &e)?;
    if let Some(pat) = pattern::<IUIAutomationValuePattern>(&e, UIA_ValuePatternId)? {
        if api("uia_readonly_unknown", unsafe { pat.CurrentIsReadOnly() })?.as_bool() {
            return Err(fault(
                "text_target_readonly",
                "Target ValuePattern is read-only; no value replacement sent.",
            ));
        }
        checkpoint("before_uia_set_value")?;
        let before_count = counters.total_dispatches();
        let bstr = BSTR::from(text);
        let (setter_status, after_count) = {
            let _call = native_call("uia_value_pattern_set_value")?;
            counters.uia_actions = counters.uia_actions.saturating_add(1);
            let after_count = counters.total_dispatches();
            match unsafe { pat.SetValue(&bstr) } {
                Ok(()) => {
                    notify_win32_edit_value_changed(&e, pid);
                    (0, after_count)
                }
                Err(err) => {
                    return Err(set_text_unconfirmed_fault(
                        "IUIAutomationValuePattern::SetValue",
                        "UIAValue",
                        err.code().0,
                        before_count,
                        after_count,
                        "IUIAutomationValuePattern::SetValue returned an error; reobserve without replaying.",
                        None,
                        None,
                    ));
                }
            }
        };
        let setter_returned = Instant::now();
        let wrap_readback_err = |err: rwi_core::Fault, initial: Option<&SetTextReadback>| {
            set_text_unconfirmed_fault(
                "IUIAutomationValuePattern::SetValue",
                "UIAValue",
                setter_status,
                before_count,
                after_count,
                "IUIAutomationValuePattern::SetValue returned S_OK, but readonly readback/settlement did not confirm replacement within budget; preserve receipt and reobserve without replaying.",
                initial,
                Some(&err),
            )
        };
        let pre_ok = classify_initial_context_check(verify_windows_text_context(
            &client, &root, &e, w, pid, epoch, wanted, None, None,
        ))
        .map_err(|err| wrap_readback_err(err, None))?;
        let (first, second) = if pre_ok {
            (read_value_once(&pat, text), read_value_once(&pat, text))
        } else {
            (unknown_text_read(), unknown_text_read())
        };
        let post_ok = classify_initial_context_check(verify_windows_text_context(
            &client, &root, &e, w, pid, epoch, wanted, None, None,
        ))
        .map_err(|err| wrap_readback_err(err, None))?;
        let context_verified = pre_ok && post_ok;
        let mut raw = SetTextReadback {
            setter_attempts: 1,
            setter_status,
            first,
            second,
            context_verified,
            focus_readback: None,
            settlement: None,
        };
        raw.settlement = run_windows_set_text_settlement(
            &client,
            &root,
            &e,
            w,
            pid,
            epoch,
            wanted,
            None,
            &raw,
            setter_returned,
            |_budget| read_value_once(&pat, text),
        )
        .map_err(|err| wrap_readback_err(err, Some(&raw)))?;
        return Ok(raw);
    }

    let (_, _, has_hwnd_writer) = classify_editable_and_writable(&client, &e, pid, None)?;
    let Some(text_hwnd) = (if has_hwnd_writer {
        native_win32_text_hwnd(&client, &e, pid)
    } else {
        None
    }) else {
        return Err(fault(
            "plain_string_value_required",
            "Target element exposes neither UIA ValuePattern nor a same-process Win32 Edit/RichEdit HWND; no typing fallback.",
        ));
    };
    set_hwnd_text_execute(
        &client, &root, &e, w, pid, epoch, wanted, text_hwnd, text, counters,
    )
}
