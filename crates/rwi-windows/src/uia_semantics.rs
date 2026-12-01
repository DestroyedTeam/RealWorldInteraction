//! Portable Windows UIA control-type roles, action vocabulary and value bounds.
//! Native UIA COM queries feed these helpers; no UIA mutation lives here.

pub const UIA_ACTION_INVOKE: &str = "UIAInvoke";
pub const UIA_ACTION_TOGGLE: &str = "UIAToggle";
pub const UIA_ACTION_EXPAND_COLLAPSE: &str = "UIAExpandCollapse";
pub const UIA_ACTION_SELECT: &str = "UIASelect";
pub const UIA_ACTION_SCROLL_INTO_VIEW: &str = "UIAScrollIntoView";

#[cfg(test)]
pub const SUPPORTED_NATIVE_ACTIONS: &[&str] = &[
    UIA_ACTION_INVOKE,
    UIA_ACTION_TOGGLE,
    UIA_ACTION_EXPAND_COLLAPSE,
    UIA_ACTION_SELECT,
    UIA_ACTION_SCROLL_INTO_VIEW,
];

pub const UIA_TREE_MAX_NODES: usize = 512;
pub const UIA_TREE_MAX_DEPTH: usize = 32;
pub const UIA_TREE_MAX_DURATION_MS: u64 = 2500;
pub const UIA_VALUE_TRANSPORT_CHARS: usize = 64;
pub const UIA_DESCRIPTION_TRANSPORT_CHARS: usize = 64;

/// Map Windows `UIA_ControlTypePropertyId` to readable semantic role names,
/// keeping unknown future IDs verbatim (`UIAControlType:{id}`).
pub fn control_type_role(id: i32) -> String {
    match id {
        50000 => "UIAButton".into(),
        50001 => "UIACalendar".into(),
        50002 => "UIACheckBox".into(),
        50003 => "UIAComboBox".into(),
        50004 => "UIAEdit".into(),
        50005 => "UIAHyperlink".into(),
        50006 => "UIAImage".into(),
        50007 => "UIAListItem".into(),
        50008 => "UIAList".into(),
        50009 => "UIAMenu".into(),
        50010 => "UIAMenuBar".into(),
        50011 => "UIAMenuItem".into(),
        50012 => "UIAProgressBar".into(),
        50013 => "UIARadioButton".into(),
        50014 => "UIAScrollBar".into(),
        50015 => "UIASlider".into(),
        50016 => "UIASpinner".into(),
        50017 => "UIAStatusBar".into(),
        50018 => "UIATab".into(),
        50019 => "UIATabItem".into(),
        50020 => "UIAText".into(),
        50021 => "UIAToolBar".into(),
        50022 => "UIAToolTip".into(),
        50023 => "UIATree".into(),
        50024 => "UIATreeItem".into(),
        50025 => "UIACustom".into(),
        50026 => "UIAGroup".into(),
        50027 => "UIAThumb".into(),
        50028 => "UIADataGrid".into(),
        50029 => "UIADataItem".into(),
        50030 => "UIADocument".into(),
        50031 => "UIASplitButton".into(),
        50032 => "UIAWindow".into(),
        50033 => "UIAPane".into(),
        50034 => "UIAHeader".into(),
        50035 => "UIAHeaderItem".into(),
        50036 => "UIATable".into(),
        50037 => "UIATitleBar".into(),
        50038 => "UIASeparator".into(),
        50039 => "UIASemanticZoom".into(),
        50040 => "UIAAppBar".into(),
        other => format!("UIAControlType:{other}"),
    }
}

pub fn window_interaction_state_label(state: i32) -> &'static str {
    match state {
        0 => "running",
        1 => "closing",
        2 => "ready_for_user",
        3 => "blocked_by_modal_window",
        4 => "not_responding",
        _ => "unknown",
    }
}

pub fn toggle_state_label(state: i32) -> Option<(Option<bool>, &'static str)> {
    match state {
        0 => Some((Some(false), "off")),
        1 => Some((Some(true), "on")),
        2 => Some((None, "indeterminate")),
        _ => None,
    }
}

pub fn expand_collapse_label(state: i32) -> Option<&'static str> {
    match state {
        0 => Some("collapsed"),
        1 => Some("expanded"),
        2 => Some("partially_expanded"),
        3 => Some("leaf_node"),
        _ => None,
    }
}

/// Truncate transport-only description/value strings to `max_chars` Unicode
/// scalar values without splitting UTF-8 codepoints.
pub fn bounded_transport_text(raw: &str, max_chars: usize) -> (Option<String>, bool) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (None, false);
    }
    let mut chars = trimmed.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    let truncated = chars.next().is_some();
    (Some(taken), truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_type_mapping_covers_common_windows_and_msi_controls() {
        assert_eq!(control_type_role(50000), "UIAButton");
        assert_eq!(control_type_role(50002), "UIACheckBox");
        assert_eq!(control_type_role(50004), "UIAEdit");
        assert_eq!(control_type_role(50011), "UIAMenuItem");
        assert_eq!(control_type_role(50030), "UIADocument");
        assert_eq!(control_type_role(50032), "UIAWindow");
        assert_eq!(control_type_role(59999), "UIAControlType:59999");
    }

    #[test]
    fn transport_text_truncates_utf8_cleanly_and_drops_blank() {
        assert_eq!(bounded_transport_text("   ", 64), (None, false));
        assert_eq!(
            bounded_transport_text("Next >", 64),
            (Some("Next >".into()), false)
        );
        let wide = "中".repeat(70);
        let (out, trunc) = bounded_transport_text(&wide, UIA_VALUE_TRANSPORT_CHARS);
        assert!(trunc);
        assert_eq!(out.unwrap().chars().count(), UIA_VALUE_TRANSPORT_CHARS);
        const {
            assert!(UIA_DESCRIPTION_TRANSPORT_CHARS == 64);
            assert!(UIA_TREE_MAX_NODES >= 512 && UIA_TREE_MAX_DEPTH >= 32);
            assert!(UIA_TREE_MAX_DURATION_MS >= 2500);
        }
    }

    #[test]
    fn interaction_toggle_and_expand_labels_match_uia_enums() {
        assert_eq!(window_interaction_state_label(2), "ready_for_user");
        assert_eq!(window_interaction_state_label(3), "blocked_by_modal_window");
        assert_eq!(window_interaction_state_label(4), "not_responding");
        assert_eq!(toggle_state_label(0), Some((Some(false), "off")));
        assert_eq!(toggle_state_label(1), Some((Some(true), "on")));
        assert_eq!(toggle_state_label(2), Some((None, "indeterminate")));
        assert_eq!(expand_collapse_label(0), Some("collapsed"));
        assert_eq!(expand_collapse_label(1), Some("expanded"));
        assert!(SUPPORTED_NATIVE_ACTIONS.contains(&UIA_ACTION_INVOKE));
        assert!(SUPPORTED_NATIVE_ACTIONS.contains(&UIA_ACTION_SCROLL_INTO_VIEW));
    }
}
