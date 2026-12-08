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

/// True only when `AXUIElementCopyActionNames` succeeded or reported that the element
/// legitimately exposes no actions (`kAXErrorActionUnsupported = -25206`,
/// `kAXErrorNoValue = -25212`). Real AX IPC errors (e.g. `-25204` timeout) and
/// `kAXErrorAttributeUnsupported = -25205` (which is not an action-list absence code
/// per Apple SDK `AXError.h`) return false so callers fail closed instead of treating
/// an unreadable control as actionless.
pub(in crate::native) fn classify_action_names_status(status: i32) -> bool {
    matches!(status, 0 | -25206 | -25212)
}

/// Strictly decode every row returned by `AXUIElementCopyActionNames`.
/// Any non-`CFString` or decode failure fails closed to `(Vec::new(), false)` so
/// malformed action arrays can never silently drop interactive actions and mark a
/// control as passive/actionless (`RWI-TICKET-20261209-003`).
pub(in crate::native) fn decode_action_name_rows<E>(
    rows: impl IntoIterator<Item = std::result::Result<String, E>>,
) -> (Vec<String>, bool) {
    match rows.into_iter().collect::<std::result::Result<Vec<_>, _>>() {
        Ok(decoded) => (decoded, true),
        Err(_) => (Vec::new(), false),
    }
}

/// Bounded native action-name readback (`<= 12` names) plus `actions_known` indicator (`P3-001`).
pub(crate) fn action_names_checked(el: &Cf) -> (Vec<String>, bool) {
    unsafe {
        let mut names: crate::ffi::Ref = std::ptr::null();
        let status = ffi::AXUIElementCopyActionNames(el.0, &mut names);
        if status == 0 {
            if names.is_null() {
                return (Vec::new(), true);
            }
            match Cf::owned(names).and_then(|array| ffi::array(array.0, 12)) {
                Ok(rows) => decode_action_name_rows(rows.iter().map(|row| row.string())),
                Err(_) => (Vec::new(), false),
            }
        } else {
            if !names.is_null() {
                let _ = Cf::owned(names);
            }
            (Vec::new(), classify_action_names_status(status))
        }
    }
}

/// Pure-Rust `AXExpanded` -> `AXDisclosing` fallback policy (`P3-002`): only falls back to
/// `AXDisclosing` on `AXRow`/`AXOutline` when `AXExpanded` is genuinely absent
/// (`kAXErrorAttributeUnsupported` / `kAXErrorNoValue`). Real AX errors or non-boolean
/// values fail closed to `None` without triggering a fallback read.
pub(in crate::native) fn classify_expanded_fallback(
    role: &str,
    primary: std::result::Result<Option<bool>, &rwi_core::Fault>,
    disclosing: impl FnOnce() -> Option<bool>,
) -> Option<bool> {
    match primary {
        Ok(val) => val,
        Err(err) if ffi::attribute_is_absent(err, "AXExpanded") => {
            matches!(role, "AXRow" | "AXOutline")
                .then(disclosing)
                .flatten()
        }
        Err(_) => None,
    }
}

/// Read `AXExpanded` on expandable roles only, with strict `attribute_is_absent` fallback to
/// `AXDisclosing` on `AXRow`/`AXOutline` (`P3-002`).
pub(in crate::native) fn read_ax_expanded(el: &Cf, role: &str) -> Option<bool> {
    if !matches!(
        role,
        "AXDisclosureTriangle"
            | "AXRow"
            | "AXPopUpButton"
            | "AXComboBox"
            | "AXMenuButton"
            | "AXOutline"
    ) {
        return None;
    }
    let primary = el.attr("AXExpanded");
    classify_expanded_fallback(role, primary.as_ref().map(|v| v.boolean()), || {
        el.attr("AXDisclosing").ok().and_then(|v| v.boolean())
    })
}

