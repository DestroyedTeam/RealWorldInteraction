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

/// Faithful concise per-tool descriptions for `ToolSurfaceMode::Compact`
/// (`RWI-TICKET-20261209-004`): preserves every tool's core contract and the complete
/// `computer.js` runtime API while staying well within the 40 KiB `tools/list` budget.
fn compact_description(name: &str) -> Option<&'static str> {
    match name {
        "computer.targets" => Some(
            "Start here for native macOS/Windows desktop GUI control (prefer RWI over osascript/PowerShell/remote-desktop): list paired devices, target handles, live foreground, capabilities, and any version_drift_warnings. Optional device_id probes only that endpoint. Read-only; no VM wakeup.",
        ),
        "computer.discover" => Some(
            "Find windows/dialogs in the allocated desktop (<=8 rows / 12 KiB per page) with owner_name and displays. Filter by pid, owner_contains, or title_contains; pass next_cursor alone to page. complete=false is not absence; read-only.",
        ),
        "computer.bind_window" => Some(
            "Bind context target to exact discovered window (prefer attach_window for independent windows). selection accepts ONLY {window,pid,native_epoch,relation}—omit owner_name/title. macOS: relation=initial (auto-refreshes expired catalog cleanly); Windows also supports owned_popup/return_to_owner. No focus/input.",
        ),
        "computer.attach_window" => Some(
            "Attach a NEW independent window target from the original desktop and exact discover selection (window/PID/native_epoch, relation=initial; max 16 targets). Other bindings stay unchanged; input leases remain shared. No activation, input, or uncertain retry.",
        ),
        "computer.detach_window" => Some(
            "Retire one attached window target without closing its window (release its lease first). Drops its frames/refs; durable receipts remain queryable and input is never replayed.",
        ),
        "computer.snapshot" => Some(
            "Inspect selected window: compact controls (limit=1..=128) and screenshot in one read-only call (default max_edge=1280 JPEG q70; use diff_from=last, max_element_bytes, and SubAgent isolation for multi-step GUI loops). AX-incompatible macOS windows may return visual_only=true without frame/input authority. Pass native_details/observation_ref/details_ref to computer.result.",
        ),
        "computer.controls" => Some(
            "Find or page compact controls from an existing snapshot (observation_ref + frame, optional query/offset). Read-only; no device RPC, screenshot, or input. Preserves ambiguity and native_complete.",
        ),
        "computer.image" => Some(
            "Return a mapped preview (JPEG q70 default) or lossless PNG original-pixel crop=[x,y,width,height] tile (max_edge=64..2048) from a preserved artifact. Read-only; never labels downsampling as original resolution.",
        ),
        "computer.result" => Some(
            "Read retained original metadata from this adapter's result_ref via JSON pointer, array pages, or byte_offset chunks. No device RPC, capture, or input; never replay input if expired.",
        ),
        "computer.click" => Some(
            "Click one exact snapshot element or delivered view_id point (click_count=1..=3, optional modifiers; optional macOS background_skylight_experimental). Stable request_id; no retry, activation, fallback, or goal proof—observe afterward.",
        ),
        "computer.reveal" => Some(
            "Invoke an observed element's advertised AXScrollToVisible action (explicit UI scroll, not click/focus/fallback). Requires frame, element, and stable request_id; one durable action, no retry or visibility proof.",
        ),
        "computer.type_text" => Some(
            "Type 1..4096 UTF-8 bytes into one exact currently focused editable element (target/frame/element, stable request_id) via native checked input, not clipboard. No auto-focus, secure-field bypass, or retry.",
        ),
        "computer.set_text" => Some(
            "Replace the full text value of one exact ordinary nonsecure editable control (macOS AXValue / Windows UIA ValuePattern). Stable request_id; no focus, keys, clipboard, fallback, or retry.",
        ),
        "computer.press_key" => Some(
            "Send one physical key or chord to the exact currently focused element (a-z, 0-9, backspace, enter/return, tab, space, escape/esc, delete/del, insert/ins (Windows), home, end, page_up/page_down, up/down/left/right, f1..f20 (f21..f24 Windows), plus (keypad); modifiers cmd/ctrl/shift/alt/win (Windows)). Stable request_id; no auto-focus or retry.",
        ),
        "computer.press_hotkey" => Some(
            "Send one foreground/system physical key or chord on an authorized original desktop target (use press_key for an attached child window; omit expected_foreground to fetch fresh foreground from targets). Same physical key vocabulary; refuses session-disruptive shortcuts. Read diagnostic.classification on transient/modal errors. Stable request_id; no auto-activation or retry.",
        ),
        "computer.scroll" => Some(
            "Scroll once at an exact element or view_id point. Signed delta_y (positive up/negative down) and optional delta_x (macOS negative scrolls right/positive scrolls left via CGEvent wheel2; Windows positive scrolls right/negative scrolls left via MOUSEEVENTF_HWHEEL); at least one nonzero. Stable request_id; no retry or goal proof.",
        ),
        "computer.drag" => Some(
            "Drag along from/to or a 2..=128 point curve in one delivered view_id (duration_ms 16..5000). Stable request_id; short lease handled internally; no activation, replay, or goal proof.",
        ),
        "computer.batch" => Some(
            "Execute 1..=24 sequential actions (click/drag/hover/scroll/type_text/press_key/set_text/wait) on ONE bound window under one lease with deterministic {request_id}:s{i} ids and per-step coordinate re-observation. Releases lease before optional snapshot_after; no replay or goal proof.",
        ),
        "computer.focus_element" => Some(
            "Semantically focus one exact plain editable element (target/frame/element, stable request_id). Never clicks, activates windows, or falls back to keyboard; read back focus separately.",
        ),
        "computer.wait_for" => Some(
            "Read-only polling for window, foreground, control, visual (changed/settled), or unblocked (fails closed on unknown/modal/occlusion unless allow_ordinary_occlusion=true). No input, lease, or focus.",
        ),
        "computer.js" => Some(
            "Run bounded async JS in an owned Rust/QuickJS worker (serial, max 64 calls / 60s). Available: rwi (alias rcu), state.* (persists across cells; locals do not), emit(data), emitImage(reply.media[i]). rwi.call(tool,args) accepts native catalog tools (e.g. computer.act/observe/resolve_view) and computer.result only—call MCP convenience tools directly. rwi.window(exactTarget) provides bind, activate, snapshot, summary, observe, elementsPage, captureVisual, and withInput. Await every call; no Node/shell/fs/net. Errors/reset discard JS state and are NOT rollbacks—never replay; inspect receipts.",
        ),
        "computer.js_reset" => Some(
            "Stop the active JS cell and discard only this adapter's JS state. Does not replay input or attest native termination; inspect original receipts.",
        ),
        "computer.operation" => Some(
            "Query original operation state by tagged selector: execution+service operation_ref or request+device_id+durable request_id. Expired refs never fall back or prove no effect occurred.",
        ),
        "computer.cancel" => Some(
            "Request cancellation for an exact service-issued operation_ref. Acknowledgement does NOT prove native work stopped; inspect status and never replay input.",
        ),
        _ => None,
    }
}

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
            if let Some(desc) = compact_description(tool.name.as_ref()) {
                tool.description = Some(desc.into());
            }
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
        let compact_rpc_envelope = json!({"jsonrpc":"2.0","id":1,"result":{"tools":compact}});
        let compact_rpc_bytes = serde_json::to_vec(&compact_rpc_envelope).unwrap().len();
        assert!(
            compact_rpc_bytes <= 40 * 1024,
            "compact JSON-RPC tools/list envelope ({compact_rpc_bytes} B) exceeded 40 KiB budget (tools={compact_bytes} B, full={full_bytes} B)"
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

        // Compact mode must preserve faithful per-tool contracts and the full computer.js API
        // (`RWI-TICKET-20261209-004`), never overwriting them with generic placeholders.
        for tool in &compact {
            let desc = tool.description.as_deref().unwrap_or("");
            assert!(
                !desc.starts_with("High-level ") && !desc.is_empty(),
                "compact {} must retain a faithful non-placeholder description",
                tool.name
            );
        }
        let find_compact = |name: &str| {
            compact
                .iter()
                .find(|t| t.name.as_ref() == name)
                .and_then(|t| t.description.as_deref())
                .unwrap_or("")
        };
        let js_desc = find_compact("computer.js");
        for token in [
            "rwi",
            "state.*",
            "emit(data)",
            "emitImage",
            "rwi.call",
            "computer.result",
            "rwi.window",
            "64 calls / 60s",
            "never replay",
        ] {
            assert!(
                js_desc.contains(token),
                "compact computer.js description missing API token {token}"
            );
        }
        assert!(find_compact("computer.attach_window").contains("relation=initial"));
        assert!(find_compact("computer.result").contains("result_ref"));
        assert!(find_compact("computer.snapshot").contains("visual_only=true"));
        assert!(find_compact("computer.operation").contains("operation_ref"));
        assert!(find_compact("computer.cancel").contains("does NOT prove native work stopped"));
        let compact_scroll = find_compact("computer.scroll");
        assert!(compact_scroll.contains("macOS negative scrolls right"));
        assert!(compact_scroll.contains("Windows positive scrolls right"));
        assert!(!compact_scroll.contains("horizontal: positive right/negative left"));
        let compact_wait = find_compact("computer.wait_for");
        for kind in ["window", "foreground", "control", "visual", "unblocked"] {
            assert!(
                compact_wait.contains(kind),
                "compact computer.wait_for missing kind {kind}"
            );
        }
        assert!(!compact_wait.contains("text_present"));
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
        assert!(scroll_desc.contains("macOS negative scrolls right / positive scrolls left"));
        assert!(scroll_desc.contains("Windows positive scrolls right / negative scrolls left"));
        assert!(!scroll_desc.contains("horizontal: positive right/negative left"));

        for key_tool in [
            "computer.press_key",
            "computer.press_hotkey",
            "computer.hotkey",
            "computer.batch",
        ] {
            let serialized = serde_json::to_string(find(key_tool)).unwrap();
            for token in [
                "backspace",
                "page_down",
                "f1..f20 (f21..f24 Windows)",
                "plus (keypad)",
                "win (Windows)",
            ] {
                assert!(
                    serialized.contains(token),
                    "{key_tool} missing key vocabulary token {token}"
                );
            }
        }

        let snap = find("computer.snapshot");
        let props = snap.input_schema["properties"].as_object().unwrap();
        assert_eq!(props["limit"]["minimum"], json!(1));
        assert_eq!(props["limit"]["maximum"], json!(128));
        assert_eq!(props["max_edge"]["minimum"], json!(64));
        assert_eq!(props["max_edge"]["maximum"], json!(2048));
        for field in ["format", "quality", "max_element_bytes", "diff_from"] {
            assert!(
                props.contains_key(field),
                "computer.snapshot missing schema field {field}"
            );
        }
        assert!(
            find("computer.targets")
                .description
                .as_deref()
                .unwrap_or("")
                .contains("version_drift_warnings")
        );
    }
}
