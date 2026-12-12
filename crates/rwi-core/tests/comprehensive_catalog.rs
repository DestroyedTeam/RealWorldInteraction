//! Offline MCP catalog/schema contract matrix shared by the Rust adapter boundary.
use rwi_core::device::catalog;
use serde_json::json;

#[test]
fn catalog_has_a_bounded_nonempty_surface() {
    let defs = catalog::definitions();
    assert!(defs.len() >= 30);
    assert!(defs.len() <= 64);
    assert!(
        defs.iter()
            .all(|d| !d.name.is_empty() && !d.description.is_empty())
    );
}

#[test]
fn catalog_names_are_unique_and_namespaced() {
    let defs = catalog::definitions();
    for (i, left) in defs.iter().enumerate() {
        assert!(left.name.contains("."));
        assert!(defs.iter().skip(i + 1).all(|right| right.name != left.name));
    }
}

#[test]
fn catalog_schemas_are_objects() {
    for def in catalog::definitions() {
        assert_eq!(def.input_schema["type"], "object", "{}", def.name);
        assert!(def.input_schema["properties"].is_object(), "{}", def.name);
    }
}

#[test]
fn catalog_write_flags_match_declared_operation_classes() {
    let defs = catalog::definitions();
    for def in defs {
        if matches!(
            def.name,
            "computer.observe"
                | "computer.discover"
                | "computer.targets"
                | "computer.resolve"
                | "computer.image"
                | "computer.verify"
                | "computer.operation"
                | "computer.artifact"
                | "computer.pointer_feedback"
        ) {
            assert!(!def.writes, "{}", def.name);
        }
    }
}
#[test]
fn catalog_required_input_tools_reject_empty_arguments() {
    for name in [
        "computer.hotkey",
        "computer.set_text",
        "computer.focus_element",
        "computer.focus_window",
        "computer.select_window_local",
        "computer.attach_window",
        "computer.detach_window",
        "computer.recover_input",
        "computer.act",
    ] {
        assert!(catalog::validate(name, &json!({})).is_err(), "{name}");
    }
}

#[test]
fn catalog_required_observation_tools_reject_empty_arguments() {
    for name in [
        "computer.observe",
        "computer.capture_visual",
        "computer.live",
        "computer.resolve",
        "computer.claim",
        "computer.pointer_feedback",
        "computer.move_window",
        "computer.act_checked",
        "computer.verify",
        "computer.release",
        "computer.artifact",
    ] {
        assert!(catalog::validate(name, &json!({})).is_err(), "{name}");
    }
}

#[test]
fn catalog_required_discovery_and_window_tools_reject_empty_arguments() {
    for name in [
        "computer.discover",
        "computer.bind_window",
        "computer.image",
        "computer.resolve_view",
        "computer.cancel",
        "computer.operation",
        "computer.resize_window",
        "computer.window_state",
        "computer.window_local",
    ] {
        assert!(catalog::validate(name, &json!({})).is_err(), "{name}");
    }
}

#[test]
fn catalog_lifecycle_tools_require_explicit_request_payloads() {
    for name in [
        "computer.lifecycle_preflight",
        "computer.launch_application",
        "computer.activate_window",
        "computer.lifecycle_receipt",
    ] {
        assert!(catalog::validate(name, &json!({})).is_err(), "{name}");
    }
}

#[test]
fn catalog_browser_tools_require_session_arguments() {
    for name in ["browser.snapshot", "browser.act", "browser.session"] {
        assert!(catalog::validate(name, &json!({})).is_err(), "{name}");
    }
}

#[test]
fn catalog_unknown_or_malformed_tool_names_fail_closed() {
    assert!(catalog::validate("computer.not_a_real_tool", &json!({})).is_err());
    assert!(catalog::validate("", &json!({})).is_err());
    assert!(catalog::validate("browser", &json!({})).is_err());
}

#[test]
fn catalog_targets_optional_args_are_accepted() {
    let result = catalog::validate("computer.targets", &json!({}));
    assert!(result.is_ok());
}
