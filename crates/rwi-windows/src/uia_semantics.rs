//! Portable Windows UIA control-type roles, action vocabulary and value bounds.
//! Native UIA COM queries feed these helpers; no UIA mutation lives here.

pub const UIA_ACTION_INVOKE: &str = "UIAInvoke";
pub const UIA_ACTION_TOGGLE: &str = "UIAToggle";
pub const UIA_ACTION_EXPAND_COLLAPSE: &str = "UIAExpandCollapse";
pub const UIA_ACTION_SELECT: &str = "UIASelect";
pub const UIA_ACTION_SCROLL_INTO_VIEW: &str = "UIAScrollIntoView";
pub const UIA_ACTION_SCROLL: &str = rwi_core::NATIVE_SCROLL_ACTION;

pub const SUPPORTED_NATIVE_ACTIONS: &[&str] = &[
    UIA_ACTION_INVOKE,
    UIA_ACTION_TOGGLE,
    UIA_ACTION_EXPAND_COLLAPSE,
    UIA_ACTION_SELECT,
    UIA_ACTION_SCROLL_INTO_VIEW,
    UIA_ACTION_SCROLL,
];

pub const UIA_TREE_MAX_NODES: usize = 512;
pub const UIA_TREE_MAX_DEPTH: usize = 32;
pub const UIA_TREE_RAW_MAX_DEPTH: usize = 96;
#[cfg_attr(not(windows), allow(dead_code))]
pub const UIA_TREE_MAX_TRANSPARENT_WRAPPERS: usize = 1024;
#[cfg_attr(not(windows), allow(dead_code))]
pub const UIA_TREE_MAX_OFFSCREEN_ROWS_SCANNED: usize = 2048;
pub const UIA_TREE_MAX_DURATION_MS: u64 = 2500;
pub const UIA_VALUE_TRANSPORT_CHARS: usize = 64;
pub const UIA_DESCRIPTION_TRANSPORT_CHARS: usize = 64;

pub fn is_chromium_uia_window_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Chrome_WidgetWin_1"
            | "Chrome_WidgetWin_0"
            | "Chrome_RenderWidgetHostHWND"
            | "Intermediate D3D Window"
    )
}

pub fn is_excluded_wechat_process(exe_name_or_path: &str) -> bool {
    let lower = exe_name_or_path.trim().to_lowercase();
    if lower.is_empty() {
        return false;
    }
    const EXCLUDED_TOKENS: [&str; 8] = [
        "wechat",
        "weixin",
        "wxwork",
        "wework",
        "wecom",
        "微信",
        "企业微信",
        "企業微信",
    ];
    EXCLUDED_TOKENS.iter().any(|token| lower.contains(token))
}

