//! Advertised MCP tool assembly for the platform-neutral gateway.
use super::*;

pub(super) fn advertised_tools(ui_supported: bool) -> Vec<Tool> {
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
    tools.extend(native_live::tools(ui_supported));
    presentation::snapshot_summary::advertise(&mut tools);
    tools
}
