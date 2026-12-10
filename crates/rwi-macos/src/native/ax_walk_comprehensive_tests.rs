use super::is_transparent_web_wrapper;
use rwi_core::fault;

#[test]
fn macos_ax_wrapper_requires_group_role() {
    assert!(!is_transparent_web_wrapper(
        Some("AXButton"),
        None,
        None,
        None,
        None,
        &[]
    ));
}
#[test]
fn macos_ax_wrapper_accepts_empty_group() {
    assert!(is_transparent_web_wrapper(
        Some("AXGroup"),
        None,
        None,
        None,
        None,
        &[]
    ));
}
#[test]
fn macos_ax_wrapper_accepts_generic_scroll_container() {
    assert!(is_transparent_web_wrapper(
        Some("AXGenericElement"),
        Some(" "),
        None,
        None,
        None,
        &["AXScrollToVisible".into()]
    ));
}
#[test]
fn macos_ax_wrapper_rejects_title() {
    assert!(!is_transparent_web_wrapper(
        Some("AXGroup"),
        Some("named"),
        None,
        None,
        None,
        &[]
    ));
}
#[test]
fn macos_ax_wrapper_rejects_description() {
    assert!(!is_transparent_web_wrapper(
        Some("AXGroup"),
        None,
        Some("help"),
        None,
        None,
        &[]
    ));
}
#[test]
fn macos_ax_wrapper_rejects_value() {
    assert!(!is_transparent_web_wrapper(
        Some("AXGroup"),
        None,
        None,
        Some("value"),
        None,
        &[]
    ));
}
#[test]
fn macos_ax_wrapper_rejects_identifier() {
    assert!(!is_transparent_web_wrapper(
        Some("AXGroup"),
        None,
        None,
        None,
        Some("id"),
        &[]
    ));
}
#[test]
fn macos_ax_wrapper_rejects_action_other_than_scroll() {
    assert!(!is_transparent_web_wrapper(
        Some("AXGroup"),
        None,
        None,
        None,
        None,
        &["AXPress".into()]
    ));
}
#[test]
fn macos_ax_wrapper_accepts_multiple_scroll_actions() {
    assert!(is_transparent_web_wrapper(
        Some("AXGenericElement"),
        None,
        None,
        None,
        None,
        &["AXScrollToVisible".into(), "AXScrollToVisible".into()]
    ));
}
#[test]
fn macos_ax_wrapper_rejects_missing_role() {
    assert!(!is_transparent_web_wrapper(
        None,
        None,
        None,
        None,
        None,
        &[]
    ));
}
#[test]
fn macos_ax_absent_children_distinguishes_timeout() {
    let e = fault("ax_attribute_unavailable", "x");
    assert!(!super::is_absent_ax_children(&e));
}
#[test]
fn macos_ax_absent_children_requires_matching_attribute() {
    let mut e = fault("ax_attribute_unavailable", "x");
    e.diagnostic = Some(Box::new(serde_json::json!({"attribute":"AXValue"})));
    assert!(!super::is_absent_ax_children(&e));
}
#[test]
fn macos_ax_wrapper_rejects_nonblank_whitespace_value() {
    assert!(!is_transparent_web_wrapper(
        Some("AXGroup"),
        None,
        None,
        Some(" v "),
        None,
        &[]
    ));
}
