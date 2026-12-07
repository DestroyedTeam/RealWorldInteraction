//! Portable pure-Rust algorithms for bounded Windows UIA traversal,
//! fail-closed Chromium lazy UIA wake-up, and scoped `root_element` resolution.
//! Compiled on Windows and in cross-platform tests so offline regressions exercise
//! the exact production state machines without fake shadow logic.
use crate::uia_semantics::{
    UIA_TREE_MAX_DEPTH, UIA_TREE_MAX_DURATION_MS, UIA_TREE_MAX_NODES,
    UIA_TREE_MAX_TRANSPARENT_WRAPPERS, UIA_TREE_RAW_MAX_DEPTH, is_chromium_uia_window_class,
    is_excluded_wechat_process,
};
use rwi_core::{Fault, Result, fault};
use std::{
    collections::{HashSet, VecDeque},
    sync::Mutex,
    time::Duration,
};

pub(crate) const MAX_WAKE_PROBES: usize = 256;
pub(crate) const CHROMIUM_WAKE_SETTLE_MS: u64 = 200;
pub(crate) const UIA_TREE_MAX_ELEMENTS: usize = 384;
pub(crate) const UIA_TREE_MAX_SIBLINGS_PER_NODE: usize = 256;
pub(crate) const UIA_TREE_QUEUE_HEADROOM: usize = UIA_TREE_MAX_NODES + 64;

pub(crate) fn is_abort_fault(error: &Fault) -> bool {
    matches!(
        error.code.as_str(),
        "operation_cancelled" | "operation_deadline"
    )
}

pub(crate) fn stale_root_fault() -> Fault {
    fault(
        "stale_reference",
        "root_element is expired, missing, or does not belong to this bound window/epoch.",
    )
}

pub(crate) fn budget_message() -> String {
    format!(
        "{UIA_TREE_MAX_NODES} nodes / {UIA_TREE_MAX_DURATION_MS} ms cooperative traversal budget"
    )
}

/// Returns `true` when an unscoped Chromium/Electron/WebView2 walk appears to have
/// seen only an empty surface or outer Views browser chrome without a materialized
/// web content `UIADocument` node.
pub(crate) fn needs_chromium_uia_wake(elements: &[rwi_core::Element]) -> bool {
    elements.len() <= 2
        || !elements
            .iter()
            .any(|element| element.role.as_deref() == Some("UIADocument"))
}

/// Host callbacks for `run_chromium_uia_wake`.
pub(crate) trait ChromiumWakeHost {
    fn is_window(&self) -> bool;
    /// Read-only executable path or process name for the target PID.
    /// Returning `None` MUST fail closed and suppress any Win32 message.
    fn process_identity(&self) -> Option<String>;
    fn window_class(&self) -> Option<String>;
    /// Sends `SendMessageTimeoutW(WM_GETOBJECT, 0, OBJID_CLIENT)` and returns
    /// `true` strictly when the Win32 call returned a non-zero status.
    fn send_wm_getobject(&mut self) -> bool;
    fn sleep(&mut self, duration: Duration);
}

/// Fail-closed, bounded, at-most-once Chromium/Electron/WebView2 UIA wake-up.
pub(crate) fn run_chromium_uia_wake(
    probes: &Mutex<HashSet<(usize, u32, String)>>,
    hwnd_raw: usize,
    pid: u32,
    epoch: &str,
    host: &mut impl ChromiumWakeHost,
) -> bool {
    if hwnd_raw == 0 || pid == 0 || !host.is_window() {
        return false;
    }
    // Fail closed BEFORE reading window class or sending any Win32 message:
    // unreadable/protected processes (`None`) or excluded WeChat/WeWork/WeCom
    // binaries are never sent `WM_GETOBJECT`.
    let Some(process_identity) = host.process_identity() else {
        return false;
    };
    if process_identity.trim().is_empty() || is_excluded_wechat_process(&process_identity) {
        return false;
    }
    let Some(class_name) = host.window_class() else {
        return false;
    };
    if !is_chromium_uia_window_class(&class_name) {
        return false;
    }
    let key = (hwnd_raw, pid, epoch.to_owned());
    let Ok(mut guard) = probes.lock() else {
        return false;
    };
    if guard.contains(&key) {
        return false;
    }
    if guard.len() >= MAX_WAKE_PROBES {
        if let Some(evicted) = guard.iter().next().cloned() {
            guard.remove(&evicted);
        } else {
            return false;
        }
    }
    guard.insert(key);
    drop(guard);
    if !host.send_wm_getobject() {
        return false;
    }
    host.sleep(Duration::from_millis(CHROMIUM_WAKE_SETTLE_MS));
    true
}

