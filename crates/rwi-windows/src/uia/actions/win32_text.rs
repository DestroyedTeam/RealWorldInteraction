//! Same-process Win32 `Edit` / `RichEdit*` (`RichEditD2DPT`) background `WM_SETTEXT`
//! mutations and change notifications without synthetic keystrokes or focus changes.
use super::*;
use crate::input::Counters;
use rwi_core::set_text::{SetTextReadback, TextValueRead};
use windows::Win32::UI::WindowsAndMessaging::{
    ES_PASSWORD, GWL_STYLE, GetClassNameW, GetDlgCtrlID, GetParent, GetWindowLongW,
    GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_COMMAND,
    WM_GETTEXT, WM_GETTEXTLENGTH, WM_SETTEXT,
};

const _: () = assert!(ES_PASSWORD as u32 == crate::text_effect_policy::WIN32_ES_PASSWORD);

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

pub(super) fn is_win32_text_class(hwnd: HWND, pid: u32) -> bool {
    hwnd_class_of_pid(hwnd, pid).is_some_and(|class| {
        class.eq_ignore_ascii_case("Edit")
            || class
                .get(..8)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("RichEdit"))
    })
}

fn hwnd_has_win32_es_password(h: HWND, pid: u32) -> bool {
    if !is_win32_text_class(h, pid) {
        return false;
    }
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32;
    crate::text_effect_policy::has_win32_es_password_style(style)
}

/// Optional Win32 defense-in-depth (`P3-016`, `PR41-P3-002`): check
/// `GWL_STYLE & ES_PASSWORD` on the element's direct same-process `Edit` /
/// `RichEdit*` HWND and on the same adjacent child/parent lookup (`rel in [0, 2]`)
/// used by `native_win32_text_hwnd`. Controls without a native text HWND
/// (Chromium/Edge/Electron/WinUI) return `false` and rely on UIA `CurrentIsPassword`.
pub(super) fn is_win32_password_edit_hwnd(
    client: &Client,
    e: &IUIAutomationElement,
    pid: u32,
) -> bool {
    let mut candidate_styles = Vec::with_capacity(3);
    if let Ok(raw) = unsafe { e.CurrentNativeWindowHandle() } {
        let h = HWND(raw.0);
        if is_win32_text_class(h, pid) {
            candidate_styles.push(unsafe { GetWindowLongW(h, GWL_STYLE) } as u32);
        }
    }
    for rel in [0, 2] {
        if let Ok(Some(adj)) = client.related(e, rel)
            && let Ok(raw) = unsafe {
                adj.CachedNativeWindowHandle()
                    .or_else(|_| adj.CurrentNativeWindowHandle())
            }
        {
            let h = HWND(raw.0);
            if is_win32_text_class(h, pid) {
                candidate_styles.push(unsafe { GetWindowLongW(h, GWL_STYLE) } as u32);
            }
        }
    }
    crate::text_effect_policy::any_win32_text_hwnd_has_es_password(candidate_styles)
}

pub(super) fn native_win32_text_hwnd(
    client: &Client,
    e: &IUIAutomationElement,
    pid: u32,
) -> Option<HWND> {
    if let Ok(raw) = unsafe { e.CurrentNativeWindowHandle() } {
        let h = HWND(raw.0);
        if is_win32_text_class(h, pid) {
            return Some(h);
        }
    }
    for rel in [0, 2] {
        if let Ok(Some(adj)) = client.related(e, rel)
            && let Ok(raw) = unsafe { adj.CurrentNativeWindowHandle() }
        {
            let h = HWND(raw.0);
            if is_win32_text_class(h, pid) {
                return Some(h);
            }
        }
    }
    None
}

