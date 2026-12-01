//! Pure Windows capability catalog contracts; never constructs a native backend.
use super::*;

#[test]
fn windows_catalog_advertises_parity_tools_and_keeps_unimplemented_tools_honest() {
    for tool in [
        "computer.discover",
        "computer.bind_window",
        "computer.observe",
        "computer.capture_visual",
        "computer.act",
        "computer.act_checked",
        "computer.verify",
        "computer.recover_input",
        "computer.pointer_feedback",
        "computer.focus_element",
        "computer.set_text",
        "computer.focus_window",
        "computer.move_window",
        "computer.hotkey",
        "computer.lifecycle_preflight",
        "computer.launch_application",
        "computer.activate_window",
        "computer.lifecycle_receipt",
    ] {
        assert!(windows_tool_implemented(tool), "{tool}");
    }
    for unsupported in [
        "computer.live",
        "computer.attach_window",
        "computer.detach_window",
        "computer.select_window_local",
        "computer.future_unknown",
    ] {
        assert!(!windows_tool_implemented(unsupported), "{unsupported}");
    }
}

#[test]
fn windows_prerequisites_separate_desktop_hotkeys_from_selected_window_operations() {
    let caps = json!({
        "foreground_keyboard": {"implemented": true},
        "focus_element": {"implemented": true},
        "set_text": {"implemented": true},
    });
    assert_eq!(windows_prerequisite("computer.discover", &caps), None);
    assert_eq!(windows_prerequisite("computer.bind_window", &caps), None);
    assert_eq!(
        windows_prerequisite("computer.pointer_feedback", &caps),
        None
    );
    assert_eq!(windows_prerequisite("computer.hotkey", &caps), None);
    for tool in [
        "computer.observe",
        "computer.capture_visual",
        "computer.act",
        "computer.act_checked",
        "computer.verify",
        "computer.focus_window",
        "computer.move_window",
        "computer.focus_element",
        "computer.set_text",
    ] {
        assert_eq!(
            windows_prerequisite(tool, &caps),
            Some("selected_window_required"),
            "{tool}"
        );
    }
    let readonly = json!({"foreground_keyboard": {"implemented": false}});
    assert_eq!(
        windows_prerequisite("computer.hotkey", &readonly),
        Some("desktop_global_keyboard_grant_required")
    );
}
