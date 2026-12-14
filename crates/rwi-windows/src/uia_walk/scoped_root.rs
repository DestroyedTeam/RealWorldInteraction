//! Portable BFS resolution for scoped `root_element` and `actions::find_by_bfs`
//! sharing transparent Web wrapper skipping, offscreen virtual-row pruning, and
//! bounded Chromium/Electron passive `UIAText` leaf pruning with `run_bounded_uia_walk`.
use super::{
    PassiveTextContext, PassiveTextDecision, PassiveTextNodeFacts, UIA_TREE_MAX_ELEMENTS,
    UIA_TREE_MAX_PASSIVE_TEXT_SCANNED, UIA_TREE_MAX_SIBLINGS_PER_NODE, UIA_TREE_QUEUE_HEADROOM,
    UIA_TREE_ROW_LABEL_ELEMENT_RESERVE, classify_document_passive_text_leaf,
    interactive_parent_label, is_abort_fault, resolve_unnamed_row_container_id, stale_root_fault,
};
use crate::uia_semantics::{
    RowContainerScope, UIA_TREE_MAX_DEPTH, UIA_TREE_MAX_DURATION_MS, UIA_TREE_MAX_NODES,
    UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED, UIA_TREE_MAX_TRANSPARENT_WRAPPERS, UIA_TREE_RAW_MAX_DEPTH,
    is_prunable_offscreen_row, row_container_scope,
};
use rwi_core::Result;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Duration,
};

/// Host callbacks for `resolve_scoped_root_bfs`.
pub(crate) trait ScopedRootHost {
    type Node: Clone;

