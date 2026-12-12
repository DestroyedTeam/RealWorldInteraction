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
    fn tools(&mut self) -> Vec<Value> {
        self.rpc(json!({"jsonrpc":"2.0","id":self.next_id,"method":"tools/list","params":{}}))["result"]["tools"].as_array().unwrap().clone()
    }
    fn finish(mut self) {
        drop(self.input);
        assert!(self.child.wait().unwrap().success());
    }
}
// Offline MCP catalog/schema contracts.

#[test]
fn mcp_catalog_targets_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.targets")
        .unwrap_or_else(|| panic!("missing computer.targets"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_observe_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.observe")
        .unwrap_or_else(|| panic!("missing computer.observe"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_controls_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.controls")
        .unwrap_or_else(|| panic!("missing computer.controls"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_act_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.act")
        .unwrap_or_else(|| panic!("missing computer.act"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_act_checked_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.act_checked")
        .unwrap_or_else(|| panic!("missing computer.act_checked"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_recover_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.recover_input")
        .unwrap_or_else(|| panic!("missing computer.recover_input"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_snapshot_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.snapshot")
        .unwrap_or_else(|| panic!("missing computer.snapshot"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_click_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.click")
        .unwrap_or_else(|| panic!("missing computer.click"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_hover_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.hover")
        .unwrap_or_else(|| panic!("missing computer.hover"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_reveal_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.reveal")
        .unwrap_or_else(|| panic!("missing computer.reveal"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_drag_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.drag")
        .unwrap_or_else(|| panic!("missing computer.drag"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_batch_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.batch")
        .unwrap_or_else(|| panic!("missing computer.batch"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_drag_between_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.drag_between")
        .unwrap_or_else(|| panic!("missing computer.drag_between"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_scroll_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.scroll")
        .unwrap_or_else(|| panic!("missing computer.scroll"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_type_text_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.type_text")
        .unwrap_or_else(|| panic!("missing computer.type_text"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_press_key_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.press_key")
        .unwrap_or_else(|| panic!("missing computer.press_key"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_hotkey_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.press_hotkey")
        .unwrap_or_else(|| panic!("missing computer.press_hotkey"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_wait_for_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.wait_for")
        .unwrap_or_else(|| panic!("missing computer.wait_for"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_move_window_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.move_window")
        .unwrap_or_else(|| panic!("missing computer.move_window"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_window_state_schema() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let tool = tools
        .iter()
        .find(|t| t["name"] == "computer.window_state")
        .unwrap_or_else(|| panic!("missing computer.window_state"));
    assert_eq!(tool["inputSchema"]["type"], "object");
    assert!(tool["title"].is_null() || tool["title"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(tool["description"].as_str().is_some_and(|v| !v.is_empty()));
    s.finish();
}

#[test]
fn mcp_catalog_has_unique_names_and_object_schemas() {
    let mut s = Session::start(&[]);
    let tools = s.tools();
    let mut names = std::collections::BTreeSet::new();
    for tool in &tools {
        assert!(names.insert(tool["name"].as_str().unwrap().to_owned()));
        assert_eq!(tool["inputSchema"]["type"], "object");
    }
    assert!(tools.len() >= 40);
    s.finish();
}
