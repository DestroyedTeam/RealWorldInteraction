//! Portable pure-Rust algorithms for bounded Windows UIA traversal,
//! fail-closed Chromium lazy UIA wake-up, and scoped `root_element` resolution.
//! Compiled on Windows and in cross-platform tests so offline regressions exercise
//! the exact production state machines without fake shadow logic.
use crate::uia_semantics::{
    RowContainerScope, UIA_TREE_MAX_DEPTH, UIA_TREE_MAX_DURATION_MS, UIA_TREE_MAX_NODES,
    UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED, UIA_TREE_MAX_TRANSPARENT_WRAPPERS, UIA_TREE_RAW_MAX_DEPTH,
    is_chromium_uia_window_class, is_excluded_wechat_process, is_prunable_offscreen_row,
    row_container_scope,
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

pub(crate) fn offscreen_row_scan_budget_message() -> String {
    format!("{UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED} offscreen-row scan budget; coverage incomplete")
}

fn has_uia_document(elements: &[rwi_core::Element]) -> bool {
    elements
        .iter()
        .any(|element| element.role.as_deref() == Some("UIADocument"))
}

/// Returns `true` when an unscoped Chromium/Electron/WebView2 walk appears to have
/// seen only an empty surface or outer Views browser chrome without a materialized
/// web content `UIADocument` node.
pub(crate) fn needs_chromium_uia_wake(elements: &[rwi_core::Element]) -> bool {
    elements.len() <= 2 || !has_uia_document(elements)
}

fn is_budget_or_error_truncation(truncation: Option<&str>) -> bool {
    truncation.is_some_and(|reason| reason != "offscreen_rows_omitted")
}

/// Decides whether a post-wake retry walk should replace the initial walk.
/// Guards against transient UIA tree-rebuild frames and shared-budget timeout
/// truncations that return fewer elements or drop `UIADocument` /
/// `offscreen_rows_omitted` coverage after `WM_GETOBJECT`.
pub(crate) fn should_adopt_wake_retry(
    initial_elements: &[rwi_core::Element],
    initial_outcome: &WalkOutcome,
    retry_elements: &[rwi_core::Element],
    retry_outcome: &WalkOutcome,
) -> bool {
    if retry_elements.is_empty() {
        return false;
    }
    if initial_elements.is_empty() {
        return true;
    }
    let initial_truncated = is_budget_or_error_truncation(initial_outcome.truncation.as_deref());
    let retry_truncated = is_budget_or_error_truncation(retry_outcome.truncation.as_deref());
    if !initial_truncated && retry_truncated && retry_elements.len() < initial_elements.len() {
        return false;
    }
    let initial_has_doc = has_uia_document(initial_elements);
    let retry_has_doc = has_uia_document(retry_elements);
    if retry_has_doc && !initial_has_doc {
        return true;
    }
    if initial_has_doc && !retry_has_doc {
        return false;
    }
    if retry_truncated && !initial_truncated {
        return false;
    }
    retry_elements.len() > initial_elements.len()
        || (retry_elements.len() == initial_elements.len()
            && retry_outcome.offscreen_rows_omitted >= initial_outcome.offscreen_rows_omitted)
}

/// Host callbacks for `run_chromium_uia_wake`.
pub(crate) trait ChromiumWakeHost {
    fn is_window(&self) -> bool;
    /// Read-only executable path or process name for the target PID.
    /// Returning `None` MUST fail closed and suppress any Win32 message.
    /// Implementations may retain a read-only kernel process handle across the wake call.
    fn process_identity(&mut self) -> Option<String>;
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
    fn node_role(&mut self, node: &Self::Node) -> Option<String>;
    fn node_offscreen(&mut self, node: &Self::Node) -> Option<bool>;
    fn element_id(&mut self, node: &Self::Node) -> Option<String>;
    fn verify_under_root(&mut self, node: &Self::Node) -> Result<()>;
    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
}

#[allow(clippy::too_many_arguments)]
fn enqueue_scoped_children<H: ScopedRootHost>(
    host: &mut H,
    element: &H::Node,
    queue: &mut VecDeque<(H::Node, usize, usize, Option<RowContainerScope>)>,
    next_logical_depth: usize,
    raw_depth: usize,
    counted_visited: usize,
    row_scope: Option<RowContainerScope>,
    budget: Duration,
) -> Result<()> {
    let mut cursor = match host.first_child(element) {
        Ok(Some(first)) => first,
        Ok(None) => return Ok(()),
        Err(error) if is_abort_fault(&error) => return Err(error),
        Err(_) => return Ok(()),
    };
    let mut siblings = 0usize;
    let mut offscreen_scanned = 0usize;
    loop {
        let child_role = host.node_role(&cursor);
        let child_offscreen = host.node_offscreen(&cursor);
        if is_prunable_offscreen_row(row_scope, child_role.as_deref(), child_offscreen) {
            offscreen_scanned += 1;
            if offscreen_scanned >= UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED {
                break;
            }
        } else {
            if siblings >= UIA_TREE_MAX_SIBLINGS_PER_NODE
                || queue.len() + counted_visited >= UIA_TREE_QUEUE_HEADROOM
            {
                break;
            }
            queue.push_back((cursor.clone(), next_logical_depth, raw_depth + 1, row_scope));
            siblings += 1;
        }
        host.checkpoint("uia_scoped_root_sibling")?;
        if host.elapsed() > budget {
            break;
        }
        match host.next_sibling(&cursor) {
            Ok(Some(sibling)) => cursor = sibling,
            Ok(None) => break,
            Err(error) if is_abort_fault(&error) => return Err(error),
            Err(_) => break,
        }
    }
    Ok(())
}

/// Locates `wanted` under `window_root` using the exact same transparent Web
/// container skipping, offscreen virtual-row pruning, and budgets as `run_bounded_uia_walk`.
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
    let mut queue = VecDeque::from([(window_root, 0usize, 0usize, None)]);
    let mut counted_visited = 0usize;
    let mut seen_ids = HashSet::new();
    let mut skipped_transparent_wrappers = 0usize;
    while let Some((element, logical_depth, raw_depth, parent_row_scope)) = queue.pop_front() {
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
                parent_row_scope,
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
        let child_row_scope = row_container_scope(host.node_role(&element).as_deref());
        enqueue_scoped_children(
            host,
            &element,
            &mut queue,
            logical_depth + 1,
            raw_depth,
            counted_visited,
            child_row_scope,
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
    fn node_role(&mut self, node: &Self::Node) -> Option<String>;
    fn node_offscreen(&mut self, node: &Self::Node) -> Option<bool>;
    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct WalkOutcome {
    pub(crate) truncation: Option<String>,
    pub(crate) focus_unavailable: Option<String>,
    pub(crate) skipped_transparent_wrappers: usize,
    pub(crate) offscreen_rows_omitted: usize,
}

enum EnqueueOutcome {
    Complete,
    /// Provider failed or per-node/queue cap reached for this node; affected parent is
    /// already marked `children_truncated = true` and BFS must `continue` remaining siblings.
    NodeTruncated(String),
    /// Global cooperative time budget expired; BFS must `break`.
    TimeBudgetExceeded(String),
}

type WalkQueueItem<N> = (N, usize, usize, Option<usize>, Option<RowContainerScope>);

#[allow(clippy::too_many_arguments)]
fn enqueue_walk_children<H: UiaWalkHost>(
    host: &mut H,
    element: &H::Node,
    queue: &mut VecDeque<WalkQueueItem<H::Node>>,
    logical_depth: usize,
    raw_depth: usize,
    parent_element_idx: Option<usize>,
    row_scope: Option<RowContainerScope>,
    offscreen_rows_omitted: &mut usize,
    budget: Duration,
) -> Result<EnqueueOutcome> {
    let mut cursor = match host.first_child(element) {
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
    let mut siblings_enqueued = 0usize;
    let mut offscreen_scanned = 0usize;
    loop {
        let child_role = host.node_role(&cursor);
        let child_offscreen = host.node_offscreen(&cursor);
        if is_prunable_offscreen_row(row_scope, child_role.as_deref(), child_offscreen) {
            *offscreen_rows_omitted += 1;
            offscreen_scanned += 1;
            if let Some(idx) = parent_element_idx {
                host.mark_children_truncated(idx);
            }
            if offscreen_scanned >= UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED {
                return Ok(EnqueueOutcome::NodeTruncated(
                    offscreen_row_scan_budget_message(),
                ));
            }
        } else {
            if siblings_enqueued >= UIA_TREE_MAX_SIBLINGS_PER_NODE
                || queue.len() + host.details_len() >= UIA_TREE_QUEUE_HEADROOM
            {
                if let Some(idx) = parent_element_idx {
                    host.mark_children_truncated(idx);
                }
                return Ok(EnqueueOutcome::NodeTruncated(budget_message()));
            }
            queue.push_back((
                cursor.clone(),
                logical_depth,
                raw_depth + 1,
                parent_element_idx,
                row_scope,
            ));
            siblings_enqueued += 1;
        }
        host.checkpoint("uia_walk_sibling")?;
        if host.elapsed() > budget {
            if let Some(idx) = parent_element_idx {
                host.mark_children_truncated(idx);
            }
            return Ok(EnqueueOutcome::TimeBudgetExceeded(budget_message()));
        }
        match host.next_sibling(&cursor) {
            Ok(Some(sibling)) => cursor = sibling,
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

/// Bounded BFS UIA walk with transparent Web wrapper skipping, cached offscreen
/// virtual-row pruning, sibling-preserving `continue` semantics, and scoped focus containment.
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
    let mut queue: VecDeque<WalkQueueItem<H::Node>> =
        VecDeque::from([(traversal_root, 0usize, 0usize, None, None)]);
    let mut truncation = None;
    let mut skipped_transparent_wrappers = 0usize;
    let mut offscreen_rows_omitted = 0usize;
    let budget = Duration::from_millis(UIA_TREE_MAX_DURATION_MS);
    while let Some((element, logical_depth, raw_depth, parent_element_idx, parent_row_scope)) =
        queue.pop_front()
    {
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
                parent_row_scope,
                &mut offscreen_rows_omitted,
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
        let child_row_scope = row_container_scope(host.node_role(&element).as_deref());
        match enqueue_walk_children(
            host,
            &element,
            &mut queue,
            logical_depth + 1,
            raw_depth,
            next_parent,
            child_row_scope,
            &mut offscreen_rows_omitted,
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
    if offscreen_rows_omitted > 0 && truncation.is_none() {
        truncation = Some("offscreen_rows_omitted".into());
    }
    host.checkpoint("uia_walk_returned")?;
    Ok(WalkOutcome {
        truncation,
        focus_unavailable,
        skipped_transparent_wrappers,
        offscreen_rows_omitted,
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
mod offscreen_tests;
#[cfg(test)]
mod wake_tests;
#[cfg(test)]
mod walk_tests;
