//! Portable pure-Rust policy for Chromium/Electron passive `UIAText` leaf
//! hit-test skipping and bounded `UIADocument` pruning (`RWI-PROP-20261208-006`).
use crate::uia_semantics::{UIA_ACTION_SCROLL, UIA_ACTION_SCROLL_INTO_VIEW};

/// Maximum standalone passive `UIAText` leaves emitted inside a `UIADocument`
/// subtree during an unscoped full-window walk so fragmented word-level DOM text
/// runs never starve real interactive buttons/links/inputs down the page.
pub(crate) const UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES: usize = 48;

/// Maximum visible non-blank passive `UIAText` labels protected per emitted
/// unnamed row container (e.g., Obsidian File Explorer / Backlinks unnamed
/// `UIAGroup` rows whose accessible name lives only on child `UIAText` leaves).
pub(crate) const MAX_UNNAMED_ROW_LABELS_PER_CONTAINER: usize = 2;

/// Global cap on protected unnamed-row `UIAText` labels inside an unscoped
/// `UIADocument` subtree so sidebar/backlink listings stay discoverable after
/// prose exhausts `UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES`, without starving
/// interactive controls in huge DOMs.
pub(crate) const UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES: usize = 64;

/// Minimum element/node headroom reserved for interactive controls (and their
/// enclosing named footer/dialog wrappers) before `UIA_TREE_MAX_ELEMENTS` /
/// `UIA_TREE_MAX_NODES` so protected unnamed-row labels never crowd out
/// trailing footer toolbars or dialogs.
pub(crate) const UIA_TREE_ROW_LABEL_ELEMENT_RESERVE: usize = 80;

/// Hard cap on consecutive passive `UIAText` leaves scanned and pruned within a
/// single parent container so pathological text-only DOMs cannot exhaust the
/// 2.5 s cooperative traversal budget.
pub(crate) const UIA_TREE_MAX_PASSIVE_TEXT_SCANNED: usize = 2048;

pub(crate) fn passive_text_scan_budget_message() -> String {
    format!("{UIA_TREE_MAX_PASSIVE_TEXT_SCANNED} passive-text scan budget; coverage incomplete")
}

/// Cached read-only metadata needed to classify a candidate `UIAText` node
/// without issuing extra COM IPC beyond already-cached UIA properties.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PassiveTextNodeFacts {
    pub role: Option<String>,
    pub name: Option<String>,
    pub automation_id: Option<String>,
    pub help_text: Option<String>,
    pub focused: bool,
    pub password: Option<bool>,
    pub actions_known: bool,
    pub has_non_scroll_action: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PassiveTextDecision {
    /// Focused, password/unknown-password, interactive, or non-`UIAText` node:
    /// always keep without consuming the standalone passive-text budget.
    KeepNormal,
    /// Visible non-blank `UIAText` label inside an emitted unnamed row
    /// container within per-container and global row-label caps: keep without
    /// consuming or being blocked by the 48-node standalone prose budget.
    KeepUnnamedRowLabel,
    /// Standalone non-blank passive `UIAText` inside `UIADocument` within budget:
    /// keep and count toward `UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES`.
    KeepStandaloneWithinBudget,
    /// Redundant child `UIAText` covered by its interactive parent, blank
    /// whitespace-only `UIAText`, or over-budget passive `UIAText` inside
    /// `UIADocument`: prune strictly if proven to be a leaf (`first_child == None`).
    PruneIfLeaf,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct PassiveTextContext<'a> {
    pub interactive_parent_name: Option<&'a str>,
    pub unnamed_row_container: bool,
    pub row_label_headroom_available: bool,
    pub child_offscreen: Option<bool>,
    pub doc_passive_text_kept: usize,
    pub parent_row_labels_kept: usize,
    pub doc_row_labels_kept: usize,
}

/// Returns `true` when an emitted container inside `UIADocument` has no
/// accessible name of its own and can wrap a visible row/list/tree item label
/// (e.g., Obsidian File Explorer / Backlinks unnamed `UIAGroup` rows).
/// `UIADocument` and named containers always return `false`.
pub(crate) fn is_unnamed_row_label_container(role: Option<&str>, name: Option<&str>) -> bool {
    name.is_none_or(|s| s.trim().is_empty())
        && matches!(
            role,
            Some(
                "UIAGroup"
                    | "UIATreeItem"
                    | "UIAListItem"
                    | "UIADataItem"
                    | "UIAMenuItem"
                    | "UIAButton"
                    | "UIAHyperlink"
                    | "UIATabItem"
                    | "UIACustom"
            )
        )
}

/// Interactive parent roles whose accessible name already represents redundant
/// child `UIAText` runs in Chromium/Edge/Electron UIA trees.
pub(crate) fn is_interactive_text_parent_role(role: Option<&str>) -> bool {
    matches!(
        role,
        Some(
            "UIAButton"
                | "UIAHyperlink"
                | "UIAMenuItem"
                | "UIATabItem"
                | "UIAListItem"
                | "UIATreeItem"
                | "UIADataItem"
                | "UIACheckBox"
                | "UIARadioButton"
                | "UIASplitButton"
        )
    )
}

