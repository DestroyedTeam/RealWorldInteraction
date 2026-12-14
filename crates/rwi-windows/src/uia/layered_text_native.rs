//! Native Windows UIA adapter for fail-closed layered-text overlay equivalence
//! (`BUG-C1-02`: VS Code / Electron Monaco `<textarea>` covered by sibling
//! `.view-lines` `UIAText`/`UIAGroup`).
use super::*;
use crate::uia_layered_text::{
    LayeredTextFacts, OverlayRole, ParentStep, classify_uia_overlay_role,
    layered_text_overlay_allowed,
};
use crate::uia_semantics::control_type_role;
use crate::uia_walk::is_abort_fault;

fn current_bool_prop(
    e: &IUIAutomationElement,
    prop: UIA_PROPERTY_ID,
    ignore_default: bool,
) -> Option<bool> {
    let variant = unsafe { e.GetCurrentPropertyValueEx(prop, ignore_default) }.ok()?;
    (unsafe { variant.Anonymous.Anonymous.vt } == VT_BOOL)
        .then(|| unsafe { variant.Anonymous.Anonymous.Anonymous.boolVal }.as_bool())
}

fn current_is_passive_overlay(e: &IUIAutomationElement) -> bool {
    for prop in [
        UIA_IsInvokePatternAvailablePropertyId,
        UIA_IsTogglePatternAvailablePropertyId,
        UIA_IsExpandCollapsePatternAvailablePropertyId,
        UIA_IsSelectionItemPatternAvailablePropertyId,
    ] {
        if current_bool_prop(e, prop, false) != Some(false) {
            return false;
        }
    }
    true
}

fn element_contains_point(e: &IUIAutomationElement, point: [f64; 2]) -> bool {
    let Ok(r) = (unsafe { e.CurrentBoundingRectangle() }) else {
        return false;
    };
    r.right > r.left
        && r.bottom > r.top
        && point[0] >= f64::from(r.left)
        && point[0] < f64::from(r.right)
        && point[1] >= f64::from(r.top)
        && point[1] < f64::from(r.bottom)
}

fn is_win32_password_for_pids(
    client: &Client,
    node: &IUIAutomationElement,
    window_pid: u32,
    owner_pid: u32,
    deadline: Instant,
) -> bool {
    let rem = || {
        deadline
            .checked_duration_since(Instant::now())
            .unwrap_or_default()
    };
    let r1 = rem();
    if r1.is_zero() || actions::is_win32_password_edit_hwnd_within(client, node, window_pid, r1) {
        return true;
    }
    if owner_pid != window_pid {
        let r2 = rem();
        if r2.is_zero() || actions::is_win32_password_edit_hwnd_within(client, node, owner_pid, r2)
        {
            return true;
        }
    }
    false
}

/// Fast-path role prefilter so non-text/non-group hit mismatches incur zero
/// extra lookup or COM cache setup.
pub(super) fn is_layered_text_overlay_candidate(hit: &IUIAutomationElement) -> Result<bool> {
    let _call = native_call("uia_layered_text_hit_role")?;
    let role = unsafe { hit.CurrentControlType() }
        .ok()
        .map(|c| control_type_role(c.0));
    Ok(matches!(role.as_deref(), Some("UIAText" | "UIAGroup")))
}

