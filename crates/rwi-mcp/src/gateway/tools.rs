//! Advertised MCP tool assembly for the platform-neutral gateway.
use super::*;
use rwi_native_link::device::ToolSurfaceMode;

/// Compact high-level tool surface (`RWI-PROP-20261209-001`): omits the 26 low-level
/// device primitives and unconfigured `browser.*` tools while retaining full capability
/// through high-level convenience routes and `computer.js` REPL.
const COMPACT_SURFACE_TOOLS: &[&str] = &[
    // Discovery & window binding
    "computer.targets",
    "computer.discover",
    "computer.bind_window",
    "computer.attach_window",
    "computer.detach_window",
    // Inspection & cached metadata
    "computer.snapshot",
    "computer.controls",
    "computer.image",
    "computer.result",
    // High-level interaction & waiting
    "computer.click",
    "computer.reveal",
    "computer.type_text",
    "computer.set_text",
    "computer.press_key",
    "computer.press_hotkey",
    "computer.scroll",
    "computer.drag",
    "computer.batch",
    "computer.focus_element",
    "computer.wait_for",
    // REPL & operation control
    "computer.js",
    "computer.js_reset",
    "computer.operation",
    "computer.cancel",
];

#[cfg(test)]
pub(super) fn advertised_tools(ui_supported: bool) -> Vec<Tool> {
    advertised_tools_for_surface(ui_supported, ToolSurfaceMode::Full)
}

pub(super) fn advertised_tools_for_surface(ui_supported: bool, mode: ToolSurfaceMode) -> Vec<Tool> {
    let mut tools: Vec<_> = device::catalog::definitions()
        .into_iter()
        // The model route owns a four-field schema and internal lease.
        .filter(|d| {
            !matches!(
                d.name,
                "computer.focus_element"
                    | "computer.select_window_local"
                    | "computer.set_text"
                    | "computer.resize_window"
                    | "computer.window_state"
            )
        })
        .map(|mut d| {
            schema_numbers(&mut d.input_schema);
            if d.name == "computer.targets" {
                presentation::targets_text_schema(&mut d.input_schema);
            }
            if d.name == "computer.attach_window" {
                d.description = "Attach a NEW independent window target from the original desktop and exact discover selection (window/PID/native_epoch, relation initial). An expired catalog may be refreshed once after proven clean pre-dispatch rejection; only the identical selection in a complete bounded PID catalog is eligible. No activation, input, context/epoch substitution or uncertain retry. Other bindings remain unchanged; input leases remain shared. Inspect selection_preparation/details_ref if present.";
            }
            let tool = Tool::new(
                d.name,
                d.description,
                Arc::new(d.input_schema.as_object().unwrap().clone()),
            );
            match d.name {
                "computer.live" => tool.with_title("Control Live preview"),
                "computer.hotkey" => tool.with_title("Send foreground/system shortcut"),
                "computer.attach_window" => tool.with_title("Attach independent window"),
                "computer.detach_window" => tool.with_title("Detach window binding"),
                "browser.session" => tool.with_title("Owned browser session"),
                "browser.snapshot" => tool.with_title("Observe owned browser content"),
                "computer.targets" => tool.with_title("Inspect paired devices"),
                "computer.discover" => tool.with_title("Find native windows"),
                "computer.bind_window" => tool.with_title("Select exact native window"),
                "computer.observe" => tool.with_title("Observe selected window"),
                "computer.capture_visual" => tool.with_title("Capture read-only window visual"),
                "computer.act_checked" => tool.with_title("Act on exact observed control"),
                "computer.operation" => tool.with_title("Query original operation"),
                "computer.cancel" => tool.with_title("Cancel pending operation"),
                "computer.verify" => tool.with_title("Verify native state"),
                _ => tool,
            }
        })
        .collect();
    tools.push(Tool::new(
        "computer.result",
        "Read retained original metadata from this adapter's result_ref. No device RPC, capture or input. Use a JSON pointer and array pages; byte_offset=0 exports any large value as bounded UTF-8 JSON chunks. References expire independently of native execution; never replay input to recreate them.",
        Arc::new(
            serde_json::to_value(schemars::schema_for!(presentation::ResultArgs))
                .unwrap()
                .as_object()
                .unwrap()
                .clone(),
        ),
    ));
    tools.extend(repl::tools());
    tools.extend(convenience::tools());
    if mode == ToolSurfaceMode::Full {
        tools.extend(native_live::tools(ui_supported));
    }
    presentation::snapshot_summary::advertise(&mut tools);
    if mode == ToolSurfaceMode::Compact {
        tools.retain(|tool| COMPACT_SURFACE_TOOLS.contains(&tool.name.as_ref()));
        for tool in &mut tools {
            tool.description = Some(format!(
                "High-level {} route. Use the exact input schema; no automatic retry or goal proof.",
                tool.name
            )
            .into());
        }
    }
    tools
}

