//! Bounded UIA traversal extensions: Chromium wake-up, transparent wrappers,
//! and exact scoped-root resolution.
use super::*;
use crate::uia_semantics::{
    UIA_ACTION_EXPAND_COLLAPSE, UIA_ACTION_INVOKE, UIA_ACTION_SCROLL_INTO_VIEW, UIA_ACTION_SELECT,
    UIA_ACTION_TOGGLE, UIA_TREE_MAX_DEPTH, UIA_TREE_MAX_DURATION_MS, UIA_TREE_MAX_NODES,
    UIA_TREE_MAX_TRANSPARENT_WRAPPERS, UIA_TREE_RAW_MAX_DEPTH, is_chromium_uia_window_class,
    is_excluded_wechat_process, is_transparent_web_wrapper,
};
use std::{
    collections::{HashSet, VecDeque},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, IsWindow, OBJID_CLIENT, SMTO_ABORTIFHUNG, SMTO_NORMAL, SendMessageTimeoutW,
    WM_GETOBJECT,
};

const MAX_WAKE_PROBES: usize = 256;
static WAKE_PROBED: OnceLock<Mutex<HashSet<(usize, u32, String)>>> = OnceLock::new();

pub(super) fn maybe_wake_chromium_uia(w: HWND, pid: u32, epoch: &str) -> bool {
    if !unsafe { IsWindow(Some(w)) }.as_bool() {
        return false;
    }
    let mut class_buf = [0u16; 128];
    let class_len = unsafe { GetClassNameW(w, &mut class_buf) } as usize;
    if class_len == 0
        || !is_chromium_uia_window_class(&String::from_utf16_lossy(
            &class_buf[..class_len.min(class_buf.len())],
        ))
    {
        return false;
    }
    if crate::desktop::integrity::process_name_for_pid(pid)
        .is_some_and(|name| is_excluded_wechat_process(&name))
    {
        return false;
    }
    let key = (w.0 as usize, pid, epoch.to_owned());
    let probes = WAKE_PROBED.get_or_init(|| Mutex::new(HashSet::new()));
    let Ok(mut probes) = probes.lock() else {
        return false;
    };
    if probes.contains(&key) {
        return false;
    }
    if probes.len() >= MAX_WAKE_PROBES {
        if let Some(evicted) = probes.iter().next().cloned() {
            probes.remove(&evicted);
        } else {
            return false;
        }
    }
    probes.insert(key);
    drop(probes);
    let mut result = 0usize;
    unsafe {
        let _ = SendMessageTimeoutW(
            w,
            WM_GETOBJECT,
            WPARAM(0),
            LPARAM(OBJID_CLIENT.0 as isize),
            SMTO_ABORTIFHUNG | SMTO_NORMAL,
            250,
            Some(&mut result),
        );
    }
    std::thread::sleep(Duration::from_millis(120));
    true
}

