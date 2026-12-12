use super::{
    WebAreaEngine, check_unfocused_webkit_policy, classify_incomplete_parent_walk,
    classify_web_area_engine, is_known_non_webkit_browser_executable,
    is_safari_or_webkit_executable,
};
use rwi_core::semantic_focus::FocusBooleanRead;

fn attrs(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_owned()).collect()
}
fn focused(value: Option<bool>, status: i32) -> FocusBooleanRead {
    FocusBooleanRead {
        native_status: status,
        value,
    }
}

#[test]
fn macos_webkit_safari_path_is_detected() {
    assert!(is_safari_or_webkit_executable(
        "/Applications/Safari.app/Contents/MacOS/Safari"
    ));
}
#[test]
fn macos_webkit_case_is_insensitive() {
    assert!(is_safari_or_webkit_executable(
        "/Applications/SAFARI.APP/Contents/MacOS/Safari"
    ));
}
#[test]
fn macos_webkit_chrome_path_is_not_safari() {
    assert!(!is_safari_or_webkit_executable(
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    ));
}
#[test]
fn macos_webkit_known_chromium_path_is_exempt() {
    assert!(is_known_non_webkit_browser_executable(
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    ));
}
#[test]
fn macos_webkit_known_firefox_path_is_exempt() {
    assert!(is_known_non_webkit_browser_executable(
        "/Applications/Firefox.app/Contents/MacOS/firefox"
    ));
}
#[test]
fn macos_webkit_unknown_path_is_not_attested() {
    assert!(!is_known_non_webkit_browser_executable(
        "/tmp/unknown-browser"
    ));
}
#[test]
fn macos_webkit_chromium_marker_wins_over_webkit_attrs() {
    assert_eq!(
        classify_web_area_engine(
            Some(&attrs(&["ChromeAXNodeId", "AXLayoutCount"])),
            None,
            None
        ),
        WebAreaEngine::ChromiumBlink
    );
}
#[test]
fn macos_webkit_area_attrs_attest_webkit() {
    assert_eq!(
        classify_web_area_engine(Some(&attrs(&["AXLayoutCount"])), None, None),
        WebAreaEngine::WebKit("webkit_web_area_attributes")
    );
}
#[test]
fn macos_webkit_element_attrs_attest_webkit() {
    assert_eq!(
        classify_web_area_engine(
            None,
            Some(&attrs(&["AXTextInputMarkedTextMarkerRange"])),
            None
        ),
        WebAreaEngine::WebKit("webkit_element_attributes")
    );
}
#[test]
fn macos_webkit_safari_executable_attests_webkit() {
    assert_eq!(
        classify_web_area_engine(
            None,
            None,
            Some("/Applications/Safari.app/Contents/MacOS/Safari")
        ),
        WebAreaEngine::WebKit("safari_or_webkit_executable")
    );
}
#[test]
fn macos_webkit_firefox_executable_is_non_webkit() {
    assert_eq!(
        classify_web_area_engine(
            None,
            None,
            Some("/Applications/Firefox.app/Contents/MacOS/firefox")
        ),
        WebAreaEngine::NonWebKitWebArea
    );
}
#[test]
fn macos_webkit_unknown_web_area_fails_closed() {
    assert_eq!(
        classify_web_area_engine(
            None,
            None,
            Some("/Applications/Unknown.app/Contents/MacOS/unknown")
        ),
        WebAreaEngine::WebKit("unclassified_ax_web_area_fail_closed")
    );
}
#[test]
fn macos_webkit_incomplete_chromium_marker_is_safe() {
    assert_eq!(
        classify_incomplete_parent_walk(Some(&attrs(&["ChromeAXNodeId"])), None),
        WebAreaEngine::ChromiumBlink
    );
}
#[test]
fn macos_webkit_incomplete_safari_is_safe() {
    assert_eq!(
        classify_incomplete_parent_walk(
            None,
            Some("/Applications/Safari.app/Contents/MacOS/Safari")
        ),
        WebAreaEngine::WebKit("incomplete_walk_safari_executable")
    );
}
#[test]
fn macos_webkit_incomplete_unknown_without_attrs_fails_closed() {
    assert_eq!(
        classify_incomplete_parent_walk(None, Some("/tmp/unknown")),
        WebAreaEngine::WebKit("incomplete_walk_unclassified_fail_closed")
    );
}
#[test]
fn macos_webkit_incomplete_dom_unknown_fails_closed() {
    assert_eq!(
        classify_incomplete_parent_walk(Some(&attrs(&["AXDOMIdentifier"])), Some("/tmp/unknown")),
        WebAreaEngine::WebKit("incomplete_walk_web_dom_fail_closed")
    );
}
#[test]
fn macos_webkit_incomplete_dom_firefox_is_exempt() {
    assert_eq!(
        classify_incomplete_parent_walk(
            Some(&attrs(&["AXDOMIdentifier"])),
            Some("/Applications/Firefox.app/Contents/MacOS/firefox")
        ),
        WebAreaEngine::NonWebKitWebArea
    );
}
#[test]
fn macos_webkit_incomplete_plain_attrs_are_not_web_area() {
    assert_eq!(
        classify_incomplete_parent_walk(Some(&attrs(&["AXRole"])), Some("/tmp/app")),
        WebAreaEngine::NotWebArea
    );
}
#[test]
fn macos_webkit_focused_target_bypasses_guard() {
    assert!(
        check_unfocused_webkit_policy(focused(Some(true), 0), || WebAreaEngine::WebKit("test"))
            .is_ok()
    );
}
#[test]
fn macos_webkit_unknown_focus_fails_closed_inside_webkit() {
    let e = check_unfocused_webkit_policy(focused(None, 0), || WebAreaEngine::WebKit("test"))
        .unwrap_err();
    assert_eq!(e.code, "webkit_set_text_requires_focus");
    assert_eq!(e.diagnostic.unwrap()["native_setter_attempted"], false);
}
#[test]
fn macos_webkit_unfocused_chromium_is_not_blocked() {
    assert!(
        check_unfocused_webkit_policy(focused(Some(false), 0), || WebAreaEngine::ChromiumBlink)
            .is_ok()
    );
}
#[test]
fn macos_webkit_probe_error_is_not_overridden_by_true() {
    let e = check_unfocused_webkit_policy(focused(Some(true), -25205), || {
        WebAreaEngine::WebKit("test")
    })
    .unwrap_err();
    assert_eq!(e.code, "webkit_set_text_requires_focus");
}
