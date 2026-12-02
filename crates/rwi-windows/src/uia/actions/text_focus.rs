//! Background-first Windows UIA SetFocus and ValuePattern::SetValue mutations.
use super::*;
use crate::{desktop, input::Counters};
use rwi_core::{
    Resolved,
    semantic_focus::{
        ApplicationFocusCustody, EditableClass, ExactEvidence, FocusBooleanRead, FocusNativeFacts,
        FocusPlatform, FocusReadback, FocusSetterAttempt, FocusWritePlan, ProbeOrigin,
    },
    set_text::{SetTextNativeFacts, SetTextReadback, TextValueRead},
};
use windows::{
    Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetDlgCtrlID, GetParent, GetWindowThreadProcessId, SMTO_ABORTIFHUNG,
        SMTO_BLOCK, SendMessageTimeoutW, WM_COMMAND,
    },
    core::BSTR,
};

fn classify_editable_and_writable(e: &IUIAutomationElement) -> Result<(EditableClass, bool, bool)> {
    if api("uia_password_unknown", unsafe { e.CurrentIsPassword() })?.as_bool() {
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
            // TextPattern alone cannot perform ValuePattern::SetValue, though it is editable for focus.
            Ok((EditableClass::PlainEditable, true, false))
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
    let (editable_class, value_writable, _) = classify_editable_and_writable(&e)?;
    let focusable = unsafe { e.CurrentIsKeyboardFocusable() }
        .map(|b| FocusBooleanRead {
            native_status: 0,
            value: Some(b.as_bool()),
        })
        .unwrap_or_else(|err| FocusBooleanRead {
            native_status: err.code().0,
            value: None,
        });
    let focused = unsafe { e.CurrentHasKeyboardFocus() }
        .map(|b| FocusBooleanRead {
            native_status: 0,
            value: Some(b.as_bool()),
        })
        .unwrap_or_else(|err| FocusBooleanRead {
            native_status: err.code().0,
            value: None,
        });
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
    let (_, _, has_writable_value_pattern) = classify_editable_and_writable(&e)?;
    let mut exact = focus_element_preflight(w, pid, epoch, target, input_authorized)?;
    // ValuePattern::SetValue does not require keyboard focusability to replace text in background.
    if has_writable_value_pattern {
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
    let element_focused = unsafe { e.CurrentHasKeyboardFocus() }
        .map(|b| FocusBooleanRead {
            native_status: 0,
            value: Some(b.as_bool()),
        })
        .unwrap_or_else(|err| FocusBooleanRead {
            native_status: err.code().0,
            value: None,
        });
    let focused_match = match unsafe { client.automation.GetFocusedElement() } {
        Ok(cur) => unsafe { client.automation.CompareElements(&cur, &e) }
            .map(|b| FocusBooleanRead {
                native_status: 0,
                value: Some(b.as_bool()),
            })
            .unwrap_or_else(|err| FocusBooleanRead {
                native_status: err.code().0,
                value: None,
            }),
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

fn hwnd_class_of_pid(hwnd: HWND, pid: u32) -> Option<String> {
    if hwnd.0.is_null() {
        return None;
    }
    let mut hwnd_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut hwnd_pid));
    }
    if hwnd_pid != pid {
        return None;
    }
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    if len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len.min(buf.len())]))
}

/// Win32 `Edit` controls inside `#32770` common file dialogs (`ComboBoxEx32 ->
/// ComboBox -> Edit`) update their `WM_GETTEXT` buffer on `ValuePattern::SetValue`
/// (`WM_SETTEXT`) without marking `EM_SETMODIFY` or firing `EN_UPDATE`/`EN_CHANGE`
/// to the parent `ComboBox` / dialog sink. Notify same-process Win32 `Edit` parents
/// with a short hung-window timeout so `IFileSaveDialog` / `IFileOpenDialog`
/// commits the replaced text without synthetic keystrokes or focus changes.
fn notify_win32_edit_value_changed(e: &IUIAutomationElement, pid: u32) {
    const EM_SETMODIFY_MSG: u32 = 0x00B9;
    const EN_CHANGE_CODE: usize = 0x0300;
    const EN_UPDATE_CODE: usize = 0x0400;

    let Ok(raw) = (unsafe { e.CurrentNativeWindowHandle() }) else {
        return;
    };
    let edit_hwnd = HWND(raw.0);
    let Some(class) = hwnd_class_of_pid(edit_hwnd, pid) else {
        return;
    };
    if !class.eq_ignore_ascii_case("Edit") {
        return;
    }
    let flags = SMTO_ABORTIFHUNG | SMTO_BLOCK;
    unsafe {
        let _ = SendMessageTimeoutW(
            edit_hwnd,
            EM_SETMODIFY_MSG,
            WPARAM(1),
            LPARAM(0),
            flags,
            150,
            None,
        );
    }
    let Ok(parent) = (unsafe { GetParent(edit_hwnd) }) else {
        return;
    };
    if hwnd_class_of_pid(parent, pid).is_none() {
        return;
    };
    let edit_id = (unsafe { GetDlgCtrlID(edit_hwnd) } as usize) & 0xffff;
    for code in [EN_UPDATE_CODE, EN_CHANGE_CODE] {
        unsafe {
            let _ = SendMessageTimeoutW(
                parent,
                WM_COMMAND,
                WPARAM((code << 16) | edit_id),
                LPARAM(edit_hwnd.0 as isize),
                flags,
                150,
                None,
            );
        }
    }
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
            cf_string: None,
            matches_requested: None,
            utf8_bytes: None,
            sha256: None,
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
    let pat = pattern::<IUIAutomationValuePattern>(&e, UIA_ValuePatternId)?.ok_or_else(|| {
        fault(
            "plain_string_value_required",
            "Target element does not expose UIA ValuePattern; no typing fallback.",
        )
    })?;
    if api("uia_readonly_unknown", unsafe { pat.CurrentIsReadOnly() })?.as_bool() {
        return Err(fault(
            "text_target_readonly",
            "Target ValuePattern is read-only; no value replacement sent.",
        ));
    }
    checkpoint("before_uia_set_value")?;
    let before_count = counters.total_dispatches();
    let bstr = BSTR::from(text);
    let _call = native_call("uia_value_pattern_set_value")?;
    counters.uia_actions += 1;
    let after_count = counters.total_dispatches();
    let setter_status = match unsafe { pat.SetValue(&bstr) } {
        Ok(()) => {
            notify_win32_edit_value_changed(&e, pid);
            0
        }
        Err(err) => {
            let mut error = fault(
                "set_text_unconfirmed",
                "IUIAutomationValuePattern::SetValue returned an error; reobserve without replaying.",
            );
            error.diagnostic = Some(Box::new(serde_json::json!({
                "version": 1,
                "operation_kind": "set_text",
                "native_setter_attempts": 1,
                "native_dispatch_counter_known": true,
                "api": "IUIAutomationValuePattern::SetValue",
                "attribute": "UIAValue",
                "native_setter_attempted": true,
                "native_status": err.code().0,
                "native_dispatch_count_before": before_count,
                "native_dispatch_count_after": after_count,
                "held_input_resources": false,
                "replay_allowed": false,
            })));
            return Err(error);
        }
    };
    let first = read_value_once(&pat, text);
    let second = read_value_once(&pat, text);
    let context_verified = client.under_root(&root, &e).is_ok()
        && element_id(w, pid, epoch, &runtime_id(&e).unwrap_or_default()) == wanted;
    Ok(SetTextReadback {
        setter_attempts: 1,
        setter_status,
        first,
        second,
        context_verified,
        focus_readback: None,
        settlement: None,
    })
}
