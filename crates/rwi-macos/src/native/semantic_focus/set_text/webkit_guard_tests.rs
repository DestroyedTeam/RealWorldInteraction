use super::webkit_guard::{
    ParentWalkOps, RestoreElementTimeout, WEB_AREA_NODE_TIMEOUT_CAP_SECS, WebAreaEngine,
    check_unfocused_webkit_policy, classify_incomplete_parent_walk, classify_web_area_engine,
    detect_webkit_web_area_with_ops, is_known_non_webkit_browser_executable,
};
use super::*;
use std::collections::HashMap;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

struct MockNode {
    parent: Option<usize>,
    role: Option<String>,
    attrs: Option<Vec<String>>,
    pinned_window: bool,
}

struct MockWalkOps {
    nodes: HashMap<usize, MockNode>,
    element_attrs: Option<Vec<String>>,
    exec_path: Option<String>,
    clock: Instant,
    step_advance: Duration,
    element_timeout_history: Vec<f32>,
    element_attr_reads: usize,
}

impl MockWalkOps {
    fn new(
        nodes: HashMap<usize, MockNode>,
        element_attrs: Option<Vec<String>>,
        exec_path: Option<&str>,
    ) -> Self {
        Self {
            nodes,
            element_attrs,
            exec_path: exec_path.map(str::to_owned),
            clock: Instant::now(),
            step_advance: Duration::ZERO,
            element_timeout_history: Vec::new(),
            element_attr_reads: 0,
        }
    }
}

impl ParentWalkOps<usize> for MockWalkOps {
    fn now(&mut self) -> Instant {
        let current = self.clock;
        self.clock += self.step_advance;
        current
    }
    fn set_node_timeout(&mut self, node: &usize, secs: f32) {
        if *node == 0 {
            self.element_timeout_history.push(secs);
        }
    }
    fn set_element_timeout(&mut self, secs: f32) {
        self.element_timeout_history.push(secs);
    }
    fn next_same_pid_parent(&mut self, node: &usize) -> Option<usize> {
        self.nodes.get(node)?.parent
    }
    fn is_pinned_window(&self, node: &usize) -> bool {
        self.nodes.get(node).is_some_and(|n| n.pinned_window)
    }
    fn read_role(&mut self, node: &usize) -> Option<String> {
        self.nodes.get(node)?.role.clone()
    }
    fn read_attr_names(&mut self, node: &usize) -> Option<Vec<String>> {
        self.nodes.get(node)?.attrs.clone()
    }
    fn read_element_attr_names(&mut self) -> Option<Vec<String>> {
        self.element_attr_reads += 1;
        self.element_attrs.clone()
    }
    fn exec_path(&mut self) -> Option<String> {
        self.exec_path.clone()
    }
}

