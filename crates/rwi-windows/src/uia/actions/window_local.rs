//! Explicit Windows UIA window-local Key/Main selection (`select_window_local`).
//! Never synthesizes keyboard/mouse input or substitutes Main for Key.
use super::*;
use crate::{WindowRecord, desktop, input};
use rwi_core::{
    Resolved, Result, fault,
    operation::{checkpoint, native_call},
    semantic_focus::{
        ApplicationFocusCustody, ExactEvidence, FocusBooleanRead, FocusPlatform,
        FocusSetterAttempt, ProbeOrigin,
    },
    window_local::{
        WindowLocalKind, WindowLocalNativeFacts, WindowLocalReadback, WindowLocalWritePlan,
    },
};
use serde_json::json;
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId,
};

fn bool_read(value: bool) -> FocusBooleanRead {
    FocusBooleanRead {
        native_status: 0,
        value: Some(value),
    }
}

fn query_window_focus_axes(
    client: &Client,
    root: &IUIAutomationElement,
    w: HWND,
) -> (FocusBooleanRead, bool, bool) {
    let focusable = unsafe { root.CurrentIsKeyboardFocusable() }
        .map(|b| FocusBooleanRead {
            native_status: 0,
            value: Some(b.as_bool()),
        })
        .unwrap_or_else(|err| FocusBooleanRead {
            native_status: err.code().0,
            value: None,
        });
    let tid = unsafe { GetWindowThreadProcessId(w, None) };
    let mut gti = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let (gui_active, gui_has_focus) =
        if tid != 0 && unsafe { GetGUIThreadInfo(tid, &mut gti) }.is_ok() {
            (
                gti.hwndActive == w,
                !gti.hwndFocus.0.is_null() && gti.hwndActive == w,
            )
        } else {
            (false, false)
        };
    let uia_root_focused = unsafe { root.CurrentHasKeyboardFocus() }
        .ok()
        .is_some_and(|b| b.as_bool());
    let uia_descendant_focused =
        unsafe { client.automation.GetFocusedElementBuildCache(&client.cache) }
            .ok()
            .is_some_and(|fe| client.under_root(root, &fe).is_ok());

    let is_key = gui_has_focus || uia_root_focused || uia_descendant_focused;
    let is_main = gui_active || is_key;
    (focusable, is_main, is_key)
}

