//! Passive `AXStaticText` hit-test skip and `AXWebArea` node-budget guard (`PROP-006`).
//!
//! Avoids spending expensive `AXUIElementCopyElementAtPosition` / `label_hit` probes
//! on non-focused, actionless `AXStaticText` leaves, and bounds redundant or excessive
//! passive `AXStaticText` leaves inside `AXWebArea` subtrees so dense documents never
//! starve downstream controls under the 512-node traversal cap. Every omission is
//! accounted for in `Coverage.passive_text_nodes_omitted` (`complete: false`) and marks
//! the parent's `children_truncated = true`.
use super::*;

/// Maximum standalone passive `AXStaticText` leaves kept inside `AXWebArea` subtrees
/// during an unscoped window walk before remaining passive leaves are honestly omitted.
pub(super) const AX_WEB_MAX_PASSIVE_TEXT_NODES: usize = 64;

/// True only for non-focused `AXStaticText` nodes with no real interactive actions
/// (empty, `AXScrollToVisible`, or WebKit/Chromium's ubiquitous passive `AXShowMenu`).
/// Focused static text or static text advertising active actions (`AXPress`, `AXOpen`,
/// `AXConfirm`, `AXPick`, etc.) keeps full hit-testing and is never pruned.
pub(in crate::native) fn is_passive_static_text(
    role: Option<&str>,
    actions: &[String],
    is_focused: bool,
) -> bool {
    !is_focused
        && role == Some("AXStaticText")
        && actions
            .iter()
            .all(|a| matches!(a.as_str(), "AXScrollToVisible" | "AXShowMenu"))
}

/// Decision for a node visited inside an `AXWebArea` subtree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WebPassiveTextDecision {
    /// Not passive static text (or scoped drill-down / focused): process normally.
    NotPassive,
    /// Passive static text within budget: keep it (still skips hit-testing).
    Keep,
    /// Redundant same-named child of an interactive parent or over web passive cap:
    /// omit from `elements`, mark parent `children_truncated = true`, and record omission.
    Omit,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn classify_web_passive_text(
    role: Option<&str>,
    actions: &[String],
    text_label: Option<&str>,
    parent_role: Option<&str>,
    parent_name: Option<&str>,
    is_focused: bool,
    scoped_root: bool,
    kept_passive_text: usize,
) -> WebPassiveTextDecision {
    if scoped_root || !is_passive_static_text(role, actions, is_focused) {
        return WebPassiveTextDecision::NotPassive;
    }
    if matches!(
        parent_role,
        Some("AXButton" | "AXLink" | "AXMenuItem" | "AXTab")
    ) && let Some(parent_label) = parent_name.map(str::trim).filter(|s| !s.is_empty())
    {
        let child_label = text_label.map(str::trim).unwrap_or("");
        if child_label.is_empty() || child_label == parent_label {
            return WebPassiveTextDecision::Omit;
        }
    }
    if kept_passive_text >= AX_WEB_MAX_PASSIVE_TEXT_NODES {
        WebPassiveTextDecision::Omit
    } else {
        WebPassiveTextDecision::Keep
    }
}