#[test]
fn webkit_unfocused_set_text_fails_closed_without_setter_while_focused_and_non_webkit_pass() {
    let focused_yes = FocusBooleanRead {
        native_status: 0,
        value: Some(true),
    };
    check_unfocused_webkit_policy(focused_yes, || {
        panic!("focused fast path must not invoke parent walk")
    })
    .unwrap();

    for read in [
        FocusBooleanRead {
            native_status: 0,
            value: Some(false),
        },
        FocusBooleanRead {
            native_status: 0,
            value: None,
        },
        FocusBooleanRead {
            native_status: -25204,
            value: None,
        },
    ] {
        let err = check_unfocused_webkit_policy(read, || {
            WebAreaEngine::WebKit("webkit_web_area_attributes")
        })
        .unwrap_err();
        assert_eq!(err.code, "webkit_set_text_requires_focus");
        assert!(err.next_step.contains("computer.focus_element"));
        let diag = err.diagnostic.expect("structured diagnostic required");
        assert_eq!(diag["native_setter_attempted"], false);
        assert_eq!(diag["native_setter_attempts"], 0);
        assert_eq!(diag["replay_allowed"], false);
        assert_eq!(diag["webkit_evidence"], "webkit_web_area_attributes");
    }

    let focused_no = FocusBooleanRead {
        native_status: 0,
        value: Some(false),
    };
    for engine in [
        WebAreaEngine::NotWebArea,
        WebAreaEngine::ChromiumBlink,
        WebAreaEngine::NonWebKitWebArea,
    ] {
        check_unfocused_webkit_policy(focused_no, || engine).unwrap();
    }

    let webkit_attrs = strings(&[
        "AXLoaded",
        "AXURL",
        "AXPreventKeyboardDOMEventDispatch",
        "AXCaretBrowsingEnabled",
        "AXLayoutCount",
        "AXPerformsOwnTextStitching",
    ]);
    let chromium_attrs = strings(&["AXLoaded", "AXURL", "ChromeAXNodeId", "AXDOMIdentifier"]);
    assert_eq!(
        classify_web_area_engine(
            Some(&webkit_attrs),
            None,
            Some("/tmp/opencode/venv/bin/python")
        ),
        WebAreaEngine::WebKit("webkit_web_area_attributes")
    );
    assert_eq!(
        classify_web_area_engine(Some(&chromium_attrs), None, None),
        WebAreaEngine::ChromiumBlink
    );
    assert_eq!(
        classify_web_area_engine(
            Some(&[]),
            None,
            Some("/Applications/Safari.app/Contents/MacOS/Safari")
        ),
        WebAreaEngine::WebKit("safari_or_webkit_executable")
    );
    assert_eq!(
        classify_web_area_engine(
            Some(&[]),
            None,
            Some("/Applications/Firefox.app/Contents/MacOS/firefox")
        ),
        WebAreaEngine::NonWebKitWebArea
    );
    assert_eq!(
        classify_web_area_engine(
            None,
            None,
            Some("/Applications/CustomHost.app/Contents/MacOS/CustomHost")
        ),
        WebAreaEngine::WebKit("unclassified_ax_web_area_fail_closed")
    );
}

#[test]
fn b1_incomplete_walk_unreadable_attrs_absent_parent_and_timeout_fail_closed() {
    // 1. B1 core regression: unreadable element_attrs (None) on Mail / Tauri / custom host
    //    MUST fail closed instead of falling through to NotWebArea.
    assert_eq!(
        classify_incomplete_parent_walk(None, Some("/Applications/Mail.app/Contents/MacOS/Mail")),
        WebAreaEngine::WebKit("incomplete_walk_unclassified_fail_closed")
    );
    assert_eq!(
        classify_incomplete_parent_walk(None, None),
        WebAreaEngine::WebKit("incomplete_walk_unclassified_fail_closed")
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            None,
            Some("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
        ),
        WebAreaEngine::NonWebKitWebArea
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            None,
            Some(
                "/Applications/Safari Technology Preview.app/Contents/MacOS/Safari Technology Preview"
            )
        ),
        WebAreaEngine::WebKit("incomplete_walk_safari_executable")
    );
    let generic_dom_attrs = strings(&["AXValue", "AXDOMIdentifier"]);
    let appkit_attrs = strings(&["AXRole", "AXValue", "AXFocused"]);
    let webkit_el_attrs = strings(&["AXValue", "AXPerformsOwnTextStitching", "AXDOMIdentifier"]);
    let chromium_attrs = strings(&["AXValue", "ChromeAXNodeId"]);
    assert_eq!(
        classify_incomplete_parent_walk(Some(&chromium_attrs), None),
        WebAreaEngine::ChromiumBlink
    );
    assert_eq!(
        classify_incomplete_parent_walk(Some(&webkit_el_attrs), Some("/usr/bin/custom-app")),
        WebAreaEngine::WebKit("incomplete_walk_webkit_element_attributes")
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            Some(&generic_dom_attrs),
            Some("/Applications/Mail.app/Contents/MacOS/Mail")
        ),
        WebAreaEngine::WebKit("incomplete_walk_web_dom_fail_closed")
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            Some(&generic_dom_attrs),
            Some("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
        ),
        WebAreaEngine::NonWebKitWebArea
    );
    assert_eq!(
        classify_incomplete_parent_walk(
            Some(&appkit_attrs),
            Some("/System/Applications/TextEdit.app/Contents/MacOS/TextEdit")
        ),
        WebAreaEngine::NotWebArea
    );

    // 2. B1 root cause B: missing AXParent / cross-PID break must NOT short-circuit to NotWebArea.
    let mut absent_parent_nodes = HashMap::new();
    absent_parent_nodes.insert(
        0,
        MockNode {
            parent: None,
            role: Some("AXTextField".into()),
            attrs: None,
            pinned_window: false,
        },
    );
    let mut ops_safari = MockWalkOps::new(
        absent_parent_nodes,
        None,
        Some("/Applications/Safari.app/Contents/MacOS/Safari"),
    );
    assert_eq!(
        detect_webkit_web_area_with_ops(0, &mut ops_safari),
        WebAreaEngine::WebKit("incomplete_walk_safari_executable")
    );
    assert_eq!(ops_safari.element_attr_reads, 1);
    assert_eq!(
        ops_safari.element_timeout_history.last().copied(),
        Some(WEB_AREA_NODE_TIMEOUT_CAP_SECS)
    );

    // 3. B1 root cause A: walk timeout MUST still attempt independent element_attrs read
    //    (not gated on expired walk deadline) and fail closed when unreadable on custom host.
    let mut slow_nodes = HashMap::new();
    slow_nodes.insert(
        0,
        MockNode {
            parent: Some(1),
            role: Some("AXTextField".into()),
            attrs: None,
            pinned_window: false,
        },
    );
    slow_nodes.insert(
        1,
        MockNode {
            parent: Some(2),
            role: Some("AXGroup".into()),
            attrs: None,
            pinned_window: false,
        },
    );
    let mut ops_timeout = MockWalkOps::new(
        slow_nodes,
        None,
        Some("/Applications/Mail.app/Contents/MacOS/Mail"),
    );
    // Advance 120ms per `now()` call so the 100ms walk budget expires immediately after hop 0.
    ops_timeout.step_advance = Duration::from_millis(120);
    assert_eq!(
        detect_webkit_web_area_with_ops(0, &mut ops_timeout),
        WebAreaEngine::WebKit("incomplete_walk_unclassified_fail_closed")
    );
    assert_eq!(ops_timeout.element_attr_reads, 1);
    assert_eq!(
        ops_timeout.element_timeout_history.last().copied(),
        Some(WEB_AREA_NODE_TIMEOUT_CAP_SECS)
    );
}