/// Win32 `Edit` / `RichEdit*` controls update their `WM_GETTEXT` buffer on
/// `ValuePattern::SetValue` / `WM_SETTEXT` without marking `EM_SETMODIFY` or
/// firing `EN_UPDATE`/`EN_CHANGE` to the parent dialog or host sink.
pub(super) fn notify_win32_text_hwnd_changed(edit_hwnd: HWND, pid: u32) {
    const EM_SETMODIFY_MSG: u32 = 0x00B9;
    const EN_CHANGE_CODE: usize = 0x0300;
    const EN_UPDATE_CODE: usize = 0x0400;

    if !is_win32_text_class(edit_hwnd, pid) {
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

pub(super) fn notify_win32_edit_value_changed(e: &IUIAutomationElement, pid: u32) {
    let Ok(raw) = (unsafe { e.CurrentNativeWindowHandle() }) else {
        return;
    };
    notify_win32_text_hwnd_changed(HWND(raw.0), pid);
}

fn unknown_text_read() -> TextValueRead {
    TextValueRead {
        native_status: -1,
        cf_string: None,
        matches_requested: None,
        utf8_bytes: None,
        sha256: None,
    }
}

fn read_hwnd_text_once(
    edit_hwnd: HWND,
    pid: u32,
    expected: &str,
    budget: Duration,
) -> TextValueRead {
    if !is_win32_text_class(edit_hwnd, pid) {
        return unknown_text_read();
    }
    let deadline = Instant::now() + budget;
    let Some(len_rem) = deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
    else {
        return unknown_text_read();
    };
    let flags = SMTO_ABORTIFHUNG | SMTO_BLOCK;
    let mut char_len = 0usize;
    let len_timeout_ms = (len_rem.as_millis() as u32).clamp(1, 500);
    let len_res = unsafe {
        SendMessageTimeoutW(
            edit_hwnd,
            WM_GETTEXTLENGTH,
            WPARAM(0),
            LPARAM(0),
            flags,
            len_timeout_ms,
            Some(&mut char_len),
        )
    };
    if len_res.0 == 0 || char_len > 16_384 {
        return unknown_text_read();
    }
    let Some(get_rem) = deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
    else {
        return unknown_text_read();
    };
    let mut buf = vec![0u16; char_len + 1];
    let mut copied = 0usize;
    let get_timeout_ms = (get_rem.as_millis() as u32).clamp(1, 500);
    let get_res = unsafe {
        SendMessageTimeoutW(
            edit_hwnd,
            WM_GETTEXT,
            WPARAM(buf.len()),
            LPARAM(buf.as_mut_ptr() as isize),
            flags,
            get_timeout_ms,
            Some(&mut copied),
        )
    };
    if get_res.0 == 0 {
        return TextValueRead {
            native_status: -1,
            cf_string: None,
            matches_requested: None,
            utf8_bytes: None,
            sha256: None,
        };
    }
    let Ok(actual) = String::from_utf16(&buf[..copied.min(char_len)]) else {
        return TextValueRead {
            native_status: -1,
            cf_string: None,
            matches_requested: None,
            utf8_bytes: None,
            sha256: None,
        };
    };
    TextValueRead {
        native_status: 0,
        cf_string: Some(true),
        matches_requested: Some(actual == expected),
        utf8_bytes: Some(actual.len()),
        sha256: Some(digest(actual.as_bytes())),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn set_hwnd_text_execute(
    client: &Client,
    root: &IUIAutomationElement,
    e: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    text_hwnd: HWND,
    text: &str,
    counters: &mut Counters,
) -> Result<SetTextReadback> {
    checkpoint("before_win32_wm_settext")?;
    if hwnd_has_win32_es_password(text_hwnd, pid) {
        return Err(fault(
            "sensitive_target_refused",
            "Refusing Win32 WM_SETTEXT on ES_PASSWORD edit control.",
        ));
    }
    let before_count = counters.total_dispatches();
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    {
        let _call = native_call("win32_wm_settext")?;
        counters.uia_actions += 1;
        let after_count = counters.total_dispatches();
        let mut msg_result = 0usize;
        let send_ok = unsafe {
            SendMessageTimeoutW(
                text_hwnd,
                WM_SETTEXT,
                WPARAM(0),
                LPARAM(wide.as_ptr() as isize),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                1000,
                Some(&mut msg_result),
            )
        };
        if send_ok.0 == 0 || msg_result == 0 {
            let mut error = fault(
                "set_text_unconfirmed",
                "Win32 WM_SETTEXT failed or timed out; reobserve without replaying.",
            );
            error.diagnostic = Some(Box::new(serde_json::json!({
                "version": 1,
                "operation_kind": "set_text",
                "native_setter_attempts": 1,
                "native_dispatch_counter_known": true,
                "api": "SendMessageTimeoutW(WM_SETTEXT)",
                "attribute": "WM_SETTEXT",
                "native_setter_attempted": true,
                "native_status": -1,
                "native_dispatch_count_before": before_count,
                "native_dispatch_count_after": after_count,
                "held_input_resources": false,
                "replay_allowed": false,
            })));
            return Err(error);
        }
        notify_win32_text_hwnd_changed(text_hwnd, pid);
    }
    let setter_returned = Instant::now();
    let initial_budget = Duration::from_millis(500);
    let pre_ok = super::text_focus::verify_windows_text_context(
        client,
        root,
        e,
        w,
        pid,
        epoch,
        wanted,
        Some(text_hwnd),
    )
    .is_ok();
    let first = read_hwnd_text_once(text_hwnd, pid, text, initial_budget);
    let second = read_hwnd_text_once(text_hwnd, pid, text, initial_budget);
    let post_ok = super::text_focus::verify_windows_text_context(
        client,
        root,
        e,
        w,
        pid,
        epoch,
        wanted,
        Some(text_hwnd),
    )
    .is_ok();
    let context_verified = pre_ok && post_ok;
    let mut raw = SetTextReadback {
        setter_attempts: 1,
        setter_status: 0,
        first,
        second,
        context_verified,
        focus_readback: None,
        settlement: None,
    };
    raw.settlement = super::text_focus::run_windows_set_text_settlement(
        client,
        root,
        e,
        w,
        pid,
        epoch,
        wanted,
        Some(text_hwnd),
        &raw,
        setter_returned,
        |budget| read_hwnd_text_once(text_hwnd, pid, text, budget),
    )?;
    Ok(raw)
}
