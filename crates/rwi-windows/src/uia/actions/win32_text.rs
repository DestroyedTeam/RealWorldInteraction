//! Same-process Win32 `Edit` / `RichEdit*` (`RichEditD2DPT`) background `WM_SETTEXT`
//! mutations and change notifications without synthetic keystrokes or focus changes.
use super::*;
use crate::{input::Counters, set_text_settlement::set_text_unconfirmed_fault};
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

fn is_win32_text_class_name(class: &str) -> bool {
    class.eq_ignore_ascii_case("Edit")
        || class
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("RichEdit"))
}

pub(super) fn is_win32_text_class(hwnd: HWND, pid: u32) -> bool {
    hwnd_class_of_pid(hwnd, pid).is_some_and(|class| is_win32_text_class_name(&class))
}

fn live_win32_text_hwnd(
    e: &IUIAutomationElement,
    pid: u32,
) -> crate::text_effect_policy::Win32HwndInspection<HWND> {
    use crate::text_effect_policy::Win32HwndInspection;
    let Ok(raw) = (unsafe { e.CurrentNativeWindowHandle() }) else {
        return Win32HwndInspection::ProbeFailed;
    };
    if raw.0.is_null() {
        return Win32HwndInspection::NotWin32Text;
    }
    let h = HWND(raw.0);
    let mut hwnd_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut hwnd_pid));
    }
    if hwnd_pid == 0 {
        return Win32HwndInspection::ProbeFailed;
    }
    if hwnd_pid != pid {
        return Win32HwndInspection::NotWin32Text;
    }
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(h, &mut buf) } as usize;
    if len == 0 {
        return Win32HwndInspection::ProbeFailed;
    }
    let class = String::from_utf16_lossy(&buf[..len.min(buf.len())]);
    if is_win32_text_class_name(&class) {
        Win32HwndInspection::TextHwnd(h)
    } else {
        Win32HwndInspection::NotWin32Text
    }
}

struct ScopedUiaTxTimeout<'a> {
    client: &'a Client,
    previous_ms: Option<u32>,
}

impl<'a> ScopedUiaTxTimeout<'a> {
    /// Fail closed (`None`) if querying or clamping the UIA transaction timeout
    /// fails so discovery never runs silently with an unknown/250ms timeout.
    /// Windows `IUIAutomation2::SetTransactionTimeout` enforces a 50ms OS floor.
    fn clamp(client: &'a Client, deadline: Instant) -> Option<Self> {
        let desired_ms = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(u128::from(u32::MAX)) as u32;
        let clamped_ms = desired_ms.max(Client::MIN_TRANSACTION_TIMEOUT_MS);
        let prev = client.transaction_timeout().ok()?;
        let previous_ms = if prev > clamped_ms {
            client.set_transaction_timeout(clamped_ms).ok()?;
            Some(prev)
        } else {
            None
        };
        Some(Self {
            client,
            previous_ms,
        })
    }
}

impl Drop for ScopedUiaTxTimeout<'_> {
    fn drop(&mut self) {
        if let Some(prev) = self.previous_ms {
            let _ = self.client.set_transaction_timeout(prev);
        }
    }
}

/// Shared live-only HWND candidate resolver for `Edit`/`RichEdit*` controls so
/// password guards and `WM_SETTEXT` target resolution inspect the exact same
/// live HWNDs under one shared `deadline` (`AUDIT-20261213-005` B2 &
/// `RWI-TICKET-20261213-009`). Only checks first child (`rel = 0`) when the
/// target's UIA control type is `Edit`/`Document`, preventing false positives
/// on non-text containers whose first child happens to be a password `Edit`.
fn win32_text_hwnd_candidates_until(
    client: &Client,
    e: &IUIAutomationElement,
    pid: u32,
    deadline: Instant,
) -> Option<Vec<HWND>> {
    if Instant::now() >= deadline {
        return None;
    }
    let _tx_guard = ScopedUiaTxTimeout::clamp(client, deadline)?;
    let include_first_child = match unsafe { e.CurrentControlType() } {
        Ok(ct) => crate::text_effect_policy::win32_control_may_wrap_child_edit(Some(ct.0)),
        Err(_) => return None,
    };
    crate::text_effect_policy::collect_win32_text_hwnd_candidates(
        include_first_child,
        || Instant::now() >= deadline,
        || live_win32_text_hwnd(e, pid),
        |rel| client.related(e, rel).map_err(|_| ()),
        |adj| live_win32_text_hwnd(adj, pid),
    )
}

