//! Same-window passive text/group overlay equivalence for layered web editors
//! (e.g. VS Code / Electron Monaco `<textarea class="inputarea">` `UIAEdit`
//! covered by sibling `.view-lines` `UIAText`/`UIAGroup`; `RWI-TICKET-20261214-007`
//! `BUG-C1-02`, symmetric with macOS PR #61 `layered_text.rs`).
//!
//! Strictly fail-closed:
//! - Original target MUST be an ordinary plain `UIAEdit` (never password or
//!   unknown password, never `UIADocument`), enabled (`Some(true)`), natively
//!   writable (`ValuePattern` or `TextPattern` `IsReadOnly == false`), same
//!   provider PID, under the exact bound window, containing `point`.
//! - Hit element MUST belong to the exact same provider PID and bound window,
//!   be non-password, contain `point`, have passive non-interactive UIA actions
//!   (`Invoke`/`Toggle`/`ExpandCollapse`/`SelectionItem` all positively `false`),
//!   and have role ONLY `UIAText` or `UIAGroup`.
//! - Bounded `parent_of` chains (max 6 hops, O(1) `HashSet<K>` cycle detection)
//!   MUST meet at a common editor-local passive container (`UIAGroup` /
//!   `UIACustom` / `UIAPane` with `is_dialog != true` — NEVER page-wide
//!   `UIADocument`, `UIAWindow`, dialogs/popups, or interactive controls), and
//!   EVERY intermediate ancestor on BOTH chains MUST be an allowed passive
//!   container (`passive_overlay == true`).
use rwi_core::Result;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;

pub(crate) const LAYERED_TEXT_MAX_ANCESTOR_HOPS: usize = 6;

/// Returns `true` when `hit_matches` should evaluate `equivalent_layered_text_overlay`.
/// Both `HitMatch::OtherElement` (shallow sibling overlay) and `HitMatch::Unknown`
/// (deep Electron/VS Code `.view-line` > `HIT_DESCENDANT_MAX_STEPS` hops below Desktop)
/// qualify because `equivalent_layered_text_overlay` independently proves 3-node
/// window ancestry (`under_root_until` up to `UIA_TREE_RAW_MAX_DEPTH`), same PID,
/// on-screen non-password writable `UIAEdit`, and a 6-hop shared passive container.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn should_check_layered_text_overlay(
    hit_match: crate::uia_semantics::HitMatch,
    check_layered_text: bool,
) -> bool {
    check_layered_text
        && matches!(
            hit_match,
            crate::uia_semantics::HitMatch::OtherElement | crate::uia_semantics::HitMatch::Unknown
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum OverlayRole {
    Edit,
    Text,
    Group,
    Container,
    Document,
    DialogOrPopup,
    Other,
}

/// Result of one upward `parent_of` step during layered-text ancestry checking.
/// Distinguishes a legitimate end-of-tree (`RootEnd`, e.g. `S_OK + null`) from a
/// COM/provider failure (`Unavailable`) so Chain 1 never silently keeps partial
/// ancestors when an enclosing dialog/button above a passive group fails to read.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum ParentStep<N> {
    Parent(N),
    RootEnd,
    Unavailable,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct LayeredTextFacts {
    pub role: OverlayRole,
    pub same_provider: bool,
    pub same_window: bool,
    pub contains_point: bool,
    pub onscreen: bool,
    pub plain_non_password: bool,
    pub enabled: bool,
    pub writable: bool,
    pub passive_overlay: bool,
}

impl LayeredTextFacts {
    fn scoped(&self) -> bool {
        self.same_provider && self.same_window && self.contains_point && self.onscreen
    }
}

/// Classify a UIA node's role, canonical ARIA role, and dialog hints for
/// layered-text equivalence. Page-wide `UIADocument` maps to `Document` (never
/// a common container, breaks Chain 1 cleanly); dialogs/alerts/menus/popovers
/// map to `DialogOrPopup`; interactive controls (`UIAButton`, `UIAHyperlink`,
/// `UIAListItem`, `UIAComboBox`, etc.) and unknown roles map to `Other` (fail
/// closed on BOTH chains).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn classify_uia_overlay_role(
    role: Option<&str>,
    is_dialog: Option<bool>,
    aria_role: Option<&str>,
    localized_control_type: Option<&str>,
) -> OverlayRole {
    if is_dialog == Some(true) {
        return OverlayRole::DialogOrPopup;
    }
    if let Some(aria) = aria_role {
        for token in aria.split_whitespace() {
            let lower = token.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "dialog"
                    | "alertdialog"
                    | "alert"
                    | "menu"
                    | "menubar"
                    | "menuitem"
                    | "menuitemcheckbox"
                    | "menuitemradio"
                    | "tooltip"
                    | "popover"
            ) {
                return OverlayRole::DialogOrPopup;
            }
            if matches!(
                lower.as_str(),
                "button"
                    | "link"
                    | "listitem"
                    | "treeitem"
                    | "option"
                    | "tab"
                    | "combobox"
                    | "listbox"
                    | "checkbox"
                    | "radio"
                    | "switch"
            ) {
                return OverlayRole::Other;
            }
        }
    }
    if localized_control_type.is_some_and(|lct| {
        let lower = lct.trim().to_ascii_lowercase();
        lower.contains("dialog")
            || lower.contains("alert")
            || lower.contains("popover")
            || lower.contains("menu")
    }) {
        return OverlayRole::DialogOrPopup;
    }
    match role {
        Some("UIAWindow" | "UIAMenu" | "UIAMenuBar" | "UIAToolTip" | "UIATitleBar") => {
            OverlayRole::DialogOrPopup
        }
        Some("UIADocument") => OverlayRole::Document,
        Some("UIAEdit") => OverlayRole::Edit,
        Some("UIAText") => OverlayRole::Text,
        Some("UIAGroup") => OverlayRole::Group,
        Some("UIACustom" | "UIAPane") => OverlayRole::Container,
        _ => OverlayRole::Other,
    }
}

