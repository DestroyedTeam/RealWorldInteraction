//! Background-first Windows UIA semantic actions and exact element locator.
//! Every mutation re-proves native root ancestry, UIPI compatibility, non-password
//! classification and enabled state; zero cursor/keyboard/focus-stealing fallback.
mod text_focus;
mod win32_text;
mod window_local;
pub(crate) use text_focus::{
    focus_element_execute, focus_element_preflight, set_text_execute, set_text_preflight,
};
pub(crate) use window_local::{select_window_local_execute, select_window_local_preflight};

use super::*;
use crate::{
    desktop::integrity::require_uipi_compatible,
    input::Counters,
    uia_semantics::{
        UIA_ACTION_EXPAND_COLLAPSE, UIA_ACTION_INVOKE, UIA_ACTION_SCROLL_INTO_VIEW,
        UIA_ACTION_SELECT, UIA_ACTION_TOGGLE, UIA_TREE_MAX_DEPTH, UIA_TREE_MAX_DURATION_MS,
        UIA_TREE_MAX_NODES,
    },
};
use rwi_core::Resolved;
use std::collections::VecDeque;

pub(super) fn element_id(w: HWND, pid: u32, epoch: &str, runtime: &[i32]) -> String {
    digest(format!("{}:{pid}:{epoch}:{runtime:?}", window_id(w)).as_bytes())
}

fn find_by_bfs(
    client: &Client,
    root: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    start: Instant,
) -> Result<IUIAutomationElement> {
    let mut queue = VecDeque::new();
    queue.push_back((root.clone(), 0usize));
    let mut visited = 0usize;
    let budget = Duration::from_millis(UIA_TREE_MAX_DURATION_MS);
    while let Some((e, depth)) = queue.pop_front() {
        checkpoint("uia_exact_bfs")?;
        visited += 1;
        if visited > UIA_TREE_MAX_NODES || start.elapsed() > budget {
            return Err(fault(
                "uia_target_not_found_in_budget",
                "Exact UIA element was not reached within the bounded traversal; reobserve.",
            ));
        }
        if let Ok(rid) = runtime_id(&e)
            && element_id(w, pid, epoch, &rid) == wanted
        {
            return Ok(e);
        }
        if depth < UIA_TREE_MAX_DEPTH
            && let Ok(Some(mut next)) = client.related(&e, 0)
        {
            queue.push_back((next.clone(), depth + 1));
            let mut siblings = 1usize;
            while siblings < 256 && queue.len() + visited < UIA_TREE_MAX_NODES + 64 {
                checkpoint("uia_exact_bfs_sibling")?;
                if start.elapsed() > budget {
                    break;
                }
                match client.related(&next, 1) {
                    Ok(Some(s)) => {
                        queue.push_back((s.clone(), depth + 1));
                        next = s;
                        siblings += 1;
                    }
                    _ => break,
                }
            }
        }
    }
    Err(fault(
        "uia_target_changed",
        "Exact UIA runtime ID no longer exists under the bound window; reobserve.",
    ))
}

/// Locate one exact UIA element under `root`, working on both foreground and
/// background/occluded windows: O(1) focus check -> unoccluded point hit -> bounded BFS.
#[allow(clippy::too_many_arguments)]
pub(super) fn locate_exact_element(
    client: &Client,
    root: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    point_hint: [f64; 2],
    start: Instant,
) -> Result<(IUIAutomationElement, Option<Vec<i32>>, Option<String>)> {
    let (focused, focus_unavailable) = match focus::read(client, root) {
        Ok(sample) => (Some(sample), None),
        Err(e) if e.code == "operation_cancelled" || e.code == "operation_deadline" => {
            return Err(e);
        }
        Err(e) => (None, Some(e.code)),
    };
    let focused_runtime = focused.as_ref().map(|f| f.runtime.clone());
    if let Some(sample) = focused
        && element_id(w, pid, epoch, &sample.runtime) == wanted
    {
        return Ok((sample.element, focused_runtime, focus_unavailable));
    }
    if hit_window(point_hint).as_deref() == Some(window_id(w).as_str())
        && let Ok(mut e) = unsafe {
            client.automation.ElementFromPointBuildCache(
                POINT {
                    x: point_hint[0].round() as i32,
                    y: point_hint[1].round() as i32,
                },
                &client.cache,
            )
        }
    {
        for _ in 0..UIA_TREE_MAX_DEPTH {
            checkpoint("uia_point_hint_ancestry")?;
            if start.elapsed() > Duration::from_millis(UIA_TREE_MAX_DURATION_MS) {
                break;
            }
            if let Ok(rid) = runtime_id(&e)
                && element_id(w, pid, epoch, &rid) == wanted
                && client.under_root(root, &e).is_ok()
            {
                return Ok((e, focused_runtime, focus_unavailable));
            }
            let is_root = unsafe { client.automation.CompareElements(root, &e) }
                .ok()
                .is_some_and(|b| b.as_bool());
            if is_root {
                break;
            }
            match client.related(&e, 2) {
                Ok(Some(parent)) => e = parent,
                _ => break,
            }
        }
    }
    let e = find_by_bfs(client, root, w, pid, epoch, wanted, start)?;
    Ok((e, focused_runtime, focus_unavailable))
}

