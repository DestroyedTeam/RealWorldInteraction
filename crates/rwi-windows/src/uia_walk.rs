//! Portable pure-Rust algorithms for bounded Windows UIA traversal,
//! fail-closed Chromium lazy UIA wake-up, passive `UIAText` pruning, and scoped
//! `root_element` resolution. Compiled on Windows and in cross-platform tests so
//! offline regressions exercise the exact production state machines.
mod passive_text;
mod scoped_root;
mod wake;

use crate::uia_semantics::{
    RowContainerScope, UIA_TREE_MAX_DEPTH, UIA_TREE_MAX_DURATION_MS, UIA_TREE_MAX_NODES,
    UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED, UIA_TREE_MAX_TRANSPARENT_WRAPPERS, UIA_TREE_RAW_MAX_DEPTH,
    is_prunable_offscreen_row, row_container_scope,
};
use rwi_core::{Fault, Result, fault};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Duration,
};

#[cfg(test)]
pub(crate) use passive_text::{
    MAX_UNNAMED_ROW_LABELS_PER_CONTAINER, UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES,
    UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES,
};
#[cfg_attr(not(windows), allow(unused_imports))]
pub(crate) use passive_text::{
    PassiveTextContext, PassiveTextDecision, PassiveTextNodeFacts,
    UIA_TREE_MAX_PASSIVE_TEXT_SCANNED, UIA_TREE_ROW_LABEL_ELEMENT_RESERVE,
    classify_document_passive_text_leaf, interactive_parent_label, is_pruning_only_truncation,
    is_unnamed_row_label_container, omission_truncation_reason, passive_text_occluded,
    passive_text_scan_budget_message, skip_hit_test_for_passive_text,
};
#[cfg_attr(not(windows), allow(unused_imports))]
pub(crate) use scoped_root::{ScopedRootHost, resolve_scoped_root_bfs};
#[cfg(test)]
pub(crate) use wake::{CHROMIUM_WAKE_SETTLE_MS, MAX_WAKE_PROBES};
#[cfg_attr(not(windows), allow(unused_imports))]
pub(crate) use wake::{
    ChromiumWakeHost, needs_chromium_uia_wake, run_chromium_uia_wake, should_adopt_wake_retry,
};

pub(crate) const UIA_TREE_MAX_ELEMENTS: usize = 384;
pub(crate) const UIA_TREE_MAX_SIBLINGS_PER_NODE: usize = 256;
pub(crate) const UIA_TREE_QUEUE_HEADROOM: usize = UIA_TREE_MAX_NODES + 64;

pub(crate) fn is_abort_fault_code(code: &str) -> bool {
    matches!(
        code,
        "operation_cancelled"
            | "operation_deadline"
            | "operation_finishing"
            | "lease_expired_during_dispatch"
    )
}