/// True only for non-focused `AXStaticText` nodes whose action list was positively read
/// (`actions_known == true`) and contains no real interactive actions (empty,
/// `AXScrollToVisible`, or WebKit/Chromium's ubiquitous passive `AXShowMenu`).
/// Focused static text, unreadable action lists, or static text advertising active actions
/// (`AXPress`, `AXOpen`, `AXConfirm`, `AXPick`, etc.) keeps full hit-testing and is never pruned.
pub(in crate::native) fn is_passive_static_text(
    role: Option<&str>,
    actions: &[String],
    actions_known: bool,
    is_focused: bool,
) -> bool {
    actions_known
        && !is_focused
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
    actions_known: bool,
    text_label: Option<&str>,
    parent_role: Option<&str>,
    parent_name: Option<&str>,
    is_focused: bool,
    scoped_root: bool,
    kept_passive_text: usize,
) -> WebPassiveTextDecision {
    if scoped_root || !is_passive_static_text(role, actions, actions_known, is_focused) {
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
    let (actions, actions_known) = action_names_checked(node);
    if !is_passive_static_text(role, &actions, actions_known, is_focused) {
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
        actions_known,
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
        assert!(is_passive_static_text(
            Some("AXStaticText"),
            &[],
            true,
            false
        ));
        assert!(is_passive_static_text(
            Some("AXStaticText"),
            &["AXScrollToVisible".into()],
            true,
            false
        ));
        assert!(is_passive_static_text(
            Some("AXStaticText"),
            &["AXShowMenu".into(), "AXScrollToVisible".into()],
            true,
            false
        ));
        // Unreadable action list (real AX IPC error) must fail closed (never passive).
        assert!(!is_passive_static_text(
            Some("AXStaticText"),
            &[],
            false,
            false
        ));
        assert!(classify_action_names_status(0));
        // kAXErrorActionUnsupported = -25206 and kAXErrorNoValue = -25212 are valid absence codes.
        assert!(classify_action_names_status(-25206));
        assert!(classify_action_names_status(-25212));
        // kAXErrorAttributeUnsupported = -25205 and kAXErrorCannotComplete = -25204 must fail closed.
        assert!(!classify_action_names_status(-25205));
        assert!(!classify_action_names_status(-25204));
        // Malformed / non-CFString action rows must fail closed instead of silently dropping entries.
        assert_eq!(
            decode_action_name_rows::<&str>([Ok("AXScrollToVisible".into()), Ok("AXPress".into())]),
            (vec!["AXScrollToVisible".into(), "AXPress".into()], true)
        );
        assert_eq!(
            decode_action_name_rows([Ok("AXScrollToVisible".into()), Err("non_cfstring")]),
            (Vec::<String>::new(), false)
        );
        let (bad_actions, bad_known) = decode_action_name_rows([Err("non_cfstring")]);
        assert!(!is_passive_static_text(
            Some("AXStaticText"),
            &bad_actions,
            bad_known,
            false
        ));
        // Focused static text keeps hit-testing and is never pruned.
        assert!(!is_passive_static_text(
            Some("AXStaticText"),
            &[],
            true,
            true
        ));
        // Actionable static text keeps hit-testing and is never pruned.
        assert!(!is_passive_static_text(
            Some("AXStaticText"),
            &["AXPress".into()],
            true,
            false
        ));
        assert!(!is_passive_static_text(Some("AXButton"), &[], true, false));
        assert!(!is_passive_static_text(None, &[], true, false));
    }

    #[test]
    fn expanded_fallback_only_runs_when_ax_expanded_is_genuinely_absent() {
        let mut absent = rwi_core::fault("ax_attribute_unavailable", "unsupported");
        absent.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyAttributeValue",
            "attribute": "AXExpanded",
            "ax_error": -25205
        })));
        let mut timeout = rwi_core::fault("ax_attribute_unavailable", "timeout");
        timeout.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyAttributeValue",
            "attribute": "AXExpanded",
            "ax_error": -25204
        })));
        // Absent AXExpanded on AXRow/AXOutline falls back to AXDisclosing.
        assert_eq!(
            classify_expanded_fallback("AXRow", Err(&absent), || Some(true)),
            Some(true)
        );
        // Non-row role never calls AXDisclosing even when absent.
        assert_eq!(
            classify_expanded_fallback("AXPopUpButton", Err(&absent), || panic!(
                "must not fallback"
            )),
            None
        );
        // Real AX IPC error (-25204) fails closed without falling back.
        assert_eq!(
            classify_expanded_fallback("AXRow", Err(&timeout), || panic!(
                "must not fallback on timeout"
            )),
            None
        );
        // Non-boolean AXExpanded (`Ok(None)`) fails closed without falling back.
        assert_eq!(
            classify_expanded_fallback("AXRow", Ok(None), || panic!(
                "must not fallback on non-bool"
            )),
            None
        );
    }

    #[test]
    fn web_passive_text_omits_redundant_interactive_child_and_enforces_64_node_cap() {
        // Redundant same-named child under AXButton / AXLink / AXMenuItem / AXTab -> Omit.
        for parent_role in ["AXButton", "AXLink", "AXMenuItem", "AXTab"] {
            assert_eq!(
                classify_web_passive_text(
                    Some("AXStaticText"),
                    &[],
                    true,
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
                    true,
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
                true,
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
                true,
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
                true,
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
                true,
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
                true,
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