/// Host callbacks for `resolve_scoped_root_bfs`.
pub(crate) trait ScopedRootHost {
    type Node: Clone;

    fn checkpoint(&mut self, stage: &'static str) -> Result<()>;
    fn elapsed(&self) -> Duration;
    /// Returns `Ok(Some(node))` iff the authoritative focused element matches `wanted`.
    fn focused_if_matches(&mut self, wanted: &str) -> Result<Option<Self::Node>>;
    fn is_transparent(&mut self, node: &Self::Node) -> bool;
    fn element_id(&mut self, node: &Self::Node) -> Option<String>;
    fn verify_under_root(&mut self, node: &Self::Node) -> Result<()>;
    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
}

fn enqueue_scoped_children<H: ScopedRootHost>(
    host: &mut H,
    element: &H::Node,
    queue: &mut VecDeque<(H::Node, usize, usize)>,
    next_logical_depth: usize,
    raw_depth: usize,
    counted_visited: usize,
    budget: Duration,
) -> Result<()> {
    let first = match host.first_child(element) {
        Ok(Some(first)) => first,
        Ok(None) => return Ok(()),
        Err(error) if is_abort_fault(&error) => return Err(error),
        Err(_) => return Ok(()),
    };
    if queue.len() + counted_visited >= UIA_TREE_QUEUE_HEADROOM {
        return Ok(());
    }
    queue.push_back((first.clone(), next_logical_depth, raw_depth + 1));
    let mut next = first;
    let mut siblings = 1usize;
    loop {
        host.checkpoint("uia_scoped_root_sibling")?;
        if host.elapsed() > budget {
            break;
        }
        match host.next_sibling(&next) {
            Ok(Some(sibling)) => {
                if siblings >= UIA_TREE_MAX_SIBLINGS_PER_NODE
                    || queue.len() + counted_visited >= UIA_TREE_QUEUE_HEADROOM
                {
                    break;
                }
                queue.push_back((sibling.clone(), next_logical_depth, raw_depth + 1));
                next = sibling;
                siblings += 1;
            }
            Ok(None) => break,
            Err(error) if is_abort_fault(&error) => return Err(error),
            Err(_) => break,
        }
    }
    Ok(())
}

/// Locates `wanted` under `window_root` using the exact same transparent Web
/// container skipping and depth/node/wrapper budgets as `run_bounded_uia_walk`.
pub(crate) fn resolve_scoped_root_bfs<H: ScopedRootHost>(
    window_root: H::Node,
    wanted: &str,
    host: &mut H,
) -> Result<H::Node> {
    if wanted.trim().is_empty() {
        return Err(stale_root_fault());
    }
    if let Some(focused) = host.focused_if_matches(wanted)? {
        match host.verify_under_root(&focused) {
            Ok(()) => return Ok(focused),
            Err(error) if is_abort_fault(&error) => return Err(error),
            Err(_) => return Err(stale_root_fault()),
        }
    }
    let budget = Duration::from_millis(UIA_TREE_MAX_DURATION_MS);
    let mut queue = VecDeque::from([(window_root, 0usize, 0usize)]);
    let mut counted_visited = 0usize;
    let mut seen_ids = HashSet::new();
    let mut skipped_transparent_wrappers = 0usize;
    while let Some((element, logical_depth, raw_depth)) = queue.pop_front() {
        host.checkpoint("uia_scoped_root_bfs")?;
        if counted_visited >= UIA_TREE_MAX_NODES || host.elapsed() > budget {
            break;
        }
        let transparent = logical_depth > 0 && host.is_transparent(&element);
        if transparent && skipped_transparent_wrappers < UIA_TREE_MAX_TRANSPARENT_WRAPPERS {
            skipped_transparent_wrappers += 1;
            if raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
                continue;
            }
            enqueue_scoped_children(
                host,
                &element,
                &mut queue,
                logical_depth,
                raw_depth,
                counted_visited,
                budget,
            )?;
            continue;
        }
        let id = host.element_id(&element);
        if id.as_ref().is_none_or(|id| seen_ids.insert(id.clone())) {
            counted_visited += 1;
        }
        if id.as_deref() == Some(wanted) {
            match host.verify_under_root(&element) {
                Ok(()) => return Ok(element),
                Err(error) if is_abort_fault(&error) => return Err(error),
                Err(_) => return Err(stale_root_fault()),
            }
        }
        if logical_depth >= UIA_TREE_MAX_DEPTH || raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
            continue;
        }
        enqueue_scoped_children(
            host,
            &element,
            &mut queue,
            logical_depth + 1,
            raw_depth,
            counted_visited,
            budget,
        )?;
    }
    Err(stale_root_fault())
}