pub(crate) fn interactive_parent_label(role: Option<&str>, name: Option<&str>) -> Option<String> {
    if !is_interactive_text_parent_role(role) {
        return None;
    }
    let trimmed = name?.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Returns `true` strictly for non-focused, non-password `UIAText` nodes whose
/// non-scroll UIA action pattern availability was positively cached (`actions_known`)
/// and contains no non-scroll interactive action. Unknown password (`None`) or
/// unknown action availability (`!actions_known`) fails closed to `false`.
pub(crate) fn is_passive_uia_text(
    role: Option<&str>,
    focused: bool,
    password: Option<bool>,
    actions_known: bool,
    actions: &[String],
) -> bool {
    role == Some("UIAText")
        && !focused
        && password == Some(false)
        && actions_known
        && actions.iter().all(|action| {
            matches!(
                action.as_str(),
                UIA_ACTION_SCROLL_INTO_VIEW | UIA_ACTION_SCROLL
            )
        })
}

/// Skip expensive `WindowFromPoint` / `ElementFromPoint` / `CompareElements`
/// COM hit-testing only during BFS tree walks (`depth.is_some()`) on passive
/// `UIAText` nodes. Focused nodes, unknown action-cache state, and targeted
/// revalidation (`depth == None`) always retain full hit-testing.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn skip_hit_test_for_passive_text(
    depth: Option<usize>,
    role: Option<&str>,
    focused: bool,
    cached_focused: Option<bool>,
    password: Option<bool>,
    actions_known: bool,
    actions: &[String],
) -> bool {
    depth.is_some()
        && is_passive_uia_text(
            role,
            focused || cached_focused == Some(true),
            password,
            actions_known,
            actions,
        )
}

/// Conservative occlusion for a passive `UIAText` leaf whose COM hit-test was
/// skipped: reports `Some(true)` only when proven blocked, offscreen, or outside
/// known window bounds (`inside_window == Some(false)`), and `None` when window
/// bounds are unavailable (`None`) or the point is inside the window (never
/// fabricates `Some(false)`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn passive_text_occluded(
    window_blocked: bool,
    offscreen: Option<bool>,
    inside_window: Option<bool>,
) -> Option<bool> {
    if window_blocked || offscreen == Some(true) || inside_window == Some(false) {
        Some(true)
    } else {
        None
    }
}

fn normalize_ws_lower(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Returns `true` when a passive child `UIAText` under a named interactive
/// parent control is blank whitespace or its normalized text is already
/// contained inside the parent's normalized accessible name (e.g., button label
/// or word-split hyperlink run), while preserving explicitly ID'd spans or
/// distinct status badges not represented by the parent's name.
pub(crate) fn passive_text_covered_by_parent(
    parent_name: &str,
    text_name: Option<&str>,
    text_automation_id: Option<&str>,
) -> bool {
    let parent_norm = normalize_ws_lower(parent_name);
    if parent_norm.is_empty() {
        return false;
    }
    if text_automation_id.is_some_and(|s| !s.trim().is_empty()) {
        return false;
    }
    let child_norm = text_name.map(normalize_ws_lower).unwrap_or_default();
    child_norm.is_empty() || parent_norm.contains(&child_norm)
}

/// Classify a child node inside an unscoped `UIADocument` subtree.
pub(crate) fn classify_document_passive_text_leaf(
    facts: &PassiveTextNodeFacts,
    ctx: PassiveTextContext<'_>,
) -> PassiveTextDecision {
    if facts.role.as_deref() != Some("UIAText")
        || facts.focused
        || facts.password != Some(false)
        || !facts.actions_known
        || facts.has_non_scroll_action
    {
        return PassiveTextDecision::KeepNormal;
    }
    if let Some(parent_name) = ctx.interactive_parent_name
        && passive_text_covered_by_parent(
            parent_name,
            facts.name.as_deref(),
            facts.automation_id.as_deref(),
        )
    {
        return PassiveTextDecision::PruneIfLeaf;
    }
    let has_text_signal = facts.name.as_deref().is_some_and(|s| !s.trim().is_empty())
        || facts
            .help_text
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        || facts
            .automation_id
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
    if !has_text_signal {
        return PassiveTextDecision::PruneIfLeaf;
    }
    if ctx.unnamed_row_container
        && ctx.row_label_headroom_available
        && ctx.child_offscreen == Some(false)
        && ctx.parent_row_labels_kept < MAX_UNNAMED_ROW_LABELS_PER_CONTAINER
        && ctx.doc_row_labels_kept < UIA_DOCUMENT_MAX_ROW_LABEL_TEXT_NODES
    {
        return PassiveTextDecision::KeepUnnamedRowLabel;
    }
    if ctx.doc_passive_text_kept >= UIA_DOCUMENT_MAX_PASSIVE_TEXT_NODES {
        PassiveTextDecision::PruneIfLeaf
    } else {
        PassiveTextDecision::KeepStandaloneWithinBudget
    }
}

/// Honest truncation tag when intentional pruning omitted offscreen rows and/or
/// passive document text leaves without hitting a separate budget/provider error.
pub(crate) fn omission_truncation_reason(
    offscreen_rows_omitted: usize,
    passive_text_nodes_omitted: usize,
) -> Option<String> {
    match (offscreen_rows_omitted > 0, passive_text_nodes_omitted > 0) {
        (false, false) => None,
        (true, false) => Some("offscreen_rows_omitted".into()),
        (false, true) => Some("passive_text_nodes_omitted".into()),
        (true, true) => Some("offscreen_rows_and_passive_text_omitted".into()),
    }
}

/// Returns `true` when `truncation` reflects intentional pruning only (never a
/// cooperative timeout, depth cap, scan cap, or provider failure).
pub(crate) fn is_pruning_only_truncation(truncation: Option<&str>) -> bool {
    matches!(
        truncation,
        Some(
            "offscreen_rows_omitted"
                | "passive_text_nodes_omitted"
                | "offscreen_rows_and_passive_text_omitted"
        )
    )
}