pub fn is_transparent_web_wrapper(
    role: Option<&str>,
    name: Option<&str>,
    automation_id: Option<&str>,
    help_text: Option<&str>,
    value: Option<&str>,
    actions: &[String],
) -> bool {
    matches!(role, Some("UIAGroup" | "UIACustom" | "UIAPane"))
        && [name, automation_id, help_text, value]
            .into_iter()
            .all(|value| value.is_none_or(|text| text.trim().is_empty()))
        && actions
            .iter()
            .all(|action| action == UIA_ACTION_SCROLL_INTO_VIEW)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowContainerScope {
    ListOrTable,
    Tree,
}

/// Identifies virtualized row containers (`List`/`Table`/`DataGrid`/`Tree`/`TreeItem`)
/// whose offscreen row children can be pruned using cached `UIA_IsOffscreenPropertyId`.
pub fn row_container_scope(role: Option<&str>) -> Option<RowContainerScope> {
    match role {
        Some("UIAList" | "UIATable" | "UIADataGrid") => Some(RowContainerScope::ListOrTable),
        Some("UIATree" | "UIATreeItem") => Some(RowContainerScope::Tree),
        _ => None,
    }
}

/// Returns `true` strictly when a child row (`ListItem`/`DataItem`/`TreeItem`) inside
/// a virtualized row container is explicitly reported `CachedIsOffscreen == Some(true)`.
/// Unknown (`None`) or visible (`Some(false)`) rows and structural children (`UIAHeader`,
/// `UIAScrollBar`, buttons) are never pruned.
pub fn is_prunable_offscreen_row(
    parent_scope: Option<RowContainerScope>,
    child_role: Option<&str>,
    child_offscreen: Option<bool>,
) -> bool {
    if child_offscreen != Some(true) {
        return false;
    }
    match parent_scope {
        Some(RowContainerScope::ListOrTable) => {
            matches!(
                child_role,
                Some("UIAListItem" | "UIADataItem" | "UIATreeItem")
            )
        }
        Some(RowContainerScope::Tree) => matches!(child_role, Some("UIATreeItem")),
        None => false,
    }
}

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

/// Map UIA `ExpandCollapseState` (`0..=3`) to `(expanded, label)`.
/// `PartiallyExpanded` (`2`) maps `expanded` to `None` (honest tri-state, matching
/// `ToggleState::Indeterminate`), while `LeafNode` (`3`) is not expandable (`None`).
pub fn expand_collapse_state(state: i32) -> Option<(Option<bool>, &'static str)> {
    match state {
        0 => Some((Some(false), "collapsed")),
        1 => Some((Some(true), "expanded")),
        2 => Some((None, "partially_expanded")),
        3 => Some((None, "leaf_node")),
        _ => None,
    }
}

/// Sparse `Element.focused` projection: `Some(true)` only when authoritative focus
/// matched this element under the window root; `None` otherwise (never `Some(false)`).
pub fn sparse_focused_flag(focus: Option<bool>) -> Option<bool> {
    (focus == Some(true)).then_some(true)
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

/// WinUI 3 / DirectComposition XAML Island child host classes whose visuals are
/// composited above sibling Win32 child HWNDs (such as `RichEditD2DPT` in
/// Windows 11 Notepad) even when legacy `WindowFromPoint`/`ElementFromPoint`
/// falls through to the underlying sibling HWND.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_xaml_island_host_class(class: &str) -> bool {
    matches!(
        class,
        "InputSiteWindowClass"
            | "Windows.UI.Input.InputSite.WindowClass"
            | "Microsoft.UI.Content.DesktopChildSiteBridge"
            | "Windows.UI.Composition.DesktopWindowContentBridge"
            | "Xaml_WindowedPopupClass"
    )
}

/// Extract the hosting Win32 HWND encoded in a standard UIA `UiaAppendRuntimeId`
/// (`[0x2A, hwnd, ...]`) runtime ID when a leaf control has no `NativeWindowHandle`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn runtime_id_host_hwnd(rid: &[i32]) -> Option<usize> {
    if rid.len() >= 2 && rid[0] == 42 && rid[1] != 0 {
        Some(rid[1] as u32 as usize)
    } else {
        None
    }
}

/// Result of comparing an observed UIA element `e` against the UIA element
/// returned by `ElementFromPoint(center)` within the same top-level window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum HitMatch {
    /// `ElementFromPoint` returned `e` itself or a descendant of `e`.
    Matched,
    /// `ElementFromPoint` returned a non-desktop ancestor container of `e`
    /// (for example JavaFX `GlassWndClass` `UIAWindow` or Avalonia parent
    /// containers whose `ElementProviderFromPoint` does not drill into `e`).
    AncestorContainer,
    /// `ElementFromPoint` returned a same-window passive sibling `UIAText`/`UIAGroup`
    /// overlay sharing a passive editor-local container with a plain writable `UIAEdit`
    /// (e.g. VS Code Monaco `<textarea>` under `.view-lines`).
    LayeredTextOverlay,
    /// `ElementFromPoint` returned an unrelated element (e.g. sibling overlay/modal).
    OtherElement,
    /// Hit-testing was unavailable or timed out before proof completed.
    Unknown,
}