pub(crate) fn select_window_local_preflight(
    w: HWND,
    pid: u32,
    record: &WindowRecord,
    reference: &Resolved,
    kind: WindowLocalKind,
    input_authorized: bool,
) -> Result<WindowLocalNativeFacts> {
    if !reference.placement_only || reference.scope.element.is_some() {
        return Err(fault(
            "exact_window_reference_required",
            "Window-local selection requires an exact window-only reference.",
        ));
    }
    if !record.visible || !record.enabled || record.minimized || record.cloaked != Some(false) {
        return Err(fault(
            "window_not_visible",
            "Target window must be visible, enabled, non-minimized and uncloaked.",
        ));
    }
    let hier = desktop::activity::window_hierarchy_facts(w, record);
    if hier["blocked_by_owned_popup"] == true {
        return Err(fault(
            "window_blocked_by_modal",
            "Target window is blocked by an active owned modal popup; bind the popup explicitly.",
        ));
    }
    let uipi = desktop::integrity::inspect_target_process(pid);
    let client = Client::new()?;
    let root = client.root(w)?;
    let role_ok = unsafe { root.CurrentControlType() }
        .ok()
        .is_some_and(|ct| ct == UIA_WindowControlTypeId);
    let app_custody = match desktop::activity::current_foreground_state() {
        Ok(fg) if fg.pid == pid && fg.window != record.window => {
            ApplicationFocusCustody::ActiveForeignSibling
        }
        Ok(_) => ApplicationFocusCustody::NoActiveForeignSibling,
        Err(_) => ApplicationFocusCustody::Unknown,
    };
    let (focusable, is_main, is_key) = query_window_focus_axes(&client, &root, w);
    // Win32 has no separate non-key AXMain setter; allow zero-write confirmation if already active,
    // otherwise report main_writable=false so Main never silently becomes a Key setter.
    let main_writable = bool_read(is_main);
    Ok(WindowLocalNativeFacts {
        kind,
        platform: FocusPlatform::Windows,
        application_focus_custody: app_custody,
        input_principal: if input_authorized && uipi.uipi_blocked != Some(true) {
            ExactEvidence::Verified
        } else {
            ExactEvidence::Different
        },
        accessibility_permission: ExactEvidence::Verified,
        retained_window: if role_ok {
            ExactEvidence::Verified
        } else {
            ExactEvidence::Different
        },
        provider_lifetime: ExactEvidence::Verified,
        process_lifetime: ExactEvidence::Verified,
        cg_window_binding: ExactEvidence::Verified,
        native_context: ExactEvidence::Verified,
        probe_origin: ProbeOrigin::FreshExactObject,
        main_writable,
        focused_writable: focusable,
        window_main: bool_read(is_main),
        application_main_window_cf_match: bool_read(is_main),
        window_focused: bool_read(is_key),
        application_focused_window_cf_match: bool_read(is_key),
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn select_window_local_execute(
    w: HWND,
    pid: u32,
    record: &WindowRecord,
    reference: &Resolved,
    kind: WindowLocalKind,
    plan: WindowLocalWritePlan,
    input_authorized: bool,
    counters: &mut input::Counters,
) -> Result<WindowLocalReadback> {
    let os_foreground_before = desktop::activity::current_foreground_state().ok();
    let pre = select_window_local_preflight(w, pid, record, reference, kind, input_authorized)?;
    let already = match kind {
        WindowLocalKind::Main => pre.window_main.value == Some(true),
        WindowLocalKind::Key => pre.window_focused.value == Some(true),
    };
    if plan == WindowLocalWritePlan::NoWriteAlreadySelected || already {
        let os_foreground_after = desktop::activity::current_foreground_state().ok();
        return Ok(WindowLocalReadback {
            kind,
            write_plan: WindowLocalWritePlan::NoWriteAlreadySelected,
            setter_attempt: FocusSetterAttempt::NotAttempted,
            setter_status: None,
            window_main: pre.window_main,
            application_main_window_cf_match: pre.application_main_window_cf_match,
            window_focused: pre.window_focused,
            application_focused_window_cf_match: pre.application_focused_window_cf_match,
            os_foreground_before,
            os_foreground_after,
            public_application_custody: None,
        });
    }
    if kind != WindowLocalKind::Key {
        return Err(fault(
            "window_local_kind_unsupported",
            "Windows UIA supports Key window focus via SetFocus; Main is not a Key fallback.",
        ));
    }
    require_uipi_compatible(pid)?;
    input::physical_input_clear(false)?;
    let client = Client::new()?;
    let root = client.root(w)?;
    checkpoint("uia_before_window_local_set_focus")?;
    let count_before = counters.total_dispatches();
    let call = native_call("uia_window_local_set_focus")?;
    counters.uia_actions += 1;
    let hr = unsafe { root.SetFocus() };
    drop(call);
    let count_after = counters.total_dispatches();
    let native_status = hr.err().map(|e| e.code().0).unwrap_or(0);
    if native_status != 0 {
        let mut err = fault(
            "window_local_selection_unconfirmed",
            "IUIAutomationElement::SetFocus did not confirm window focus; inspect native state, never replay.",
        );
        err.diagnostic = Some(Box::new(json!({
            "version": 1,
            "operation_kind": "window_local_selection",
            "kind": "key",
            "attribute": "UIAHasKeyboardFocus",
            "native_window_role": "UIAWindow",
            "api": "IUIAutomationElement::SetFocus",
            "native_setter_attempts": 1,
            "native_dispatch_counter_known": true,
            "native_call_pending": false,
            "native_resources_released": true,
            "native_setter_attempted": true,
            "native_status": native_status,
            "held_input_resources": false,
            "replay_allowed": false,
            "native_dispatch_count_before": count_before,
            "native_dispatch_count_after": count_after,
        })));
        return Err(err);
    }
    let settle_until = Instant::now() + Duration::from_millis(150);
    let (_, mut is_main, mut is_key) = query_window_focus_axes(&client, &root, w);
    while !is_key && Instant::now() < settle_until {
        std::thread::sleep(Duration::from_millis(15));
        let (_, m, k) = query_window_focus_axes(&client, &root, w);
        is_main = m;
        is_key = k;
    }
    let os_foreground_after = desktop::activity::current_foreground_state().ok();
    Ok(WindowLocalReadback {
        kind,
        write_plan: WindowLocalWritePlan::SetAttributeTrueOnce,
        setter_attempt: FocusSetterAttempt::Attempted,
        setter_status: Some(0),
        window_main: bool_read(is_main),
        application_main_window_cf_match: bool_read(is_main),
        window_focused: bool_read(is_key),
        application_focused_window_cf_match: bool_read(is_key),
        os_foreground_before,
        os_foreground_after,
        public_application_custody: None,
    })
}