/// Fail-closed check proving `hit` is a same-window, same-provider passive
/// `UIAText`/`UIAGroup` sibling overlay sharing a passive editor-local
/// container with plain writable `UIAEdit` `target`. Uses an identity-only
/// empty `CacheRequest` and 3-node `under_root_until` to stay well inside 80ms.
pub(super) fn equivalent_layered_text_overlay(
    client: &Client,
    window_root: &IUIAutomationElement,
    target: &IUIAutomationElement,
    hit: &IUIAutomationElement,
    window_pid: u32,
    point: [f64; 2],
    deadline: Instant,
) -> Result<bool> {
    let deadline = deadline.min(Instant::now() + Duration::from_millis(80));
    let deadline_exceeded = || Instant::now() >= deadline;
    checkpoint("uia_layered_text_preflight")?;
    if deadline_exceeded() {
        return Ok(false);
    }
    // Fast-path target control-type prefilter: only `UIAEdit` targets can ever
    // satisfy layered-text equivalence, avoiding ~15 live COM RPCs per occluded
    // non-edit control behind command palettes, toasts, or sticky headers.
    let target_is_edit = {
        let _call = native_call("uia_layered_text_target_role")?;
        unsafe { target.CurrentControlType() }.ok() == Some(UIA_EditControlTypeId)
    };
    if !target_is_edit || !is_layered_text_overlay_candidate(hit)? {
        return Ok(false);
    }
    let target_provider_pid = {
        let _call = native_call("uia_layered_text_target_pid")?;
        unsafe { target.CurrentProcessId() }.ok().filter(|&p| p > 0)
    };
    let Some(owner_pid) = target_provider_pid else {
        return Ok(false);
    };
    let owner_pid_u32 = owner_pid as u32;
    let id_client = client.with_identity_cache()?;

    layered_text_overlay_allowed(
        target,
        hit,
        deadline_exceeded,
        || checkpoint("uia_layered_text_step"),
        |node| {
            let _call = native_call("uia_layered_text_runtime_id")?;
            Ok(runtime_id(node).ok())
        },
        |node, is_original, is_hit| {
            checkpoint("uia_layered_text_inspect")?;
            if deadline_exceeded() {
                return Ok(LayeredTextFacts {
                    role: OverlayRole::Other,
                    same_provider: false,
                    same_window: false,
                    contains_point: false,
                    onscreen: false,
                    plain_non_password: false,
                    enabled: false,
                    writable: false,
                    passive_overlay: false,
                });
            }
            let _call = native_call("uia_layered_text_props")?;
            let same_provider = unsafe { node.CurrentProcessId() }.ok() == Some(owner_pid);
            let role_name = unsafe { node.CurrentControlType() }
                .ok()
                .map(|c| control_type_role(c.0));
            let is_dialog = current_bool_prop(node, UIA_IsDialogPropertyId, false);
            let aria_role = unsafe { node.CurrentAriaRole() }
                .ok()
                .map(|b| b.to_string());
            let localized = unsafe { node.CurrentLocalizedControlType() }
                .ok()
                .map(|b| b.to_string());
            let role = classify_uia_overlay_role(
                role_name.as_deref(),
                is_dialog,
                aria_role.as_deref(),
                localized.as_deref(),
            );
            let contains_point = if is_original || is_hit {
                element_contains_point(node, point)
            } else {
                true
            };
            let onscreen = if is_original || is_hit {
                unsafe { node.CurrentIsOffscreen() }
                    .ok()
                    .map(|b| b.as_bool())
                    == Some(false)
            } else {
                true
            };
            let plain_non_password = if is_original || is_hit {
                unsafe { node.CurrentIsPassword() }
                    .ok()
                    .map(|b| b.as_bool())
                    == Some(false)
                    && !is_win32_password_for_pids(
                        &id_client,
                        node,
                        window_pid,
                        owner_pid_u32,
                        deadline,
                    )
            } else {
                true
            };
            let enabled = if is_original {
                unsafe { node.CurrentIsEnabled() }.ok().map(|b| b.as_bool()) == Some(true)
            } else {
                true
            };
            let writable = if is_original {
                require_writable(node).is_ok()
            } else {
                false
            };
            let passive_overlay = if !is_original {
                current_is_passive_overlay(node)
            } else {
                false
            };
            Ok(LayeredTextFacts {
                role,
                same_provider,
                same_window: true,
                contains_point,
                onscreen,
                plain_non_password,
                enabled,
                writable,
                passive_overlay,
            })
        },
        |node| {
            let _call = native_call("uia_layered_text_parent")?;
            match id_client.related(node, 2) {
                Ok(Some(next)) => Ok(ParentStep::Parent(next)),
                Ok(None) => Ok(ParentStep::RootEnd),
                Err(err) if is_abort_fault(&err) => Err(err),
                Err(_) => Ok(ParentStep::Unavailable),
            }
        },
        |node| {
            let _call = native_call("uia_layered_text_is_root")?;
            Ok(
                unsafe { id_client.automation.CompareElements(window_root, node) }
                    .ok()
                    .is_some_and(|b| b.as_bool()),
            )
        },
        |node| match id_client.under_root_until(window_root, node, deadline) {
            Ok(()) => Ok(true),
            Err(err) if is_abort_fault(&err) => Err(err),
            Err(_) => Ok(false),
        },
        |lhs, rhs| {
            let _call = native_call("uia_layered_text_same_el")?;
            Ok(unsafe { id_client.automation.CompareElements(lhs, rhs) }
                .ok()
                .is_some_and(|b| b.as_bool()))
        },
    )
}