fn is_allowed_common_container(role: OverlayRole) -> bool {
    matches!(role, OverlayRole::Group | OverlayRole::Container)
}

/// Pure, offline-testable layered text-overlay equivalence predicate with O(1)
/// `HashSet<K>` cycle detection, symmetric passive-container enforcement, and
/// bounded 3-node window-ancestry verification (`original`, `hit`, and the
/// single matched common container) to avoid O(H * D) COM RPC blowup.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn layered_text_overlay_allowed<N: Clone, K: Eq + Hash + Clone>(
    original: &N,
    hit: &N,
    mut deadline_exceeded: impl FnMut() -> bool,
    mut checkpoint_step: impl FnMut() -> Result<()>,
    mut node_key: impl FnMut(&N) -> Result<Option<K>>,
    mut inspect: impl FnMut(&N, bool, bool) -> Result<LayeredTextFacts>,
    mut parent_of: impl FnMut(&N) -> Result<ParentStep<N>>,
    mut is_window_root: impl FnMut(&N) -> Result<bool>,
    mut verify_under_window: impl FnMut(&N) -> Result<bool>,
    mut same_element: impl FnMut(&N, &N) -> Result<bool>,
) -> Result<bool> {
    checkpoint_step()?;
    if deadline_exceeded() {
        return Ok(false);
    }
    let Some(orig_key) = node_key(original)? else {
        return Ok(false);
    };
    let Some(hit_key) = node_key(hit)? else {
        return Ok(false);
    };
    if orig_key == hit_key {
        return Ok(false);
    }
    let target = inspect(original, true, false)?;
    if target.role != OverlayRole::Edit
        || !target.scoped()
        || !target.plain_non_password
        || !target.enabled
        || !target.writable
    {
        return Ok(false);
    }
    let overlay = inspect(hit, false, true)?;
    if !matches!(overlay.role, OverlayRole::Text | OverlayRole::Group)
        || !overlay.scoped()
        || !overlay.plain_non_password
        || !overlay.passive_overlay
    {
        return Ok(false);
    }
    if !verify_under_window(original)? || !verify_under_window(hit)? {
        return Ok(false);
    }

    // Chain 1: collect bounded same-PID passive editor-local container
    // ancestors of `original` strictly below `window_root` and `UIADocument`.
    // Any dialog/popup, interactive control (`Other`), or non-passive group
    // enclosing `original` fails closed immediately (rejecting `UIAButton ->
    // PassiveGroup -> { UIAEdit, UIAText }` click-bubbling bypasses).
    let mut visited_orig = HashSet::from([orig_key]);
    let mut original_ancestors: HashMap<K, N> =
        HashMap::with_capacity(LAYERED_TEXT_MAX_ANCESTOR_HOPS);
    let mut cur = original.clone();
    for _ in 0..LAYERED_TEXT_MAX_ANCESTOR_HOPS {
        checkpoint_step()?;
        if deadline_exceeded() {
            return Ok(false);
        }
        let p = match parent_of(&cur)? {
            ParentStep::Parent(p) => p,
            ParentStep::RootEnd => break,
            ParentStep::Unavailable => return Ok(false),
        };
        if is_window_root(&p)? {
            break;
        }
        let Some(pk) = node_key(&p)? else {
            return Ok(false);
        };
        if !visited_orig.insert(pk.clone()) {
            return Ok(false);
        }
        let pf = inspect(&p, false, false)?;
        if !pf.same_provider || !pf.same_window || pf.role == OverlayRole::DialogOrPopup {
            return Ok(false);
        }
        if pf.role == OverlayRole::Document {
            break;
        }
        if !is_allowed_common_container(pf.role) || !pf.passive_overlay {
            return Ok(false);
        }
        original_ancestors.insert(pk, p.clone());
        cur = p;
    }
    if original_ancestors.is_empty() {
        return Ok(false);
    }

    // Chain 2: walk `hit`'s parent chain up to `LAYERED_TEXT_MAX_ANCESTOR_HOPS`
    // looking for a shared editor-local passive container ancestor. EVERY
    // intermediate ancestor on `hit`'s chain MUST be an allowed passive
    // container (`passive_overlay == true`), rejecting nested buttons/links,
    // interactive groups, dialogs/popups, or page-wide `UIADocument`.
    let mut visited_hit = HashSet::from([hit_key]);
    let mut cur = hit.clone();
    for _ in 0..LAYERED_TEXT_MAX_ANCESTOR_HOPS {
        checkpoint_step()?;
        if deadline_exceeded() {
            return Ok(false);
        }
        let p = match parent_of(&cur)? {
            ParentStep::Parent(p) => p,
            ParentStep::RootEnd => break,
            ParentStep::Unavailable => return Ok(false),
        };
        if is_window_root(&p)? {
            break;
        }
        let Some(pk) = node_key(&p)? else {
            return Ok(false);
        };
        if !visited_hit.insert(pk.clone()) {
            return Ok(false);
        }
        let pf = inspect(&p, false, false)?;
        if !pf.same_provider
            || !pf.same_window
            || !is_allowed_common_container(pf.role)
            || !pf.passive_overlay
        {
            return Ok(false);
        }
        if let Some(orig_anc) = original_ancestors.get(&pk) {
            if !same_element(orig_anc, &p)? || !verify_under_window(&p)? {
                return Ok(false);
            }
            checkpoint_step()?;
            if deadline_exceeded() {
                return Ok(false);
            }
            return Ok(true);
        }
        cur = p;
    }
    Ok(false)
}

#[cfg(test)]
mod tests;