#[test]
fn c1_web_dialog_does_not_truncate_web_area_pinned_window_stops_and_raii_restores_timeout() {
    // 1. HTML <dialog> / ARIA popover / sheet roles inside a WebKit AXWebArea must NOT
    //    truncate the ancestor walk before reaching AXWebArea.
    for interior_role in ["AXDialog", "AXPopover", "AXSheet"] {
        let mut nodes = HashMap::new();
        nodes.insert(
            0,
            MockNode {
                parent: Some(1),
                role: Some("AXTextField".into()),
                attrs: None,
                pinned_window: false,
            },
        );
        nodes.insert(
            1,
            MockNode {
                parent: Some(2),
                role: Some(interior_role.into()),
                attrs: None,
                pinned_window: false,
            },
        );
        nodes.insert(
            2,
            MockNode {
                parent: Some(3),
                role: Some("AXWebArea".into()),
                attrs: Some(strings(&["AXPreventKeyboardDOMEventDispatch"])),
                pinned_window: false,
            },
        );
        let mut ops = MockWalkOps::new(
            nodes,
            None,
            Some("/Applications/Notes.app/Contents/MacOS/Notes"),
        );
        assert_eq!(
            detect_webkit_web_area_with_ops(0, &mut ops),
            WebAreaEngine::WebKit("webkit_web_area_attributes"),
            "{interior_role} must not truncate walk before AXWebArea"
        );
        assert_eq!(
            ops.element_timeout_history.last().copied(),
            Some(WEB_AREA_NODE_TIMEOUT_CAP_SECS)
        );
    }

    // 2. Exact pinned window match (even if AXSheet) cleanly terminates as NotWebArea
    //    AND restores target element timeout.
    let mut sheet_win_nodes = HashMap::new();
    sheet_win_nodes.insert(
        0,
        MockNode {
            parent: Some(1),
            role: Some("AXTextField".into()),
            attrs: None,
            pinned_window: false,
        },
    );
    sheet_win_nodes.insert(
        1,
        MockNode {
            parent: Some(2),
            role: Some("AXSheet".into()),
            attrs: None,
            pinned_window: true,
        },
    );
    let mut ops_pinned = MockWalkOps::new(
        sheet_win_nodes,
        None,
        Some("/System/Applications/TextEdit.app/Contents/MacOS/TextEdit"),
    );
    assert_eq!(
        detect_webkit_web_area_with_ops(0, &mut ops_pinned),
        WebAreaEngine::NotWebArea
    );
    assert_eq!(
        ops_pinned.element_timeout_history.last().copied(),
        Some(WEB_AREA_NODE_TIMEOUT_CAP_SECS)
    );

    // 3. Early return on AXWebArea with unreadable web_area_attrs (previously leaked shrunk timeout)
    //    restores target element timeout to 0.05s via independent read + exit restore.
    let mut web_nodes = HashMap::new();
    web_nodes.insert(
        0,
        MockNode {
            parent: Some(1),
            role: Some("AXTextField".into()),
            attrs: None,
            pinned_window: false,
        },
    );
    web_nodes.insert(
        1,
        MockNode {
            parent: None,
            role: Some("AXWebArea".into()),
            attrs: None,
            pinned_window: false,
        },
    );
    let mut ops_early = MockWalkOps::new(
        web_nodes,
        Some(strings(&["AXValue", "AXPerformsOwnTextStitching"])),
        Some("/Applications/Mail.app/Contents/MacOS/Mail"),
    );
    // Advance 99ms so hop 0 shrinks node 0 timeout to ~0.001s before hitting AXWebArea.
    ops_early.step_advance = Duration::from_millis(49);
    assert_eq!(
        detect_webkit_web_area_with_ops(0, &mut ops_early),
        WebAreaEngine::WebKit("webkit_element_attributes")
    );
    assert_eq!(
        ops_early.element_timeout_history.last().copied(),
        Some(WEB_AREA_NODE_TIMEOUT_CAP_SECS)
    );

    // 4. Direct RAII Drop guard check across normal return and early return.
    let restored = std::cell::Cell::new(0.001_f32);
    {
        let _guard = RestoreElementTimeout::new(WEB_AREA_NODE_TIMEOUT_CAP_SECS, |secs| {
            restored.set(secs);
        });
        assert_eq!(restored.get(), 0.001_f32);
    }
    assert_eq!(restored.get(), WEB_AREA_NODE_TIMEOUT_CAP_SECS);
}