#[cfg(test)]
mod surface_tests {
    use super::*;

    #[test]
    fn compact_tool_surface_stays_within_40_kib_budget_and_hides_low_level_and_browser_tools() {
        let full = advertised_tools_for_surface(false, ToolSurfaceMode::Full);
        let compact = advertised_tools_for_surface(false, ToolSurfaceMode::Compact);
        let compact_ui = advertised_tools_for_surface(true, ToolSurfaceMode::Compact);

        assert_eq!(compact.len(), COMPACT_SURFACE_TOOLS.len());
        assert_eq!(compact.len(), compact_ui.len());
        assert!(full.len() > compact.len() + 20);

        let full_bytes = serde_json::to_vec(&full).unwrap().len();
        let compact_bytes = serde_json::to_vec(&compact).unwrap().len();
        assert!(
            compact_bytes <= 40 * 1024,
            "compact tools/list payload ({compact_bytes} B) exceeded 40 KiB budget (full={full_bytes} B)"
        );
        assert!(
            compact_bytes * 2 < full_bytes,
            "compact payload ({compact_bytes} B) should save >50% vs full ({full_bytes} B)"
        );

        let names: std::collections::BTreeSet<_> =
            compact.iter().map(|t| t.name.as_ref()).collect();
        for required in [
            "computer.targets",
            "computer.discover",
            "computer.bind_window",
            "computer.snapshot",
            "computer.click",
            "computer.type_text",
            "computer.press_key",
            "computer.press_hotkey",
            "computer.wait_for",
            "computer.batch",
            "computer.js",
        ] {
            assert!(names.contains(required), "compact missing {required}");
        }
        for omitted in [
            "computer.claim",
            "computer.release",
            "computer.resolve",
            "computer.act",
            "computer.act_checked",
            "computer.observe",
            "browser.session",
            "browser.snapshot",
            "browser.act",
        ] {
            assert!(!names.contains(omitted), "compact should hide {omitted}");
        }
    }

    #[test]
    fn advertised_descriptions_and_schemas_expose_cross_os_features_and_physical_key_vocabulary() {
        let full = advertised_tools_for_surface(false, ToolSurfaceMode::Full);
        let find = |name: &str| {
            full.iter()
                .find(|t| t.name.as_ref() == name)
                .unwrap_or_else(|| panic!("missing tool {name}"))
        };
        let hotkey = find("computer.hotkey");
        let hotkey_desc = hotkey.description.as_deref().unwrap_or("");
        assert!(!hotkey_desc.contains("authorized macOS desktop"));
        assert!(hotkey_desc.contains("Windows"));
        let focus_win_desc = find("computer.focus_window")
            .description
            .as_deref()
            .unwrap_or("");
        assert!(!focus_win_desc.contains("bound macOS visual window"));

        let click_desc = find("computer.click").description.as_deref().unwrap_or("");
        assert!(click_desc.contains("1..=3") && click_desc.contains("modifiers"));
        let scroll_desc = find("computer.scroll").description.as_deref().unwrap_or("");
        assert!(scroll_desc.contains("delta_x"));

        for key_tool in [
            "computer.press_key",
            "computer.press_hotkey",
            "computer.hotkey",
            "computer.batch",
        ] {
            let serialized = serde_json::to_string(find(key_tool)).unwrap();
            for token in ["backspace", "page_down", "f1..f20", "plus"] {
                assert!(
                    serialized.contains(token),
                    "{key_tool} missing key vocabulary token {token}"
                );
            }
        }
    }
}