fn verify_actionable_element(
    client: &Client,
    root: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    e: &IUIAutomationElement,
) -> Result<()> {
    if element_id(w, pid, epoch, &runtime_id(e)?) != wanted {
        return Err(fault(
            "uia_target_changed",
            "Refreshed UIA element runtime ID no longer matches; no action dispatched.",
        ));
    }
    client.under_root(root, e)?;
    if api("uia_provider_unknown", unsafe { e.CurrentProcessId() })? <= 0 {
        return Err(fault(
            "uia_provider_unknown",
            "Target element provider PID is invalid; no action dispatched.",
        ));
    }
    if api("uia_password_unknown", unsafe { e.CurrentIsPassword() })?.as_bool() {
        return Err(fault(
            "sensitive_target_refused",
            "Native UIA actions never operate on password fields.",
        ));
    }
    if !api("uia_enabled_unknown", unsafe { e.CurrentIsEnabled() })?.as_bool() {
        return Err(fault(
            "element_disabled",
            "Target UIA element is disabled; no action dispatched.",
        ));
    }
    Ok(())
}

/// Execute one advertised background-safe Windows UIA pattern action without
/// stealing focus or moving the hardware pointer.
pub(crate) fn perform_action(
    w: HWND,
    pid: u32,
    epoch: &str,
    target: &Resolved,
    action: &str,
    counters: &mut Counters,
) -> Result<Option<bool>> {
    let wanted = target.scope.element.as_deref().ok_or_else(|| {
        fault(
            "exact_element_required",
            "Native UIA action requires an exact observed element ID.",
        )
    })?;
    require_uipi_compatible(pid)?;
    let start = Instant::now();
    let client = Client::new()?;
    let root = client.root(w)?;
    let (e, _, _) =
        locate_exact_element(&client, &root, w, pid, epoch, wanted, target.point, start)?;
    verify_actionable_element(&client, &root, w, pid, epoch, wanted, &e)?;
    checkpoint("before_uia_native_action")?;
    let (api_name, result): (&'static str, windows::core::Result<()>) = match action {
        UIA_ACTION_INVOKE => {
            let pat = pattern::<IUIAutomationInvokePattern>(&e, UIA_InvokePatternId)?.ok_or_else(
                || {
                    fault(
                        "unsupported_action",
                        "Element does not expose UIA InvokePattern; no pointer fallback.",
                    )
                },
            )?;
            let _call = native_call("uia_invoke_pattern")?;
            counters.uia_actions += 1;
            ("UIAInvokePattern", unsafe { pat.Invoke() })
        }
        UIA_ACTION_TOGGLE => {
            let pat = pattern::<IUIAutomationTogglePattern>(&e, UIA_TogglePatternId)?.ok_or_else(
                || {
                    fault(
                        "unsupported_action",
                        "Element does not expose UIA TogglePattern; no pointer fallback.",
                    )
                },
            )?;
            let _call = native_call("uia_toggle_pattern")?;
            counters.uia_actions += 1;
            ("UIATogglePattern", unsafe { pat.Toggle() })
        }
        UIA_ACTION_EXPAND_COLLAPSE => {
            let pat = pattern::<IUIAutomationExpandCollapsePattern>(
                &e,
                UIA_ExpandCollapsePatternId,
            )?
            .ok_or_else(|| {
                fault(
                    "unsupported_action",
                    "Element does not expose UIA ExpandCollapsePattern; no pointer fallback.",
                )
            })?;
            let current_state = api("uia_expand_state_unknown", unsafe {
                pat.CurrentExpandCollapseState()
            })?;
            let _call = native_call("uia_expand_collapse_pattern")?;
            counters.uia_actions += 1;
            if current_state == ExpandCollapseState_Expanded {
                ("UIAExpandCollapsePattern", unsafe { pat.Collapse() })
            } else {
                ("UIAExpandCollapsePattern", unsafe { pat.Expand() })
            }
        }
        UIA_ACTION_SELECT => {
            let pat = pattern::<IUIAutomationSelectionItemPattern>(&e, UIA_SelectionItemPatternId)?
                .ok_or_else(|| {
                    fault(
                        "unsupported_action",
                        "Element does not expose UIA SelectionItemPattern; no pointer fallback.",
                    )
                })?;
            let _call = native_call("uia_selection_item_pattern")?;
            counters.uia_actions += 1;
            ("UIASelectionItemPattern", unsafe { pat.Select() })
        }
        UIA_ACTION_SCROLL_INTO_VIEW => {
            let pat = pattern::<IUIAutomationScrollItemPattern>(&e, UIA_ScrollItemPatternId)?
                .ok_or_else(|| {
                    fault(
                        "unsupported_action",
                        "Element does not expose UIA ScrollItemPattern; no pointer fallback.",
                    )
                })?;
            let _call = native_call("uia_scroll_item_pattern")?;
            counters.uia_actions += 1;
            ("UIAScrollItemPattern", unsafe { pat.ScrollIntoView() })
        }
        _ => {
            return Err(fault(
                "unsupported_action",
                "Unknown Windows UIA native action; use an advertised UIA pattern action.",
            ));
        }
    };
    if let Err(err) = result {
        let mut fault_err = fault(
            "native_action_unconfirmed",
            "Windows UIA pattern invocation returned an error; an application effect may still have occurred. Reobserve; never replay.",
        );
        fault_err.diagnostic = Some(Box::new(serde_json::json!({
            "api": api_name,
            "action": action,
            "hresult": format!("0x{:08x}", err.code().0 as u32),
            "held_input_resources": false,
            "replay_allowed": false,
        })));
        return Err(fault_err);
    }
    Ok(Some(true))
}