fn default_password_probe_budget() -> Duration {
    Duration::from_millis(u64::from(Client::MIN_TRANSACTION_TIMEOUT_MS))
}

fn probe_win32_edit_sensitivity(h: HWND, timeout_ms: u32) -> (Option<u32>, Option<usize>) {
    unsafe {
        SetLastError(WIN32_ERROR(0));
    }
    let raw_style = unsafe { GetWindowLongW(h, GWL_STYLE) };
    let style_err = unsafe { GetLastError().0 };
    let style_read = crate::text_effect_policy::decode_win32_window_style(raw_style, style_err);
    if crate::text_effect_policy::win32_edit_is_sensitive(style_read, Some(0)) {
        return (style_read, Some(0));
    }
    let mut password_char = 0usize;
    let send_ok = unsafe {
        SendMessageTimeoutW(
            h,
            crate::text_effect_policy::WIN32_EM_GETPASSWORDCHAR,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            timeout_ms.clamp(1, Client::MIN_TRANSACTION_TIMEOUT_MS),
            Some(&mut password_char),
        )
    };
    (style_read, (send_ok.0 != 0).then_some(password_char))
}

/// Fail-closed check for a resolved Win32 `Edit`/`RichEdit*` HWND: returns `true`
/// if the HWND is no longer a same-PID text class, if the budget is zero, or if
/// `GWL_STYLE & ES_PASSWORD` / `EM_GETPASSWORDCHAR` flags or fails to classify it.
pub(super) fn hwnd_has_win32_es_password_within(h: HWND, pid: u32, budget: Duration) -> bool {
    if !is_win32_text_class(h, pid) || budget.is_zero() {
        return true;
    }
    let timeout_ms = (budget.as_millis() as u32).clamp(1, Client::MIN_TRANSACTION_TIMEOUT_MS);
    let (style_read, pw_char_read) = probe_win32_edit_sensitivity(h, timeout_ms);
    crate::text_effect_policy::win32_edit_is_sensitive(style_read, pw_char_read)
}

pub(super) fn hwnd_has_win32_es_password(h: HWND, pid: u32) -> bool {
    hwnd_has_win32_es_password_within(h, pid, default_password_probe_budget())
}

/// Bounded Win32 defense-in-depth (`P3-016`, `PR41-P3-002`, `AUDIT-20261213-005`):
/// check `GWL_STYLE & ES_PASSWORD` (fail-closed on `GetWindowLongW` error) and
/// `EM_GETPASSWORDCHAR` across the exact live `win32_text_hwnd_candidates` set
/// shared with `native_win32_text_hwnd`, strictly bounded by one shared `budget`.
/// Fails closed if HWND discovery fails or the shared `budget` expires before all
/// candidate HWNDs are checked. Controls without a native text HWND
/// (Chromium/Edge/Electron/WinUI) return `false` and rely on UIA `CurrentIsPassword`.
pub(in crate::uia) fn is_win32_password_edit_hwnd_within(
    client: &Client,
    e: &IUIAutomationElement,
    pid: u32,
    budget: Duration,
) -> bool {
    if budget.is_zero() {
        return true;
    }
    let deadline = Instant::now() + budget;
    let candidates = win32_text_hwnd_candidates_until(client, e, pid, deadline);
    crate::text_effect_policy::win32_hwnd_discovery_is_sensitive(candidates.map(|list| {
        list.into_iter().map(move |h| {
            match deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
            {
                Some(rem) => probe_win32_edit_sensitivity(
                    h,
                    (rem.as_millis() as u32).clamp(1, Client::MIN_TRANSACTION_TIMEOUT_MS),
                ),
                None => (None, None),
            }
        })
    }))
}

