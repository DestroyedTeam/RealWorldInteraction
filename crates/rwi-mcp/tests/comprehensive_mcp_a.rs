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
// Offline MCP malformed-request integration contracts.

#[test]
fn mcp_invalid_controls_scalar() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.controls",
        serde_json::json!({"target": 1}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_act_missing_target() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.act",
        serde_json::json!({"intent": "click"}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_checked_frame() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.act_checked",
        serde_json::json!({"target": "x", "frame": "not-frame"}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_recover_extra() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.recover_input",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_snapshot_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.snapshot",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_click_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.click",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_hover_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.hover",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_reveal_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.reveal",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_drag_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.drag",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_batch_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.batch",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_drag_between_unknown() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.drag_between",
        serde_json::json!({"unexpected": true}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_scroll_type() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.scroll",
        serde_json::json!({"delta": "bad"}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_type_text_scalar() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.type_text", serde_json::json!({"text": 1}));
    s.finish();
}

#[test]
fn mcp_invalid_press_key_scalar() {
    let mut s = Session::start(&[]);
    invalid_call(&mut s, "computer.press_key", serde_json::json!({"key": 1}));
    s.finish();
}

#[test]
fn mcp_invalid_hotkey_scalar() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.press_hotkey",
        serde_json::json!({"keys": "bad"}),
    );
    s.finish();
}

#[test]
fn mcp_invalid_wait_for_scalar() {
    let mut s = Session::start(&[]);
    invalid_call(
        &mut s,
        "computer.wait_for",
        serde_json::json!({"timeout_ms": "bad"}),
    );
    s.finish();
}

#[test]
fn mcp_targets_without_devices_is_healthy_and_empty() {
    let mut s = Session::start(&[]);
    let result = structured(&mut s, "computer.targets", json!({}));
    assert_eq!(result["service"], "healthy");
    assert_eq!(result["targets"], json!([]));
    assert_eq!(result["devices"], json!([]));
    assert_eq!(result["workflow_required"], false);
    s.finish();
}
#[test]
fn mcp_targets_rejects_invalid_selected_id_without_dispatch() {
    let mut s = Session::start(&[]);
    let result = structured(&mut s, "computer.targets", json!({"device_id":"bad id"}));
    assert_eq!(result["code"], "invalid_arguments");
    assert!(result["native_dispatched"].is_null());
    s.finish();
}
#[test]
fn mcp_targets_rejects_unknown_selected_id_without_dispatch() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.targets",
        json!({"device_id":"offline-device"}),
    );
    assert_eq!(result["code"], "device_unknown");
    assert!(result["native_dispatched"].is_null());
    s.finish();
}
#[test]
fn mcp_result_rejects_unknown_reference_without_data_leak() {
    let mut s = Session::start(&[]);
    let result = structured(
        &mut s,
        "computer.result",
        json!({"result_ref":"not-a-real-ref"}),
    );
    assert_eq!(result["code"], "result_ref_expired");
    assert!(result["value"].is_null());
    s.finish();
}
