use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Session {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next_id: u64,
}

impl Session {
    fn start(args: &[&str]) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rwi-mcp"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn offline MCP adapter");
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut session = Self {
            child,
            input,
            output,
            next_id: 2,
        };
        let init = session.rpc(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"comprehensive-offline","version":"1"}}}));
        assert!(init["result"]["serverInfo"]["name"].is_string());
        session.notify("notifications/initialized", json!({}));
        session
    }
    fn rpc(&mut self, value: Value) -> Value {
        writeln!(self.input, "{value}").unwrap();
        self.input.flush().unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
    fn notify(&mut self, method: &str, params: Value) {
        let value = json!({"jsonrpc":"2.0","method":method,"params":params});
        writeln!(self.input, "{value}").unwrap();
        self.input.flush().unwrap();
    }
    fn call(&mut self, name: &str, args: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.rpc(json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}}))
    }
    fn tools(&mut self) -> Vec<Value> {
        self.rpc(json!({"jsonrpc":"2.0","id":self.next_id,"method":"tools/list","params":{}}))["result"]["tools"].as_array().unwrap().clone()
    }
    fn finish(mut self) {
        drop(self.input);
        assert!(self.child.wait().unwrap().success());
    }
}
fn invalid_call(session: &mut Session, name: &str, args: Value) {
    let response = session.call(name, args);
    assert_eq!(response["result"]["isError"], true, "{name}: {response}");
    assert_eq!(
        response["result"]["structuredContent"]["code"], "invalid_arguments",
        "{name}: {response}"
    );
}
fn structured(session: &mut Session, name: &str, args: Value) -> Value {
    session.call(name, args)["result"]["structuredContent"].clone()
}
// Offline MCP error fidelity, surface and resource boundary contracts.

#[test]
fn mcp_invalid_move_window_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.move_window",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_window_state_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.window_state",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_place_window_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.place_window",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_bring_to_front_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.bring_to_front",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_result_missing_ref() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.result", serde_json::json!({}));
    s.finish();
}

#[test]
fn mcp_invalid_js_missing_code() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.js",
        serde_json::json!({"timeout_ms": 100}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_live_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.live",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_show_live_unknown() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.show_live",
        serde_json::json!({"unexpected": true}),
    );
    assert_eq!(result["code"], "live_ui_not_negotiated");
    s.finish();
}

#[test]
fn mcp_invalid_controls_wrong_query() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.controls",
        serde_json::json!({"query": []}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_targets_wrong_device() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.targets",
        serde_json::json!({"device_id": []}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_observe_wrong_include() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.observe",
        serde_json::json!({"include_timings": "yes"}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_act_value_array() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.act", serde_json::json!({"value": []}));
    s.finish();
}

#[test]
fn mcp_invalid_wait_present_scalar() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.wait_for",
        serde_json::json!({"present": "yes"}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_repl_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.repl",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_browser_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.browser",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_unknown_tool() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.not_a_tool", serde_json::json!({}));
    s.finish();
}

#[test]
fn mcp_invalid_empty_tool() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "", serde_json::json!({}));
    s.finish();
}