/// Resolve element occlusion when `WindowFromPoint` hits the bound top-level
/// window itself. Same-HWND sibling overlays/modals still report occluded; only
/// an exact hit, a non-desktop ancestor container fallback (JavaFX/Avalonia), or
/// proven DirectComposition XAML Island child-HWND fallthrough under the same
/// unblocked window clears a false occlusion when UIA reports the control on-screen.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn resolve_same_window_occlusion(
    hit_match: HitMatch,
    xaml_island_fallthrough: bool,
    window_blocked: bool,
    offscreen: Option<bool>,
    inside_window: bool,
) -> Option<bool> {
    let on_screen_unblocked = !window_blocked && offscreen == Some(false) && inside_window;
    match hit_match {
        HitMatch::Matched => Some(false),
        HitMatch::AncestorContainer | HitMatch::LayeredTextOverlay if on_screen_unblocked => {
            Some(false)
        }
        HitMatch::OtherElement | HitMatch::Unknown
            if xaml_island_fallthrough && on_screen_unblocked =>
        {
            Some(false)
        }
        HitMatch::AncestorContainer | HitMatch::LayeredTextOverlay | HitMatch::OtherElement => {
            Some(true)
        }
        HitMatch::Unknown => None,
    }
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
        assert_eq!(expand_collapse_state(0), Some((Some(false), "collapsed")));
        assert_eq!(expand_collapse_state(1), Some((Some(true), "expanded")));
        assert_eq!(expand_collapse_state(2), Some((None, "partially_expanded")));
        assert_eq!(expand_collapse_state(3), Some((None, "leaf_node")));
        assert_eq!(expand_collapse_state(99), None);
        assert_eq!(sparse_focused_flag(Some(true)), Some(true));
        assert_eq!(sparse_focused_flag(Some(false)), None);
        assert_eq!(sparse_focused_flag(None), None);
        assert!(SUPPORTED_NATIVE_ACTIONS.contains(&UIA_ACTION_INVOKE));
        assert!(SUPPORTED_NATIVE_ACTIONS.contains(&UIA_ACTION_SCROLL_INTO_VIEW));
        assert!(SUPPORTED_NATIVE_ACTIONS.contains(&UIA_ACTION_SCROLL));
    }

    #[test]
    fn chromium_and_wechat_guards_are_exact_and_case_insensitive() {
        for class in [
            "Chrome_WidgetWin_1",
            "Chrome_WidgetWin_0",
            "Chrome_RenderWidgetHostHWND",
            "Intermediate D3D Window",
        ] {
            assert!(is_chromium_uia_window_class(class));
        }
        assert!(!is_chromium_uia_window_class("Chrome_WidgetWin_2"));
        for process in [
            "WeChat.exe",
            "WeChatAppEx.exe",
            "Weixin.exe",
            "WXWork.exe",
            "WXWorkWeb.exe",
            "WeWork.exe",
            "WeCom.exe",
            "微信",
            "微信.exe",
            "企业微信",
            "企业微信.exe",
            "企業微信",
            "企業微信.exe",
            r"C:\Program Files\Tencent\WeCom\WeCom.exe",
            r"C:\Program Files (x86)\Tencent\WeChat\WeChat.exe",
        ] {
            assert!(is_excluded_wechat_process(process), "{process}");
        }
        assert!(!is_excluded_wechat_process(""));
        assert!(!is_excluded_wechat_process("   "));
        assert!(!is_excluded_wechat_process("chrome.exe"));
        assert!(!is_excluded_wechat_process("msedge.exe"));
        assert!(!is_excluded_wechat_process("Code.exe"));
    }

    #[test]
    fn transparent_wrappers_skip_without_consuming_logical_depth() {
        #[derive(Clone)]
        struct Node {
            role: Option<&'static str>,
            name: Option<&'static str>,
            automation_id: Option<&'static str>,
            actions: Vec<String>,
            children: Vec<usize>,
        }
        let mut nodes = Vec::new();
        for index in 0..50 {
            nodes.push(Node {
                role: Some(match index % 3 {
                    0 => "UIAGroup",
                    1 => "UIACustom",
                    _ => "UIAPane",
                }),
                name: None,
                automation_id: None,
                actions: vec![],
                children: vec![index + 1],
            });
        }
        nodes.push(Node {
            role: Some("UIAButton"),
            name: Some("Submit"),
            automation_id: None,
            actions: vec![UIA_ACTION_INVOKE.into()],
            children: vec![],
        });
        let mut queue = vec![(0usize, 0usize, 0usize)];
        let mut logical_depth = 0;
        let mut button_found = false;
        while let Some((index, depth, raw_depth)) = queue.pop() {
            assert!(raw_depth <= UIA_TREE_RAW_MAX_DEPTH);
            let node = &nodes[index];
            let skipped = depth > 0
                && is_transparent_web_wrapper(
                    node.role,
                    node.name,
                    node.automation_id,
                    None,
                    None,
                    &node.actions,
                );
            if skipped {
                for child in node.children.iter().rev() {
                    queue.push((*child, depth, raw_depth + 1));
                }
            } else {
                logical_depth = logical_depth.max(depth);
                button_found |= node.name == Some("Submit");
                for child in node.children.iter().rev() {
                    queue.push((*child, depth + 1, raw_depth + 1));
                }
            }
        }
        assert!(button_found);
        assert!(logical_depth <= UIA_TREE_MAX_DEPTH);
    }

    #[test]
    fn transparent_raw_depth_limit_fails_closed_and_semantics_never_skip() {
        let mut raw_depth = 0;
        let mut complete = true;
        while raw_depth <= UIA_TREE_RAW_MAX_DEPTH {
            raw_depth += 1;
            if raw_depth > UIA_TREE_RAW_MAX_DEPTH {
                complete = false;
            }
        }
        assert!(!complete);
        let scroll = vec![UIA_ACTION_SCROLL_INTO_VIEW.to_owned()];
        assert!(!is_transparent_web_wrapper(
            Some("UIAGroup"),
            Some("Named"),
            None,
            None,
            None,
            &[],
        ));
        assert!(!is_transparent_web_wrapper(
            Some("UIAPane"),
            None,
            Some("automation"),
            None,
            None,
            &[],
        ));
        assert!(!is_transparent_web_wrapper(
            Some("UIACustom"),
            None,
            None,
            None,
            None,
            &[UIA_ACTION_INVOKE.into()],
        ));
        assert!(is_transparent_web_wrapper(
            Some("UIAGroup"),
            Some("  "),
            None,
            None,
            None,
            &scroll,
        ));
        // Scrollable containers advertising UIAScroll must never be skipped as transparent wrappers.
        assert!(!is_transparent_web_wrapper(
            Some("UIAPane"),
            None,
            None,
            None,
            None,
            &[UIA_ACTION_SCROLL.into()],
        ));
    }

    #[test]
    fn xaml_island_fallthrough_clears_false_occlusion_without_weakening_real_occlusion() {
        assert!(is_xaml_island_host_class("InputSiteWindowClass"));
        assert!(is_xaml_island_host_class(
            "Microsoft.UI.Content.DesktopChildSiteBridge"
        ));
        assert!(!is_xaml_island_host_class("RichEditD2DPT"));
        assert!(!is_xaml_island_host_class("Chrome_WidgetWin_1"));
        assert_eq!(
            runtime_id_host_hwnd(&[42, 14_681_122, 4, 93]),
            Some(14_681_122)
        );
        assert_eq!(runtime_id_host_hwnd(&[7, 14_681_122]), None);
        assert_eq!(runtime_id_host_hwnd(&[42, 0]), None);
        // Direct hit is never occluded.
        assert_eq!(
            resolve_same_window_occlusion(HitMatch::Matched, false, true, Some(true), false),
            Some(false)
        );
        // Same-window WinUI 3 XAML Island over sibling Win32 HWND clears false occlusion.
        assert_eq!(
            resolve_same_window_occlusion(HitMatch::OtherElement, true, false, Some(false), true),
            Some(false)
        );
        assert_eq!(
            resolve_same_window_occlusion(HitMatch::Unknown, true, false, Some(false), true),
            Some(false)
        );
        // Ancestor container ElementFromPoint (e.g. JavaFX GlassWndClass / Avalonia TextBlock)
        // clears false occlusion only when window is unblocked, on-screen, and inside bounds.
        assert_eq!(
            resolve_same_window_occlusion(
                HitMatch::AncestorContainer,
                false,
                false,
                Some(false),
                true
            ),
            Some(false)
        );
        assert_eq!(
            resolve_same_window_occlusion(
                HitMatch::AncestorContainer,
                false,
                true,
                Some(false),
                true
            ),
            Some(true)
        );
        assert_eq!(
            resolve_same_window_occlusion(
                HitMatch::AncestorContainer,
                false,
                false,
                Some(true),
                true
            ),
            Some(true)
        );
        assert_eq!(
            resolve_same_window_occlusion(
                HitMatch::AncestorContainer,
                false,
                false,
                Some(false),
                false
            ),
            Some(true)
        );
        // Blocked window, offscreen control, outside bounds, or non-island same-HWND overlay stay occluded.
        assert_eq!(
            resolve_same_window_occlusion(HitMatch::OtherElement, true, true, Some(false), true),
            Some(true)
        );
        assert_eq!(
            resolve_same_window_occlusion(HitMatch::OtherElement, true, false, Some(true), true),
            Some(true)
        );
        assert_eq!(
            resolve_same_window_occlusion(HitMatch::OtherElement, true, false, Some(false), false),
            Some(true)
        );
        assert_eq!(
            resolve_same_window_occlusion(HitMatch::OtherElement, false, false, Some(false), true),
            Some(true)
        );
        assert_eq!(
            resolve_same_window_occlusion(HitMatch::Unknown, false, false, Some(false), true),
            None
        );
    }
}