/// Host callbacks for `run_bounded_uia_walk`.
pub(crate) trait UiaWalkHost {
    type Node: Clone;
    type FocusSample;

    fn checkpoint(&mut self, stage: &'static str) -> Result<()>;
    fn elapsed(&self) -> Duration;
    /// Reads the authoritative window-level focus sample. Propagates cancellation/deadline;
    /// ordinary focus failures return `Ok((None, Some(code)))`.
    fn read_window_focused(&mut self) -> Result<(Option<Self::FocusSample>, Option<String>)>;
    /// Records the window-level focus runtime ID on the reader's projection without appending.
    fn record_window_focus(&mut self, sample: &Self::FocusSample);
    /// Proves whether `sample` lies inside `scope_root` (used when `scoped == true`).
    fn focus_is_under_scope(
        &mut self,
        scope_root: &Self::Node,
        sample: &Self::FocusSample,
    ) -> Result<bool>;
    /// Appends the confirmed in-scope focused node prior to BFS traversal.
    fn append_focused(&mut self, sample: Self::FocusSample) -> Result<()>;
    fn append_node(&mut self, node: &Self::Node, depth: Option<usize>) -> Result<Option<usize>>;
    fn details_len(&self) -> usize;
    fn elements_len(&self) -> usize;
    fn mark_children_truncated(&mut self, idx: usize);
    fn is_transparent(&mut self, node: &Self::Node) -> bool;
    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct WalkOutcome {
    pub(crate) truncation: Option<String>,
    pub(crate) focus_unavailable: Option<String>,
    pub(crate) skipped_transparent_wrappers: usize,
}

enum EnqueueOutcome {
    Complete,
    /// Provider failed or per-node/queue cap reached for this node; affected parent is
    /// already marked `children_truncated = true` and BFS must `continue` remaining siblings.
    NodeTruncated(String),
    /// Global cooperative time budget expired; BFS must `break`.
    TimeBudgetExceeded(String),
}

#[allow(clippy::too_many_arguments)]
fn enqueue_walk_children<H: UiaWalkHost>(
    host: &mut H,
    element: &H::Node,
    queue: &mut VecDeque<(H::Node, usize, usize, Option<usize>)>,
    logical_depth: usize,
    raw_depth: usize,
    parent_element_idx: Option<usize>,
    budget: Duration,
) -> Result<EnqueueOutcome> {
    let first = match host.first_child(element) {
        Ok(Some(first)) => first,
        Ok(None) => return Ok(EnqueueOutcome::Complete),
        Err(error) if is_abort_fault(&error) => return Err(error),
        Err(error) => {
            if let Some(idx) = parent_element_idx {
                host.mark_children_truncated(idx);
            }
            return Ok(EnqueueOutcome::NodeTruncated(error.to_string()));
        }
    };
    if queue.len() + host.details_len() >= UIA_TREE_QUEUE_HEADROOM {
        if let Some(idx) = parent_element_idx {
            host.mark_children_truncated(idx);
        }
        return Ok(EnqueueOutcome::NodeTruncated(budget_message()));
    }
    queue.push_back((
        first.clone(),
        logical_depth,
        raw_depth + 1,
        parent_element_idx,
    ));
    let mut next = first;
    let mut siblings_enqueued = 1usize;
    loop {
        host.checkpoint("uia_walk_sibling")?;
        if host.elapsed() > budget {
            if let Some(idx) = parent_element_idx {
                host.mark_children_truncated(idx);
            }
            return Ok(EnqueueOutcome::TimeBudgetExceeded(budget_message()));
        }
        match host.next_sibling(&next) {
            Ok(Some(sibling)) => {
                if siblings_enqueued >= UIA_TREE_MAX_SIBLINGS_PER_NODE
                    || queue.len() + host.details_len() >= UIA_TREE_QUEUE_HEADROOM
                {
                    if let Some(idx) = parent_element_idx {
                        host.mark_children_truncated(idx);
                    }
                    return Ok(EnqueueOutcome::NodeTruncated(budget_message()));
                }
                queue.push_back((
                    sibling.clone(),
                    logical_depth,
                    raw_depth + 1,
                    parent_element_idx,
                ));
                next = sibling;
                siblings_enqueued += 1;
            }
            Ok(None) => return Ok(EnqueueOutcome::Complete),
            Err(error) if is_abort_fault(&error) => return Err(error),
            Err(error) => {
                if let Some(idx) = parent_element_idx {
                    host.mark_children_truncated(idx);
                }
                return Ok(EnqueueOutcome::NodeTruncated(error.to_string()));
            }
        }
    }
}

/// Bounded BFS UIA walk with transparent Web wrapper skipping, sibling-preserving
/// `continue` semantics on raw-depth / provider errors, and scoped focus containment.
pub(crate) fn run_bounded_uia_walk<H: UiaWalkHost>(
    traversal_root: H::Node,
    scoped: bool,
    host: &mut H,
) -> Result<WalkOutcome> {
    let (focused, focus_unavailable) = host.read_window_focused()?;
    if let Some(sample) = focused {
        host.record_window_focus(&sample);
        let in_scope = if scoped {
            host.focus_is_under_scope(&traversal_root, &sample)?
        } else {
            true
        };
        if in_scope {
            host.append_focused(sample)?;
        }
    }
    let mut queue = VecDeque::from([(traversal_root, 0usize, 0usize, None)]);
    let mut truncation = None;
    let mut skipped_transparent_wrappers = 0usize;
    let budget = Duration::from_millis(UIA_TREE_MAX_DURATION_MS);
    while let Some((element, logical_depth, raw_depth, parent_element_idx)) = queue.pop_front() {
        host.checkpoint("uia_walk_node")?;
        if host.details_len() >= UIA_TREE_MAX_NODES
            || host.elements_len() >= UIA_TREE_MAX_ELEMENTS
            || host.elapsed() > budget
        {
            truncation = Some(budget_message());
            if let Some(idx) = parent_element_idx {
                host.mark_children_truncated(idx);
            }
            break;
        }
        let transparent = logical_depth > 0 && host.is_transparent(&element);
        if transparent && skipped_transparent_wrappers < UIA_TREE_MAX_TRANSPARENT_WRAPPERS {
            skipped_transparent_wrappers += 1;
            if raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
                if let Some(idx) = parent_element_idx {
                    host.mark_children_truncated(idx);
                }
                truncation = Some(format!(
                    "raw depth {UIA_TREE_RAW_MAX_DEPTH} limit; coverage incomplete"
                ));
                continue;
            }
            match enqueue_walk_children(
                host,
                &element,
                &mut queue,
                logical_depth,
                raw_depth,
                parent_element_idx,
                budget,
            )? {
                EnqueueOutcome::Complete => {}
                EnqueueOutcome::NodeTruncated(reason) => {
                    truncation = Some(reason);
                    continue;
                }
                EnqueueOutcome::TimeBudgetExceeded(reason) => {
                    truncation = Some(reason);
                    break;
                }
            }
            continue;
        }
        let element_idx = host.append_node(&element, Some(logical_depth))?;
        let next_parent = element_idx.or(parent_element_idx);
        if logical_depth >= UIA_TREE_MAX_DEPTH {
            if let Some(idx) = next_parent {
                host.mark_children_truncated(idx);
            }
            truncation = Some(format!(
                "depth {UIA_TREE_MAX_DEPTH} limit; coverage incomplete"
            ));
            continue;
        }
        if raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
            if let Some(idx) = next_parent {
                host.mark_children_truncated(idx);
            }
            truncation = Some(format!(
                "raw depth {UIA_TREE_RAW_MAX_DEPTH} limit; coverage incomplete"
            ));
            continue;
        }
        match enqueue_walk_children(
            host,
            &element,
            &mut queue,
            logical_depth + 1,
            raw_depth,
            next_parent,
            budget,
        )? {
            EnqueueOutcome::Complete => {}
            EnqueueOutcome::NodeTruncated(reason) => {
                truncation = Some(reason);
                continue;
            }
            EnqueueOutcome::TimeBudgetExceeded(reason) => {
                truncation = Some(reason);
                break;
            }
        }
    }
    let queued_parents: HashSet<usize> = queue.iter().filter_map(|item| item.3).collect();
    for parent in queued_parents {
        host.mark_children_truncated(parent);
    }
    host.checkpoint("uia_walk_returned")?;
    Ok(WalkOutcome {
        truncation,
        focus_unavailable,
        skipped_transparent_wrappers,
    })
}

/// Validates and resolves `root_element` BEFORE reading window-level state so
/// invalid/stale scoped roots fail fast without redundant window-pattern reads.
pub(crate) fn run_scoped_walk_sequence<Node, WindowState, WalkResult>(
    window_root: Node,
    root_element: Option<&str>,
    resolve_root: impl FnOnce(Node, &str) -> Result<Node>,
    read_window_state: impl FnOnce() -> WindowState,
    execute_walk: impl FnOnce(Node, WindowState) -> Result<WalkResult>,
) -> Result<WalkResult> {
    let traversal_root = match root_element {
        Some(wanted) => resolve_root(window_root, wanted)?,
        None => window_root,
    };
    let window_state = read_window_state();
    execute_walk(traversal_root, window_state)
}

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
mod wake_tests;
#[cfg(test)]
mod walk_tests;