    fn checkpoint(&mut self, stage: &'static str) -> Result<()>;
    fn elapsed(&self) -> Duration;
    fn budget(&self) -> Duration {
        Duration::from_millis(UIA_TREE_MAX_DURATION_MS)
    }
    /// Returns `Ok(Some(node))` iff the authoritative focused element matches `wanted`.
    fn focused_if_matches(&mut self, wanted: &str) -> Result<Option<Self::Node>>;
    fn is_transparent(&mut self, node: &Self::Node) -> bool;
    fn node_role(&mut self, node: &Self::Node) -> Option<String>;
    fn node_name(&mut self, _node: &Self::Node) -> Option<String> {
        None
    }
    fn node_offscreen(&mut self, node: &Self::Node) -> Option<bool>;
    fn node_passive_text_facts(&mut self, _node: &Self::Node) -> PassiveTextNodeFacts {
        PassiveTextNodeFacts::default()
    }
    fn element_id(&mut self, node: &Self::Node) -> Option<String>;
    fn verify_under_root(&mut self, node: &Self::Node) -> Result<()>;
    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>>;
}

struct ScopedQueueItem<N> {
    node: N,
    logical_depth: usize,
    raw_depth: usize,
    row_scope: Option<RowContainerScope>,
    in_document: bool,
    interactive_parent: Option<String>,
    unnamed_row_container_id: Option<usize>,
    counts_toward_emitted: bool,
}

struct ScopedCounters {
    doc_passive_text_kept: usize,
    doc_row_labels_kept: usize,
    queued_emitted_nodes: usize,
    row_labels_by_container: HashMap<usize, usize>,
    next_unnamed_row_container_id: usize,
}

#[allow(clippy::too_many_arguments)]
fn enqueue_scoped_children<H: ScopedRootHost>(
    host: &mut H,
    element: &H::Node,
    wanted: &str,
    queue: &mut VecDeque<ScopedQueueItem<H::Node>>,
    next_logical_depth: usize,
    raw_depth: usize,
    counted_visited: usize,
    row_scope: Option<RowContainerScope>,
    in_document: bool,
    interactive_parent: Option<&str>,
    unnamed_row_container_id: Option<usize>,
    counters: &mut ScopedCounters,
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
    let mut passive_text_scanned = 0usize;
    loop {
        let child_role = host.node_role(&cursor);
        let child_offscreen = host.node_offscreen(&cursor);
        let mut pruned = false;
        let mut queued_row_label = false;
        let mut queued_standalone_text = false;
        if is_prunable_offscreen_row(row_scope, child_role.as_deref(), child_offscreen) {
            offscreen_scanned += 1;
            pruned = true;
            if offscreen_scanned >= UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED {
                break;
            }
        } else if in_document
            && child_role.as_deref() == Some("UIAText")
            && host.element_id(&cursor).as_deref() != Some(wanted)
        {
            let facts = host.node_passive_text_facts(&cursor);
            let parent_row_labels_kept = unnamed_row_container_id
                .and_then(|id| counters.row_labels_by_container.get(&id).copied())
                .unwrap_or(0);
            let projected_nodes = counted_visited.saturating_add(counters.queued_emitted_nodes);
            let row_label_headroom_available = projected_nodes
                < UIA_TREE_MAX_ELEMENTS.saturating_sub(UIA_TREE_ROW_LABEL_ELEMENT_RESERVE);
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
                        passive_text_scanned += 1;
                        pruned = true;
                        if passive_text_scanned >= UIA_TREE_MAX_PASSIVE_TEXT_SCANNED {
                            break;
                        }
                    }
                    Ok(Some(_)) => {}
                    Err(error) if is_abort_fault(&error) => return Err(error),
                    Err(_) => {}
                },
            }
        }
        if !pruned {
            if siblings >= UIA_TREE_MAX_SIBLINGS_PER_NODE
                || queue.len() + counted_visited >= UIA_TREE_QUEUE_HEADROOM
            {
                break;
            }
            if queued_row_label {
                counters.doc_row_labels_kept += 1;
                if let Some(id) = unnamed_row_container_id {
                    *counters.row_labels_by_container.entry(id).or_insert(0) += 1;
                }
            } else if queued_standalone_text {
                counters.doc_passive_text_kept += 1;
            }
            let counts_toward_emitted = !(next_logical_depth > 0 && host.is_transparent(&cursor));
            if counts_toward_emitted {
                counters.queued_emitted_nodes += 1;
            }
            queue.push_back(ScopedQueueItem {
                node: cursor.clone(),
                logical_depth: next_logical_depth,
                raw_depth: raw_depth + 1,
                row_scope,
                in_document,
                interactive_parent: interactive_parent.map(str::to_owned),
                unnamed_row_container_id,
                counts_toward_emitted,
            });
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
/// container skipping, offscreen virtual-row pruning, passive `UIAText` leaf
/// pruning (preserving exact matches on `wanted`), and budgets as `run_bounded_uia_walk`.
pub(crate) fn resolve_scoped_root_bfs<H: ScopedRootHost>(
    window_root: H::Node,
    wanted: &str,
    host: &mut H,
) -> Result<H::Node> {
    if wanted.trim().is_empty() {
        return Err(stale_root_fault());
    }
    let budget = host.budget();
    if host.elapsed() > budget {
        return Err(stale_root_fault());
    }
    if let Some(focused) = host.focused_if_matches(wanted)? {
        match host.verify_under_root(&focused) {
            Ok(()) => return Ok(focused),
            Err(error) if is_abort_fault(&error) => return Err(error),
            Err(_) => return Err(stale_root_fault()),
        }
    }
    let mut queue = VecDeque::from([ScopedQueueItem {
        node: window_root,
        logical_depth: 0,
        raw_depth: 0,
        row_scope: None,
        in_document: false,
        interactive_parent: None,
        unnamed_row_container_id: None,
        counts_toward_emitted: true,
    }]);
    let mut counted_visited = 0usize;
    let mut seen_ids = HashSet::new();
    let mut skipped_transparent_wrappers = 0usize;
    let mut counters = ScopedCounters {
        doc_passive_text_kept: 0,
        doc_row_labels_kept: 0,
        queued_emitted_nodes: 1,
        row_labels_by_container: HashMap::new(),
        next_unnamed_row_container_id: 0,
    };
    while let Some(item) = queue.pop_front() {
        if item.counts_toward_emitted {
            counters.queued_emitted_nodes = counters.queued_emitted_nodes.saturating_sub(1);
        }
        host.checkpoint("uia_scoped_root_bfs")?;
        if counted_visited >= UIA_TREE_MAX_NODES || host.elapsed() > budget {
            break;
        }
        let transparent = item.logical_depth > 0 && host.is_transparent(&item.node);
        if transparent && skipped_transparent_wrappers < UIA_TREE_MAX_TRANSPARENT_WRAPPERS {
            skipped_transparent_wrappers += 1;
            if item.raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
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
            enqueue_scoped_children(
                host,
                &item.node,
                wanted,
                &mut queue,
                item.logical_depth,
                item.raw_depth,
                counted_visited,
                item.row_scope,
                item.in_document,
                item.interactive_parent.as_deref(),
                transparent_unnamed_row_id,
                &mut counters,
                budget,
            )?;
            continue;
        }
        let id = host.element_id(&item.node);
        if id.as_ref().is_none_or(|id| seen_ids.insert(id.clone())) {
            counted_visited += 1;
        }
        if id.as_deref() == Some(wanted) {
            match host.verify_under_root(&item.node) {
                Ok(()) => return Ok(item.node),
                Err(error) if is_abort_fault(&error) => return Err(error),
                Err(_) => return Err(stale_root_fault()),
            }
        }
        if item.logical_depth >= UIA_TREE_MAX_DEPTH || item.raw_depth >= UIA_TREE_RAW_MAX_DEPTH {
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
        enqueue_scoped_children(
            host,
            &item.node,
            wanted,
            &mut queue,
            item.logical_depth + 1,
            item.raw_depth,
            counted_visited,
            child_row_scope,
            child_in_document,
            child_interactive_parent.as_deref(),
            child_unnamed_row_container_id,
            &mut counters,
            budget,
        )?;
    }
    Err(stale_root_fault())
}