fn cached_bool(e: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> Option<bool> {
    let variant = unsafe { e.GetCachedPropertyValueEx(property, true) }.ok()?;
    (unsafe { variant.Anonymous.Anonymous.vt } == VT_BOOL)
        .then(|| unsafe { variant.Anonymous.Anonymous.Anonymous.boolVal }.as_bool())
}

fn cached_text(e: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> Option<String> {
    unsafe { e.GetCachedPropertyValueEx(property, true) }
        .ok()
        .filter(|variant| unsafe { variant.Anonymous.Anonymous.vt } == VT_BSTR)
        .map(|variant| unsafe { variant.Anonymous.Anonymous.Anonymous.bstrVal.to_string() })
}

fn cached_actions(e: &IUIAutomationElement) -> Vec<String> {
    [
        (UIA_IsInvokePatternAvailablePropertyId, UIA_ACTION_INVOKE),
        (UIA_IsTogglePatternAvailablePropertyId, UIA_ACTION_TOGGLE),
        (
            UIA_IsExpandCollapsePatternAvailablePropertyId,
            UIA_ACTION_EXPAND_COLLAPSE,
        ),
        (
            UIA_IsSelectionItemPatternAvailablePropertyId,
            UIA_ACTION_SELECT,
        ),
        (
            UIA_IsScrollItemPatternAvailablePropertyId,
            UIA_ACTION_SCROLL_INTO_VIEW,
        ),
    ]
    .into_iter()
    .filter(|(property, _)| cached_bool(e, *property) == Some(true))
    .map(|(_, action)| action.to_owned())
    .collect()
}

pub(super) fn is_cached_transparent_web_wrapper(e: &IUIAutomationElement) -> bool {
    if unsafe { e.CachedIsPassword() }
        .ok()
        .map(|value| value.as_bool())
        == Some(true)
    {
        return false;
    }
    let role = unsafe { e.CachedControlType() }
        .ok()
        .map(|control| crate::uia_semantics::control_type_role(control.0));
    let name = cached_text(e, UIA_NamePropertyId);
    let automation_id = cached_text(e, UIA_AutomationIdPropertyId);
    let help_text = cached_text(e, UIA_HelpTextPropertyId);
    let value = cached_text(e, UIA_ValueValuePropertyId);
    is_transparent_web_wrapper(
        role.as_deref(),
        name.as_deref(),
        automation_id.as_deref(),
        help_text.as_deref(),
        value.as_deref(),
        &cached_actions(e),
    )
}

fn stale_root() -> rwi_core::Fault {
    fault(
        "stale_reference",
        "root_element is expired, missing, or does not belong to this bound window/epoch.",
    )
}

fn resolve_scoped_root(
    client: &Client,
    window_root: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    start: Instant,
) -> Result<IUIAutomationElement> {
    if let Ok(sample) = focus::read(client, window_root)
        && actions::element_id(w, pid, epoch, &sample.runtime) == wanted
    {
        client
            .under_root(window_root, &sample.element)
            .map_err(|_| stale_root())?;
        return Ok(sample.element);
    }
    let mut queue = VecDeque::from([(window_root.clone(), 0usize)]);
    let mut visited = 0usize;
    while let Some((element, raw_depth)) = queue.pop_front() {
        checkpoint("uia_scoped_root_bfs")?;
        visited += 1;
        if visited > UIA_TREE_MAX_NODES
            || start.elapsed() > Duration::from_millis(UIA_TREE_MAX_DURATION_MS)
        {
            break;
        }
        if runtime_id(&element)
            .ok()
            .is_some_and(|rid| actions::element_id(w, pid, epoch, &rid) == wanted)
        {
            client
                .under_root(window_root, &element)
                .map_err(|_| stale_root())?;
            return Ok(element);
        }
        if raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
            continue;
        }
        let Some(mut next) = client.related(&element, 0)? else {
            continue;
        };
        queue.push_back((next.clone(), raw_depth + 1));
        let mut siblings = 1usize;
        while siblings < 256 && queue.len() + visited < UIA_TREE_MAX_NODES + 64 {
            checkpoint("uia_scoped_root_sibling")?;
            let Some(sibling) = client.related(&next, 1)? else {
                break;
            };
            queue.push_back((sibling.clone(), raw_depth + 1));
            next = sibling;
            siblings += 1;
        }
    }
    Err(stale_root())
}

fn budget_message() -> String {
    format!(
        "{UIA_TREE_MAX_NODES} nodes / {UIA_TREE_MAX_DURATION_MS} ms cooperative traversal budget"
    )
}

#[allow(clippy::too_many_arguments)]
fn enqueue_children(
    client: &Client,
    element: &IUIAutomationElement,
    queue: &mut VecDeque<(IUIAutomationElement, usize, usize, Option<usize>)>,
    logical_depth: usize,
    raw_depth: usize,
    parent_element_idx: Option<usize>,
    reader: &mut observation::Reader<'_>,
    start: Instant,
    budget: Duration,
) -> Result<Option<String>> {
    let call = native_call("uia_first_child")?;
    let child = client.related(element, 0);
    drop(call);
    let mut next = match child {
        Ok(Some(next)) => next,
        Ok(None) => return Ok(None),
        Err(error) => return Ok(Some(error.to_string())),
    };
    if queue.len() + reader.details.len() >= UIA_TREE_MAX_NODES + 64 {
        if let Some(idx) = parent_element_idx {
            reader.mark_children_truncated(idx);
        }
        return Ok(Some(budget_message()));
    }
    queue.push_back((
        next.clone(),
        logical_depth,
        raw_depth + 1,
        parent_element_idx,
    ));
    let mut siblings_enqueued = 1usize;
    while siblings_enqueued < 256 && queue.len() + reader.details.len() < UIA_TREE_MAX_NODES + 64 {
        checkpoint("uia_walk_sibling")?;
        if start.elapsed() > budget {
            if let Some(idx) = parent_element_idx {
                reader.mark_children_truncated(idx);
            }
            return Ok(Some(budget_message()));
        }
        let call = native_call("uia_next_sibling")?;
        let sibling = client.related(&next, 1);
        drop(call);
        match sibling {
            Ok(Some(sibling)) => {
                queue.push_back((
                    sibling.clone(),
                    logical_depth,
                    raw_depth + 1,
                    parent_element_idx,
                ));
                next = sibling;
                siblings_enqueued += 1;
            }
            Ok(None) => break,
            Err(error) => return Ok(Some(error.to_string())),
        }
    }
    if siblings_enqueued >= 256 || queue.len() + reader.details.len() >= UIA_TREE_MAX_NODES + 64 {
        if let Some(idx) = parent_element_idx {
            reader.mark_children_truncated(idx);
        }
        return Ok(Some(budget_message()));
    }
    Ok(None)
}

fn mark_queued_parents(
    reader: &mut observation::Reader<'_>,
    queue: &VecDeque<(IUIAutomationElement, usize, usize, Option<usize>)>,
) {
    let parents: HashSet<usize> = queue.iter().filter_map(|item| item.3).collect();
    for parent in parents {
        reader.mark_children_truncated(parent);
    }
}

fn walk_once<'a>(
    client: &'a Client,
    w: HWND,
    pid: u32,
    epoch: &'a str,
    window_root: &IUIAutomationElement,
    traversal_root: IUIAutomationElement,
    start: Instant,
) -> Result<(
    observation::Reader<'a>,
    Option<String>,
    Option<String>,
    usize,
)> {
    let (focused, focus_unavailable) = match focus::read(client, window_root) {
        Ok(sample) => (Some(sample), None),
        Err(error) if error.code == "operation_cancelled" || error.code == "operation_deadline" => {
            return Err(error);
        }
        Err(error) => (None, Some(error.code)),
    };
    let (_, _, blocked_by_modal) = root_window_state(window_root);
    let (window_bounds, window_blocked) = root_window_context(w, blocked_by_modal);
    let mut reader = observation::Reader::new(
        client,
        w,
        pid,
        epoch,
        start,
        focused.as_ref().map(|sample| sample.runtime.clone()),
        window_bounds,
        window_blocked,
    );
    if let Some(focused) = focused {
        reader.append(&focused.element, None)?;
    }
    let mut queue = VecDeque::from([(traversal_root, 0usize, 0usize, None)]);
    let mut truncation = None;
    let mut skipped_transparent_wrappers = 0usize;
    let budget = Duration::from_millis(UIA_TREE_MAX_DURATION_MS);
    while let Some((element, logical_depth, raw_depth, parent_element_idx)) = queue.pop_front() {
        checkpoint("uia_walk_node")?;
        if reader.details.len() >= UIA_TREE_MAX_NODES
            || reader.elements.len() >= 384
            || start.elapsed() > budget
        {
            truncation = Some(budget_message());
            if let Some(idx) = parent_element_idx {
                reader.mark_children_truncated(idx);
            }
            break;
        }
        let transparent = logical_depth > 0 && is_cached_transparent_web_wrapper(&element);
        if transparent && skipped_transparent_wrappers < UIA_TREE_MAX_TRANSPARENT_WRAPPERS {
            skipped_transparent_wrappers += 1;
            if raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
                if let Some(idx) = parent_element_idx {
                    reader.mark_children_truncated(idx);
                }
                truncation = Some(format!(
                    "raw depth {UIA_TREE_RAW_MAX_DEPTH} limit; coverage incomplete"
                ));
                break;
            }
            if let Some(reason) = enqueue_children(
                client,
                &element,
                &mut queue,
                logical_depth,
                raw_depth,
                parent_element_idx,
                &mut reader,
                start,
                budget,
            )? {
                truncation = Some(reason);
                break;
            }
            continue;
        }
        let element_idx = reader.append(&element, Some(logical_depth))?;
        if logical_depth >= UIA_TREE_MAX_DEPTH {
            if let Some(idx) = element_idx {
                reader.mark_children_truncated(idx);
            }
            truncation = Some(format!(
                "depth {UIA_TREE_MAX_DEPTH} limit; coverage incomplete"
            ));
            continue;
        }
        if raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
            if let Some(idx) = element_idx {
                reader.mark_children_truncated(idx);
            }
            truncation = Some(format!(
                "raw depth {UIA_TREE_RAW_MAX_DEPTH} limit; coverage incomplete"
            ));
            continue;
        }
        let next_parent = element_idx.or(parent_element_idx);
        if let Some(reason) = enqueue_children(
            client,
            &element,
            &mut queue,
            logical_depth + 1,
            raw_depth,
            next_parent,
            &mut reader,
            start,
            budget,
        )? {
            truncation = Some(reason);
            break;
        }
    }
    mark_queued_parents(&mut reader, &queue);
    checkpoint("uia_walk_returned")?;
    Ok((
        reader,
        truncation,
        focus_unavailable,
        skipped_transparent_wrappers,
    ))
}