#[test]
fn p3_013_nested_electron_and_cef_helper_bundles_match_outer_contents_frameworks() {
    struct TempDir(std::path::PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let base = std::env::temp_dir().join(format!(
        "rwi-p3-013-nested-helper-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _guard = TempDir(base.clone());

    for (app_name, framework_name) in [
        ("ElectronDemo.app", "Electron Framework.framework"),
        ("CefDemo.app", "Chromium Embedded Framework.framework"),
    ] {
        let outer_fw = base.join(app_name).join("Contents").join("Frameworks");
        std::fs::create_dir_all(outer_fw.join(framework_name)).unwrap();
        let helper_bin = outer_fw
            .join("Demo Helper.app")
            .join("Contents")
            .join("MacOS")
            .join("Demo Helper");
        std::fs::create_dir_all(helper_bin.parent().unwrap()).unwrap();
        assert!(
            is_known_non_webkit_browser_executable(helper_bin.to_str().unwrap()),
            "nested helper under {app_name} must detect outer {framework_name}"
        );
    }

    // Negative control: nested helper without Electron/CEF framework stays false.
    let plain_helper = base
        .join("NativeApp.app")
        .join("Contents")
        .join("Frameworks")
        .join("Native Helper.app")
        .join("Contents")
        .join("MacOS")
        .join("Native Helper");
    std::fs::create_dir_all(plain_helper.parent().unwrap()).unwrap();
    assert!(!is_known_non_webkit_browser_executable(
        plain_helper.to_str().unwrap()
    ));
}