pub(crate) fn is_abort_fault(error: &Fault) -> bool {
    is_abort_fault_code(error.code.as_str())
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

/// Host callbacks for `run_bounded_uia_walk`.
pub(crate) trait UiaWalkHost {
    type Node: Clone;
    type FocusSample;

    fn checkpoint(&mut self, stage: &'static str) -> Result<()>;
    fn elapsed(&self) -> Duration;
    /// Reads the authoritative window-level focus sample. Propagates cancellation/deadline;
    /// ordinary focus failures return `Ok((None, Some(code)))`.
    fn read_window_focused(&mut self) -> Result<(Option<Self::FocusSample>, Option<String>)>;
    fn record_window_focus(&mut self, sample: &Self::FocusSample);
    /// Returns `Ok(true)` iff `sample` is under `scope_root`. Propagates cancellation/deadline.
    fn focus_is_under_scope(
        &mut self,
        scope_root: &Self::Node,
        sample: &Self::FocusSample,
    ) -> Result<bool>;
    fn append_focused(&mut self, sample: Self::FocusSample) -> Result<()>;
    fn append_node(&mut self, node: &Self::Node, depth: Option<usize>) -> Result<Option<usize>>;
    fn details_len(&self) -> usize;
    fn elements_len(&self) -> usize;
    fn mark_children_truncated(&mut self, idx: usize);
    fn is_transparent(&mut self, node: &Self::Node) -> bool;
    fn node_role(&mut self, node: &Self::Node) -> Option<String>;
    fn node_name(&mut self, _node: &Self::Node) -> Option<String> {
        None
    }
    fn node_offscreen(&mut self, node: &Self::Node) -> Option<bool>;
    fn node_passive_text_facts(&mut self, _node: &Self::Node) -> PassiveTextNodeFacts {
        PassiveTextNodeFacts::default()
    }
    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct WalkOutcome {
    pub(crate) truncation: Option<String>,
    pub(crate) focus_unavailable: Option<String>,
    pub(crate) skipped_transparent_wrappers: usize,
    pub(crate) offscreen_rows_omitted: usize,
    pub(crate) passive_text_nodes_omitted: usize,
}

enum EnqueueOutcome {
    Complete,
    /// Provider failed or per-node/queue cap reached for this node; affected parent is
    /// already marked `children_truncated = true` and BFS must `continue` remaining siblings.
    NodeTruncated(String),
    /// Global cooperative time budget expired; BFS must `break`.
    TimeBudgetExceeded(String),
}

struct WalkQueueItem<N> {
    node: N,
    logical_depth: usize,
    raw_depth: usize,
    parent_element_idx: Option<usize>,
    row_scope: Option<RowContainerScope>,
    in_document: bool,
    interactive_parent: Option<String>,
    unnamed_row_container_id: Option<usize>,
    counts_toward_emitted: bool,
}

struct WalkCounters {
    offscreen_rows_omitted: usize,
    passive_text_nodes_omitted: usize,
    doc_passive_text_kept: usize,
    doc_row_labels_kept: usize,
    queued_emitted_nodes: usize,
    row_labels_by_container: HashMap<usize, usize>,
    next_unnamed_row_container_id: usize,
}

/// Resolve the unnamed row-label container ID passed to children of a node.
/// Emitted semantic row containers (`is_transparent_wrapper == false`, e.g.
/// `UIATreeItem` children nested inside an expanded folder row) always receive
/// an independent container ID. Transparent wrappers (`is_transparent_wrapper == true`)
/// also receive a fresh ID unless an enclosing unnamed row container already
/// emitted at least one protected `UIAText` label — so outer unnamed list
/// wrappers (`.nav-files-container`) do not collapse sibling rows, while nested
/// transparent divs inside a row that already emitted a direct label still share
/// its `MAX_UNNAMED_ROW_LABELS_PER_CONTAINER` cap.
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_unnamed_row_container_id(
    parent_row_id: Option<usize>,
    in_document: bool,
    interactive_parent_present: bool,
    role: Option<&str>,
    name: Option<&str>,
    is_transparent_wrapper: bool,
    row_labels_by_container: &HashMap<usize, usize>,
    next_id: &mut usize,
) -> Option<usize> {
    if !in_document || interactive_parent_present {
        return None;
    }
    if is_unnamed_row_label_container(role, name) {
        if is_transparent_wrapper
            && let Some(id) = parent_row_id
            && row_labels_by_container.get(&id).copied().unwrap_or(0) > 0
        {
            return Some(id);
        }
        let id = *next_id;
        *next_id += 1;
        Some(id)
    } else if is_transparent_wrapper {
        parent_row_id
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn enqueue_walk_children<H: UiaWalkHost>(
    host: &mut H,
    element: &H::Node,
    queue: &mut VecDeque<WalkQueueItem<H::Node>>,
    logical_depth: usize,
    raw_depth: usize,
    parent_element_idx: Option<usize>,
    row_scope: Option<RowContainerScope>,
    scoped: bool,
    in_document: bool,
    interactive_parent: Option<&str>,
    unnamed_row_container_id: Option<usize>,
    counters: &mut WalkCounters,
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
    let mut passive_text_scanned = 0usize;
    loop {
        let child_role = host.node_role(&cursor);
        let child_offscreen = host.node_offscreen(&cursor);
        let mut pruned = false;
        let mut queued_row_label = false;
        let mut queued_standalone_text = false;
        if is_prunable_offscreen_row(row_scope, child_role.as_deref(), child_offscreen) {
            counters.offscreen_rows_omitted += 1;
            offscreen_scanned += 1;
            pruned = true;
            if let Some(idx) = parent_element_idx {
                host.mark_children_truncated(idx);
            }
            if offscreen_scanned >= UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED {
                return Ok(EnqueueOutcome::NodeTruncated(
                    offscreen_row_scan_budget_message(),
                ));
            }
        } else if !scoped && in_document && child_role.as_deref() == Some("UIAText") {
            let facts = host.node_passive_text_facts(&cursor);
            let parent_row_labels_kept = unnamed_row_container_id
                .and_then(|id| counters.row_labels_by_container.get(&id).copied())
                .unwrap_or(0);
            let projected_elements = host
                .elements_len()
                .saturating_add(counters.queued_emitted_nodes);
            let projected_details = host
                .details_len()
                .saturating_add(counters.queued_emitted_nodes);
            let row_label_headroom_available = projected_elements
                < UIA_TREE_MAX_ELEMENTS.saturating_sub(UIA_TREE_ROW_LABEL_ELEMENT_RESERVE)
                && projected_details
                    < UIA_TREE_MAX_NODES.saturating_sub(UIA_TREE_ROW_LABEL_ELEMENT_RESERVE);
            match classify_document_passive_text_leaf(
                &facts,
                PassiveTextContext {
                    interactive_parent_name: interactive_parent,
                    unnamed_row_container: unnamed_row_container_id.is_some(),
                    row_label_headroom_available,
                    child_offscreen,
                    doc_passive_text_kept: counters.doc_passive_text_kept,
                    parent_row_labels_kept,
                    doc_row_labels_kept: counters.doc_row_labels_kept,
                },
            ) {
                PassiveTextDecision::KeepNormal => {}
                PassiveTextDecision::KeepUnnamedRowLabel => {
                    queued_row_label = true;
                }
                PassiveTextDecision::KeepStandaloneWithinBudget => {
                    queued_standalone_text = true;
                }
                PassiveTextDecision::PruneIfLeaf => match host.first_child(&cursor) {
                    Ok(None) => {
                        counters.passive_text_nodes_omitted += 1;
                        passive_text_scanned += 1;
                        pruned = true;
                        if let Some(idx) = parent_element_idx {
                            host.mark_children_truncated(idx);
                        }
                        if passive_text_scanned >= UIA_TREE_MAX_PASSIVE_TEXT_SCANNED {
                            return Ok(EnqueueOutcome::NodeTruncated(
                                passive_text_scan_budget_message(),
                            ));
                        }
                    }
                    Ok(Some(_)) => {}
                    Err(error) if is_abort_fault(&error) => return Err(error),
                    Err(_) => {}
                },
            }
        }
        if !pruned {
            if siblings_enqueued >= UIA_TREE_MAX_SIBLINGS_PER_NODE
                || queue.len() + host.details_len() >= UIA_TREE_QUEUE_HEADROOM
            {
                if let Some(idx) = parent_element_idx {
                    host.mark_children_truncated(idx);
                }
                return Ok(EnqueueOutcome::NodeTruncated(budget_message()));
            }
            if queued_row_label {
                counters.doc_row_labels_kept += 1;
                if let Some(id) = unnamed_row_container_id {
                    *counters.row_labels_by_container.entry(id).or_insert(0) += 1;
                }
            } else if queued_standalone_text {
                counters.doc_passive_text_kept += 1;
            }
            let counts_toward_emitted = !(logical_depth > 0 && host.is_transparent(&cursor));
            if counts_toward_emitted {
                counters.queued_emitted_nodes += 1;
            }
            queue.push_back(WalkQueueItem {
                node: cursor.clone(),
                logical_depth,
                raw_depth: raw_depth + 1,
                parent_element_idx,
                row_scope,
                in_document,
                interactive_parent: interactive_parent.map(str::to_owned),
                unnamed_row_container_id,
                counts_toward_emitted,
            });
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
/// virtual-row pruning, bounded Chromium/Electron `UIADocument` passive `UIAText`
/// leaf pruning, sibling-preserving `continue` semantics, and scoped focus containment.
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
    let mut queue: VecDeque<WalkQueueItem<H::Node>> = VecDeque::from([WalkQueueItem {
        node: traversal_root,
        logical_depth: 0,
        raw_depth: 0,
        parent_element_idx: None,
        row_scope: None,
        in_document: false,
        interactive_parent: None,
        unnamed_row_container_id: None,
        counts_toward_emitted: true,
    }]);
    let mut truncation = None;
    let mut skipped_transparent_wrappers = 0usize;
    let mut counters = WalkCounters {
        offscreen_rows_omitted: 0,
        passive_text_nodes_omitted: 0,
        doc_passive_text_kept: 0,
        doc_row_labels_kept: 0,
        queued_emitted_nodes: 1,
        row_labels_by_container: HashMap::new(),
        next_unnamed_row_container_id: 0,
    };
    let budget = Duration::from_millis(UIA_TREE_MAX_DURATION_MS);
    while let Some(item) = queue.pop_front() {
        if item.counts_toward_emitted {
            counters.queued_emitted_nodes = counters.queued_emitted_nodes.saturating_sub(1);
        }
        host.checkpoint("uia_walk_node")?;
        if host.details_len() >= UIA_TREE_MAX_NODES
            || host.elements_len() >= UIA_TREE_MAX_ELEMENTS
            || host.elapsed() > budget
        {
            truncation = Some(budget_message());
            if let Some(idx) = item.parent_element_idx {
                host.mark_children_truncated(idx);
            }
            break;
        }
        let transparent = item.logical_depth > 0 && host.is_transparent(&item.node);
        if transparent && skipped_transparent_wrappers < UIA_TREE_MAX_TRANSPARENT_WRAPPERS {
            skipped_transparent_wrappers += 1;
            if item.raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
                if let Some(idx) = item.parent_element_idx {
                    host.mark_children_truncated(idx);
                }
                truncation = Some(format!(
                    "raw depth {UIA_TREE_RAW_MAX_DEPTH} limit; coverage incomplete"
                ));
                continue;
            }
            let transparent_unnamed_row_id =
                if item.in_document && item.interactive_parent.is_none() {
                    let role = host.node_role(&item.node);
                    let name = host.node_name(&item.node);
                    resolve_unnamed_row_container_id(
                        item.unnamed_row_container_id,
                        true,
                        false,
                        role.as_deref(),
                        name.as_deref(),
                        true,
                        &counters.row_labels_by_container,
                        &mut counters.next_unnamed_row_container_id,
                    )
                } else {
                    None
                };
            match enqueue_walk_children(
                host,
                &item.node,
                &mut queue,
                item.logical_depth,
                item.raw_depth,
                item.parent_element_idx,
                item.row_scope,
                scoped,
                item.in_document,
                item.interactive_parent.as_deref(),
                transparent_unnamed_row_id,
                &mut counters,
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
        let element_idx = host.append_node(&item.node, Some(item.logical_depth))?;
        let next_parent = element_idx.or(item.parent_element_idx);
        if item.logical_depth >= UIA_TREE_MAX_DEPTH {
            if let Some(idx) = next_parent {
                host.mark_children_truncated(idx);
            }
            truncation = Some(format!(
                "depth {UIA_TREE_MAX_DEPTH} limit; coverage incomplete"
            ));
            continue;
        }
        if item.raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
            if let Some(idx) = next_parent {
                host.mark_children_truncated(idx);
            }
            truncation = Some(format!(
                "raw depth {UIA_TREE_RAW_MAX_DEPTH} limit; coverage incomplete"
            ));
            continue;
        }
        let role = host.node_role(&item.node);
        let child_row_scope = row_container_scope(role.as_deref());
        let child_in_document = item.in_document || role.as_deref() == Some("UIADocument");
        let (child_interactive_parent, child_unnamed_row_container_id) = if child_in_document {
            let name = host.node_name(&item.node);
            let interactive = interactive_parent_label(role.as_deref(), name.as_deref());
            let unnamed_row = resolve_unnamed_row_container_id(
                item.unnamed_row_container_id,
                true,
                interactive.is_some(),
                role.as_deref(),
                name.as_deref(),
                false,
                &counters.row_labels_by_container,
                &mut counters.next_unnamed_row_container_id,
            );
            (interactive, unnamed_row)
        } else {
            (None, None)
        };
        match enqueue_walk_children(
            host,
            &item.node,
            &mut queue,
            item.logical_depth + 1,
            item.raw_depth,
            next_parent,
            child_row_scope,
            scoped,
            child_in_document,
            child_interactive_parent.as_deref(),
            child_unnamed_row_container_id,
            &mut counters,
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
    let queued_parents: HashSet<usize> = queue
        .iter()
        .filter_map(|item| item.parent_element_idx)
        .collect();
    for parent in queued_parents {
        host.mark_children_truncated(parent);
    }
    if truncation.is_none() {
        truncation = omission_truncation_reason(
            counters.offscreen_rows_omitted,
            counters.passive_text_nodes_omitted,
        );
    }
    host.checkpoint("uia_walk_returned")?;
    Ok(WalkOutcome {
        truncation,
        focus_unavailable,
        skipped_transparent_wrappers,
        offscreen_rows_omitted: counters.offscreen_rows_omitted,
        passive_text_nodes_omitted: counters.passive_text_nodes_omitted,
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
mod passive_text_tests;
#[cfg(test)]
mod row_label_tests;
#[cfg(test)]
mod wake_tests;
#[cfg(test)]
mod walk_tests;