pub(super) fn walk_scoped(
    w: HWND,
    pid: u32,
    epoch: &str,
    root_element: Option<&str>,
) -> Result<Walk> {
    let start = Instant::now();
    let client = Client::new()?;
    let window_root = client.root(w)?;
    let mut root_runtime_id = runtime_id(&window_root)?;
    let (modal, interaction_state, blocked_by_modal) = root_window_state(&window_root);
    let traversal_root = match root_element {
        Some(wanted) => resolve_scoped_root(&client, &window_root, w, pid, epoch, wanted, start)?,
        None => window_root.clone(),
    };
    let (mut reader, mut truncation, mut focus_unavailable, mut skipped_transparent_wrappers) =
        walk_once(&client, w, pid, epoch, &window_root, traversal_root, start)?;
    let mut chromium_uia_wake_attempted = false;
    if root_element.is_none()
        && reader.elements.len() <= 2
        && maybe_wake_chromium_uia(w, pid, epoch)
    {
        chromium_uia_wake_attempted = true;
        let retry_root = client.root(w)?;
        root_runtime_id = runtime_id(&retry_root)?;
        let retry = walk_once(
            &client,
            w,
            pid,
            epoch,
            &retry_root,
            retry_root.clone(),
            start,
        )?;
        reader = retry.0;
        truncation = retry.1;
        focus_unavailable = retry.2;
        skipped_transparent_wrappers = retry.3;
    }
    checkpoint("uia_walk_returned")?;
    let complete = truncation.is_none();
    let document_state = reader.documents.finish(complete);
    Ok(Walk {
        root_runtime_id,
        elements: reader.elements,
        details: reader.details,
        modal,
        interaction_state,
        blocked_by_modal,
        complete,
        truncation,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.,
        focus_unavailable,
        document_state,
        document_context_unavailable: reader.documents.unavailable,
        chromium_uia_wake_attempted,
        skipped_transparent_wrappers,
    })
}