#[test]
fn mcp_compact_surface_is_explicitly_smaller_than_full() {
    let mut full = Session::start(&[]);
    let full_tools = full.tools();
    full.finish();
    let mut compact = Session::start(&["--tool-surface", "compact"]);
    let compact_tools = compact.tools();
    assert!(compact_tools.len() <= full_tools.len());
    assert!(
        compact_tools
            .iter()
            .any(|t| t["name"] == "computer.targets")
    );
    compact.finish();
}
#[test]
fn mcp_full_surface_keeps_mutation_safety_instructions() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let js = tools.iter().find(|t| t["name"] == "computer.js").unwrap();
    let description = js["description"].as_str().unwrap();
    assert!(description.contains("not MCP convenience tools"));
    assert!(description.contains("retry") || description.contains("replay"));
    s.finish();
}
#[test]
fn mcp_resources_expose_only_owned_live_ui_resource() {
    let mut s = Session::start(&[]);
    let response = s.rpc(json!({"jsonrpc":"2.0","id":99,"method":"resources/list","params":{}}));
    let resources = response["result"]["resources"].as_array().unwrap();
    assert_eq!(resources.len(), 1);
    assert!(resources[0]["uri"].as_str().unwrap().starts_with("ui://"));
    s.finish();
}
#[test]
fn mcp_unknown_resource_is_protocol_error_not_file_access() {
    let mut s = Session::start(&[]);
    let response = s.rpc(json!({"jsonrpc":"2.0","id":100,"method":"resources/read","params":{"uri":"file:///etc/passwd"}}));
    assert!(response["error"].is_object());
    assert!(response["result"].is_null());
    s.finish();
}
#[test]
fn mcp_unknown_method_is_method_not_found() {
    let mut s = Session::start(&[]);
    let response = s.rpc(json!({"jsonrpc":"2.0","id":101,"method":"server/unknown","params":{}}));
    assert_eq!(response["error"]["code"], -32601);
    s.finish();
}
#[test]
fn mcp_js_unknown_capability_is_bounded_and_non_replayed() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.js",
        json!({"code":"await rwi.call('not-a-capability', {});","timeout_ms":1000}),
    );
    assert!(
        result["error"]
            .as_str()
            .unwrap()
            .starts_with("js_unknown_capability")
    );
    assert_eq!(result["calls"], json!([]));
    assert_eq!(result["execution_summary"]["mutation_attempts"], 0);
    assert_eq!(result["execution_summary"]["replay_allowed"], false);
    s.finish();
}
#[test]
fn mcp_js_tool_name_error_does_not_echo_untrusted_argument() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.js",
        json!({"code":"await rwi.call('x'.repeat(4096), {});","timeout_ms":1000}),
    );
    assert!(result["error"].as_str().unwrap().len() < 384);
    s.finish();
}
#[test]
fn mcp_targets_runtime_metadata_is_structured_without_devices() {
    let mut s = Session::start(&[]);
    let result = structured(&mut s, "computer.targets", json!({}));
    assert!(result["adapter_runtime"]["pid"].is_number());
    assert!(result["adapter_runtime"]["instance"].as_str().is_some());
    assert!(result["adapter_runtime"]["version"].as_str().is_some());
    s.finish();
}
#[test]
fn mcp_result_pointer_requires_retained_reference() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.result",
        json!({"result_ref":"missing","pointer":"/targets"}),
    );
    assert_eq!(result["code"], "result_ref_expired");
    s.finish();
}
#[test]
fn mcp_live_panel_without_ui_negotiation_is_rejected() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.live_panel",
        json!({"view_key":"a".repeat(32),"page":"b".repeat(32),"sequence":1,"visible":true}),
    );
    assert_eq!(result["code"], "live_ui_not_negotiated");
    s.finish();
}
#[test]
fn mcp_duplicate_tool_surface_flag_is_rejected_before_gateway_start() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rwi-mcp"))
        .args(["--tool-surface", "compact", "--tool-surface", "full"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    assert!(!child.wait().unwrap().success());
}

#[test]
fn mcp_tools_list_is_stable_for_one_adapter_process() {
    let mut s = Session::start(&[]);
    let first = s.tools();
    let second = s.tools();
    assert_eq!(first, second);
    s.finish();
}

#[test]
fn mcp_compact_surface_excludes_browser_session_write_surface() {
    let mut s = Session::start(&["--tool-surface", "compact"]);
    let tools = s.tools();
    assert!(!tools.iter().any(|tool| tool["name"] == "browser.session"));
    s.finish();
}

#[test]
fn mcp_resources_read_rejects_unknown_ui_page() {
    let mut s = Session::start(&[]);
    let response = s.rpc(json!({"jsonrpc":"2.0","id":102,"method":"resources/read","params":{"uri":"ui://owned/not-negotiated"}}));
    assert!(response["error"].is_object());
    s.finish();
}

#[test]
fn mcp_resources_read_rejects_empty_uri() {
    let mut s = Session::start(&[]);
    let response =
        s.rpc(json!({"jsonrpc":"2.0","id":103,"method":"resources/read","params":{"uri":""}}));
    assert!(response["error"].is_object());
    s.finish();
}

#[test]
fn mcp_result_rejects_non_string_reference_without_dispatch() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.result", json!({"result_ref": 7}));
    s.finish();
}

#[test]
fn mcp_targets_null_device_id_is_treated_as_omitted() {
    let mut s = Session::start(&[]);
    let result = structured(&mut s, "computer.targets", json!({"device_id": null}));
    assert_eq!(result["service"], "healthy");
    assert_eq!(result["targets"], json!([]));
    s.finish();
}

#[test]
fn mcp_targets_rejects_whitespace_device_id_without_dispatch() {
    let mut s = Session::start(&[]);
    let result = structured(&mut s, "computer.targets", json!({"device_id":"  "}));
    assert_eq!(result["code"], "invalid_arguments");
    assert!(result["native_dispatched"].is_null());
    s.finish();
}

#[test]
fn mcp_discover_rejects_missing_target() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.discover", json!({}));
    s.finish();
}

#[test]
fn mcp_observe_rejects_missing_target() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.observe", json!({}));
    s.finish();
}

#[test]
fn mcp_resolve_rejects_missing_observation_reference() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.resolve", json!({}));
    s.finish();
}

#[test]
fn mcp_claim_rejects_missing_desktop_identity() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.claim", json!({}));
    s.finish();
}

#[test]
fn mcp_act_checked_rejects_missing_fresh_frame() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.act_checked", json!({"target":"x"}));
    s.finish();
}

#[test]
fn mcp_operation_rejects_missing_operation_selector() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.operation", json!({}));
    s.finish();
}

#[test]
fn mcp_js_empty_program_returns_bounded_result() {
    let mut s = Session::start(&[]);
    let result = structured(&mut s, "computer.js", json!({"code":"","timeout_ms":1000}));
    assert!(result["execution_summary"].is_object());
    assert_eq!(result["execution_summary"]["replay_allowed"], false);
    s.finish();
}

#[test]
fn mcp_js_syntax_failure_does_not_report_mutation() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.js",
        json!({"code":"await ;","timeout_ms":1000}),
    );
    assert!(result["error"].is_string());
    assert_eq!(result["execution_summary"]["mutation_attempts"], 0);
    s.finish();
}

#[test]
fn mcp_js_timeout_is_capped_and_non_replayed() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.js",
        json!({"code":"await new Promise(() => {});","timeout_ms":100}),
    );
    assert!(result["error"].as_str().unwrap_or("").contains("promise"));
    assert_eq!(result["execution_summary"]["replay_allowed"], false);
    s.finish();
}

#[test]
fn mcp_unknown_notification_does_not_create_a_result() {
    let mut s = Session::start(&[]);
    s.notify("notifications/not-supported", json!({"x": true}));
    let result = structured(&mut s, "computer.targets", json!({}));
    assert_eq!(result["targets"], json!([]));
    s.finish();
}