pub(super) fn classify_web_node(
    node: &Cf,
    role: Option<&str>,
    parent: Option<&Element>,
    is_focused: bool,
    scoped_root: bool,
    kept_passive_text: usize,
) -> WebPassiveTextDecision {
    if scoped_root || is_focused || role != Some("AXStaticText") {
        return WebPassiveTextDecision::NotPassive;
    }
    let actions = action_names(node);
    if !is_passive_static_text(role, &actions, is_focused) {
        return WebPassiveTextDecision::NotPassive;
    }
    // Only read text label when the parent is an interactive role that could cover it.
    let parent_role = parent.and_then(|p| p.role.as_deref());
    let parent_name = parent.map(|p| p.name.as_str());
    let text_label = if matches!(
        parent_role,
        Some("AXButton" | "AXLink" | "AXMenuItem" | "AXTab")
    ) {
        node.attr("AXValue")
            .ok()
            .and_then(|v| v.string().ok())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| node.attr("AXTitle").ok().and_then(|v| v.string().ok()))
    } else {
        None
    };
    classify_web_passive_text(
        role,
        &actions,
        text_label.as_deref(),
        parent_role,
        parent_name,
        is_focused,
        scoped_root,
        kept_passive_text,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passive_static_text_classifier_protects_focused_actionable_and_other_roles() {
        assert!(is_passive_static_text(Some("AXStaticText"), &[], false));
        assert!(is_passive_static_text(
            Some("AXStaticText"),
            &["AXScrollToVisible".into()],
            false
        ));
        assert!(is_passive_static_text(
            Some("AXStaticText"),
            &["AXShowMenu".into(), "AXScrollToVisible".into()],
            false
        ));
        // Focused static text keeps hit-testing and is never pruned.
        assert!(!is_passive_static_text(Some("AXStaticText"), &[], true));
        // Actionable static text keeps hit-testing and is never pruned.
        assert!(!is_passive_static_text(
            Some("AXStaticText"),
            &["AXPress".into()],
            false
        ));
        assert!(!is_passive_static_text(Some("AXButton"), &[], false));
        assert!(!is_passive_static_text(None, &[], false));
    }

    #[test]
    fn web_passive_text_omits_redundant_interactive_child_and_enforces_64_node_cap() {
        // Redundant same-named child under AXButton / AXLink / AXMenuItem / AXTab -> Omit.
        for parent_role in ["AXButton", "AXLink", "AXMenuItem", "AXTab"] {
            assert_eq!(
                classify_web_passive_text(
                    Some("AXStaticText"),
                    &[],
                    Some("Submit"),
                    Some(parent_role),
                    Some("Submit"),
                    false,
                    false,
                    0,
                ),
                WebPassiveTextDecision::Omit,
                "redundant child of {parent_role}"
            );
            assert_eq!(
                classify_web_passive_text(
                    Some("AXStaticText"),
                    &[],
                    Some("   "),
                    Some(parent_role),
                    Some("Submit"),
                    false,
                    false,
                    0,
                ),
                WebPassiveTextDecision::Omit,
                "blank child of named {parent_role}"
            );
        }
        // Distinct label under interactive parent stays within budget.
        assert_eq!(
            classify_web_passive_text(
                Some("AXStaticText"),
                &[],
                Some("2 unread"),
                Some("AXButton"),
                Some("Inbox"),
                false,
                false,
                0,
            ),
            WebPassiveTextDecision::Keep
        );
        // Standalone passive text kept up to 64, omitted at 64+.
        assert_eq!(
            classify_web_passive_text(
                Some("AXStaticText"),
                &[],
                Some("Paragraph 64"),
                Some("AXGroup"),
                Some("Article"),
                false,
                false,
                AX_WEB_MAX_PASSIVE_TEXT_NODES - 1,
            ),
            WebPassiveTextDecision::Keep
        );
        assert_eq!(
            classify_web_passive_text(
                Some("AXStaticText"),
                &[],
                Some("Paragraph 65"),
                Some("AXGroup"),
                Some("Article"),
                false,
                false,
                AX_WEB_MAX_PASSIVE_TEXT_NODES,
            ),
            WebPassiveTextDecision::Omit
        );
        // Scoped root_element drill-down never omits passive text.
        assert_eq!(
            classify_web_passive_text(
                Some("AXStaticText"),
                &[],
                Some("Paragraph 200"),
                Some("AXLink"),
                Some("Paragraph 200"),
                false,
                true,
                200,
            ),
            WebPassiveTextDecision::NotPassive
        );
        // Focused passive text is never omitted even past the 64 cap.
        assert_eq!(
            classify_web_passive_text(
                Some("AXStaticText"),
                &[],
                Some("Selected text"),
                Some("AXGroup"),
                None,
                true,
                false,
                200,
            ),
            WebPassiveTextDecision::NotPassive
        );
    }

    #[test]
    fn skipped_hit_test_leaves_unblocked_in_bounds_visibility_conservatively_unknown() {
        assert_eq!(scoped_visibility(true, Some(false), None), (None, None));
        assert_eq!(
            scoped_visibility(false, Some(false), None),
            (Some(false), Some(true))
        );
        assert_eq!(
            scoped_visibility(true, Some(true), None),
            (Some(false), Some(true))
        );
    }
}