pub(in crate::uia) fn is_win32_password_edit_hwnd(
    client: &Client,
    e: &IUIAutomationElement,
    pid: u32,
) -> bool {
    is_win32_password_edit_hwnd_within(client, e, pid, default_password_probe_budget())
}

pub(super) fn native_win32_text_hwnd(
    client: &Client,
    e: &IUIAutomationElement,
    pid: u32,
) -> Option<HWND> {
    win32_text_hwnd_candidates_until(
        client,
        e,
        pid,
        Instant::now() + default_password_probe_budget(),
    )?
    .into_iter()
    .next()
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

pub(super) fn unknown_text_read() -> TextValueRead {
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
    let Some(pw_rem) = deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
    else {
        return unknown_text_read();
    };
    if hwnd_has_win32_es_password_within(edit_hwnd, pid, pw_rem) {
        return unknown_text_read();
    }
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
    if !is_win32_text_class(text_hwnd, pid) {
        return Err(fault(
            "uia_target_changed",
            "Target Win32 Edit/RichEdit HWND disappeared or changed class/PID before WM_SETTEXT; no input sent.",
        ));
    }
    if hwnd_has_win32_es_password(text_hwnd, pid) {
        return Err(fault(
            "sensitive_target_refused",
            "Refusing Win32 WM_SETTEXT on password-masked or unreadable edit control.",
        ));
    }
    let before_count = counters.total_dispatches();
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let after_count = {
        let _call = native_call("win32_wm_settext")?;
        counters.uia_actions = counters.uia_actions.saturating_add(1);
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
            return Err(set_text_unconfirmed_fault(
                "SendMessageTimeoutW(WM_SETTEXT)",
                "WM_SETTEXT",
                -1,
                before_count,
                after_count,
                "Win32 WM_SETTEXT failed or timed out; reobserve without replaying.",
                None,
                None,
            ));
        }
        notify_win32_text_hwnd_changed(text_hwnd, pid);
        after_count
    };
    let setter_returned = Instant::now();
    let initial_budget = Duration::from_millis(500);
    let wrap_readback_err = |err: rwi_core::Fault, initial: Option<&SetTextReadback>| {
        set_text_unconfirmed_fault(
            "SendMessageTimeoutW(WM_SETTEXT)",
            "WM_SETTEXT",
            0,
            before_count,
            after_count,
            "Win32 WM_SETTEXT returned success, but readonly readback/settlement did not confirm replacement within budget; preserve receipt and reobserve without replaying.",
            initial,
            Some(&err),
        )
    };
    let pre_ok = super::text_settlement::classify_initial_context_check(
        super::text_settlement::verify_windows_text_context(
            client,
            root,
            e,
            w,
            pid,
            epoch,
            wanted,
            Some(text_hwnd),
            None,
        ),
    )
    .map_err(|err| wrap_readback_err(err, None))?;
    let (first, second) = if pre_ok {
        (
            read_hwnd_text_once(text_hwnd, pid, text, initial_budget),
            read_hwnd_text_once(text_hwnd, pid, text, initial_budget),
        )
    } else {
        (unknown_text_read(), unknown_text_read())
    };
    let post_ok = super::text_settlement::classify_initial_context_check(
        super::text_settlement::verify_windows_text_context(
            client,
            root,
            e,
            w,
            pid,
            epoch,
            wanted,
            Some(text_hwnd),
            None,
        ),
    )
    .map_err(|err| wrap_readback_err(err, None))?;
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
    raw.settlement = super::text_settlement::run_windows_set_text_settlement(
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
    )
    .map_err(|err| wrap_readback_err(err, Some(&raw)))?;
    Ok(raw)
}
