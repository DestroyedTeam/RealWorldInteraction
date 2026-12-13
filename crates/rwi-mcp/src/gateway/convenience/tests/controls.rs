use super::*;

#[test]
fn duplicate_control_description_is_removed_but_distinct_labels_survive() {
    let rows = vec![
        json!({"id":"close","name":"Close","description":"Close","point":[12.5,6.0],"actions":["AXPress"]}),
        json!({"id":"close-window","name":"Close","description":"Close window","point":[20.0,8.0],"actions":["AXPress"]}),
        json!({"id":"x-close","name":"","description":"X Close","point":[80.0,9.0],"actions":["AXPress"]}),
    ];
    let (out, total) = compact_controls(&rows, 3);
    assert_eq!(total, 3);
    assert_eq!(out[0]["name"], "Close");
    assert_eq!(out[0]["point"], json!([12.5, 6.0]));
    assert!(out[0].get("description").is_none());
    assert_eq!(out[0]["actions"], json!(["AXPress"]));
    assert_eq!(out[1]["description"], "Close window");
    assert_eq!(out[1]["point"], json!([20.0, 8.0]));
    assert_eq!(out[2]["name"], "X Close");
    assert_eq!(out[2]["point"], json!([80.0, 9.0]));
    assert!(out[2].get("description").is_none());
}

#[test]
fn compact_controls_preserve_only_true_children_truncation() {
    let rows = vec![
        json!({"id":"truncated","role":"AXGroup","actions":["AXPress"],"children_truncated":true}),
        json!({"id":"complete","role":"AXGroup","actions":["AXPress"],"children_truncated":false}),
        json!({"id":"unknown","role":"AXGroup","actions":["AXPress"]}),
    ];
    let (out, total) = compact_controls(&rows, 3);
    assert_eq!(total, 3);
    assert_eq!(out[0]["children_truncated"], true);
    assert!(out[1].get("children_truncated").is_none());
    assert!(out[2].get("children_truncated").is_none());
}

#[test]
fn oversized_control_cannot_return_a_non_advancing_cursor() {
    let rows = vec![json!({"id":"x".repeat(13000),"actions":["AXPress"]})];
    let a = ControlsArgs {
        observation_ref: "o".into(),
        frame: "f".into(),
        query: String::new(),
        offset: 0,
        limit: 1,
    };
    let result = control_page(&rows, &a);
    assert!(result.is_error);
    assert_eq!(result.data["code"], "control_display_budget");
}
#[test]
fn control_query_pages_all_matches_without_auto_selection() {
    let rows = vec![
        json!({"id":"a","description":"Undo","actions":["AXPress"]}),
        json!({"id":"b","name":"UNDO","actions":["AXPress"]}),
        json!({"id":"c","name":"Redo","actions":["AXPress"]}),
    ];
    let mut a = ControlsArgs {
        observation_ref: "o".into(),
        frame: "f".into(),
        query: "undo".into(),
        offset: 0,
        limit: 1,
    };
    let first = control_page(&rows, &a);
    assert_eq!(first.data["matches"], 2);
    assert_eq!(first.data["next_offset"], 1);
    assert_eq!(first.data["elements"][0]["id"], "a");
    a.offset = 1;
    let second = control_page(&rows, &a);
    assert!(second.data["next_offset"].is_null());
    assert_eq!(second.data["elements"][0]["id"], "b");
    a.query = "missing".into();
    a.offset = 0;
    assert_eq!(control_page(&rows, &a).data["matches"], 0);
}
#[test]
fn retained_controls_require_matching_original_frame_and_source() {
    let mut cache = presentation::Presentation::default();
    let data = json!({"frame":"f","scene":{"elements":[{"id":"e"}]}});
    let reference = cache.retain("computer.observe", data.clone()).unwrap();
    assert_eq!(cache.observation_rows(&reference, "f").unwrap().len(), 1);
    assert_eq!(
        cache
            .observation_rows(&reference, "other")
            .unwrap_err()
            .data["code"],
        "observation_frame_mismatch"
    );
    let foreign = cache.retain("computer.targets", data).unwrap();
    assert!(cache.observation_rows(&foreign, "f").is_err());
    assert!(cache.observation_rows("unknown", "f").is_err());
}
#[test]
fn explicit_control_pages_preserve_original_order_offsets_and_metadata() {
    let rows = vec![
        json!({"id":"row","name":"","role":"AXRow","actions":["AXShowDefaultUI"],"visible":false}),
        json!({"id":"close","name":"","role":"AXButton","actions":["AXPress"],"point":[17,19]}),
    ];
    let args = |offset| ControlsArgs {
        observation_ref: "observation".into(),
        frame: "frame".into(),
        query: "".into(),
        offset,
        limit: 1,
    };
    let first = control_page(&rows, &args(0));
    let second = control_page(&rows, &args(1));
    assert_eq!(first.data["elements"][0]["id"], "row");
    assert_eq!(first.data["next_offset"], 1);
    assert_eq!(second.data["elements"][0]["id"], "close");
    assert_eq!(second.data["elements"][0]["point"], json!([17, 19]));
    assert!(second.data["next_offset"].is_null());
    assert_eq!(first.data["matches"], 2);
    assert_eq!(first.data["input_sent"], false);
}
#[test]
fn compact_controls_are_bounded_and_keep_windows_controls() {
    let rows = vec![json!({"id":"win","control_type":50000,"name":"a".repeat(20000)}); 512];
    let (v, n) = compact_controls(&rows, 128);
    assert_eq!(n, 512);
    assert!(v.len() < 128);
    assert!(serde_json::to_vec(&v).unwrap().len() < 13 * 1024);
    assert_eq!(v[0]["display_truncated"], true);
    assert_eq!(v[0]["id"], "win");
}

pub(super) fn native_plain_observation_fixture(status: i32, settable: Value) -> Value {
    json!({"frame":"plain-frame","scene":{"assurance":"native-attested",
        "binding":{"scope":{"pid":101,"window":"cgwindow:11"}},
        "elements":[{"id":"plain","name":"Window A text","role":"AXTextField",
            "actions":[],"point":[11.5,20.25],"enabled":false,"visible":null,"occluded":null}]},
        "adapter_status":{"adapter":"rust-macos-native","observation_consistency":{
            "ax_coverage_after":{"editable_focus_availability":{
                "api":"AXUIElementIsAttributeSettable","attribute":"AXFocused",
                "scope":"returned_classified_plain_text_roles_only","probe_limit":4,
                "attempted":1,"budget_omitted":0,"absence_proven":false,"input_authority":false,
                "missing_entry":"unknown_or_not_probed; never false",
                "elements":[{"element":"plain","state":if status==0{"read"}else{"unknown"},
                    "native_status":status,"settable":settable}]}}}}})
}

#[test]
fn native_plain_display_candidate_without_actions_is_visible_in_both_projections() {
    let observation = native_plain_observation_fixture(0, json!(true));
    let original = observation.clone();
    let rows = observation["scene"]["elements"].as_array().unwrap();
    let candidates = native_plain_display_candidates(&observation);
    let (snapshot, total) = compact_controls_with_candidates(rows, 64, &candidates);
    let args = ControlsArgs {
        observation_ref: "original-ref".into(),
        frame: "plain-frame".into(),
        query: "Window A text".into(),
        offset: 0,
        limit: 64,
    };
    let controls = control_page_with_candidates(rows, &args, &candidates);
    assert_eq!(total, 1);
    assert_eq!(
        snapshot,
        controls.data["elements"].as_array().unwrap().clone()
    );
    assert_eq!(snapshot[0]["id"], "plain");
    assert_eq!(snapshot[0]["point"], json!([11.5, 20.25]));
    assert_eq!(snapshot[0]["enabled"], false);
    assert_eq!(snapshot[0]["actions"], json!([]));
    assert_eq!(snapshot[0]["display_candidate"]["input_authority"], false);
    assert!(snapshot[0].get("keyboard_focus").is_none());
    assert_eq!(controls.data["frame_refreshed"], false);
    assert_eq!(controls.data["input_sent"], false);
    assert_eq!(observation, original);
}

#[test]
fn native_plain_display_candidate_false_and_error_never_grant_input() {
    for (status, settable) in [(0, json!(false)), (-25204, Value::Null)] {
        let observation = native_plain_observation_fixture(status, settable.clone());
        let before = observation.clone();
        let candidates = native_plain_display_candidates(&observation);
        assert_eq!(candidates.iter().collect::<Vec<_>>(), vec!["plain"]);
        let (rows, _) = compact_controls_with_candidates(
            observation["scene"]["elements"].as_array().unwrap(),
            64,
            &candidates,
        );
        assert_eq!(rows[0]["display_candidate"]["input_authority"], false);
        for absent in [
            "available",
            "mutation_ready",
            "keyboard_focus",
            "goal_verified",
        ] {
            assert!(rows[0].get(absent).is_none());
        }
        let sidecar = &observation["adapter_status"]["observation_consistency"]["ax_coverage_after"]
            ["editable_focus_availability"];
        assert_eq!(sidecar["elements"][0]["native_status"], status);
        assert_eq!(sidecar["elements"][0]["settable"], settable);
        assert_eq!(observation, before);
    }
}

#[test]
fn known_empty_ax_value_compact_snapshot_and_control_pages_keep_empty() {
    let rows = vec![
        json!({"id":"empty","name":"Plain empty","role":"AXTextField","value":"","actions":["AXConfirm"],"point":[1,2]}),
        json!({"id":"unknown","name":"Plain unknown","role":"AXTextField","actions":["AXConfirm"],"point":[3,4]}),
        json!({"id":"null","name":"Future null","role":"AXTextField","value":null,"actions":["AXConfirm"],"point":[5,6]}),
    ];
    let original = rows.clone();
    let (snapshot, total) = compact_controls(&rows, 64);
    assert_eq!(total, 3);
    assert_eq!(snapshot[0].get("value").and_then(Value::as_str), Some(""));
    assert!(snapshot[1].get("value").is_none());
    assert!(snapshot[2].get("value").is_none());
    let args = ControlsArgs {
        observation_ref: "original".into(),
        frame: "frame".into(),
        query: String::new(),
        offset: 0,
        limit: 64,
    };
    let page = control_page(&rows, &args);
    assert_eq!(page.data["elements"], json!(snapshot));
    assert_eq!(page.data["input_sent"], false);
    assert_eq!(page.data["frame_refreshed"], false);
    assert_eq!(rows, original);
}

#[test]
fn known_empty_ax_value_same_snapshot_detail_pointer_is_one_read_not_empty_inference() {
    let snapshot = json!({"frame":"same-frame","elements":[
        {"id":"empty","name":"Plain empty","value":""},
        {"id":"unknown","name":"Plain unknown"},
        {"id":"null","name":"Future null","value":null}
    ]});
    let mut cache = presentation::Presentation::default();
    let details_ref = cache.retain("computer.snapshot", snapshot.clone()).unwrap();
    let args = |pointer: &str| presentation::ResultArgs {
        result_ref: details_ref.clone(),
        pointer: pointer.into(),
        offset: 0,
        limit: 16,
        byte_offset: None,
    };
    let empty = cache.read(args("/elements/0"));
    assert!(!empty.is_error);
    assert_eq!(empty.data["value"], snapshot["elements"][0]);
    assert_eq!(
        empty.data["value"].get("value").and_then(Value::as_str),
        Some("")
    );
    assert_eq!(empty.data["native_dispatched"], false);
    assert_eq!(cache.read(args("/elements/0/value")).data["value"], "");
    assert_eq!(
        cache.read(args("/elements/1/value")).data["code"],
        "result_pointer_unknown"
    );
    let null = cache.read(args("/elements/2/value"));
    assert!(!null.is_error);
    assert!(null.data["value"].is_null());
    assert_eq!(snapshot["frame"], "same-frame");
}

#[test]
fn windows_uia_controls_survive_snapshot_and_controls_query_without_scroll_noise() {
    let mut rows = vec![
        // Classic Win32 #32770 Run Edit box: no `actions` array and no `control_type` field on raw scene element.
        json!({"id":"run-open","name":"Open:","role":"UIAEdit","value":"cmd.exe","point":[423.5,1914.0],"enabled":true,"visible":true,"occluded":false}),
        // Passive WinUI 3 ScrollViewer decorative nodes that only expose UIAScrollIntoView.
        json!({"id":"img-noise","name":"","role":"UIAImage","actions":["UIAScrollIntoView"],"point":[72.0,322.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"txt-noise","name":"No impact","role":"UIAText","actions":["UIAScrollIntoView"],"point":[1645.0,390.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"pane-noise","name":"ContentsView","role":"UIAPane","actions":["UIAScrollIntoView"],"point":[2048.0,1066.0],"enabled":true,"visible":true,"occluded":false}),
        // Clickable custom widget exposing a primary UIA action must still qualify.
        json!({"id":"custom-click","name":"Custom Tile","role":"UIACustom","actions":["UIAInvoke","UIAScrollIntoView"],"point":[500.0,600.0],"enabled":true,"visible":true,"occluded":false}),
        // Win11 Settings Startup toggle button exposing UIAToggle + UIAScrollIntoView.
        json!({"id":"feishu-toggle","name":"Feishu Launcher","role":"UIAButton","actions":["UIAToggle","UIAScrollIntoView"],"selected":true,"value":"on","point":[3188.5,663.0],"enabled":true,"visible":true,"occluded":false}),
        // Win11 Settings navigation item exposing UIASelect.
        json!({"id":"nav-apps","name":"Apps","role":"UIAListItem","actions":["UIASelect","UIAScrollIntoView"],"selected":false,"point":[312.0,722.0],"enabled":true,"visible":true,"occluded":false}),
    ];
    // Simulate 80 decorative UIAImage/UIAText nodes before the interactive toggle.
    for i in 0..80 {
        rows.insert(
            1,
            json!({"id":format!("scroll-only-{i}"),"name":"","role":"UIAImage","actions":["UIAScrollIntoView"],"point":[72.0,400.0],"enabled":true,"visible":true,"occluded":false}),
        );
    }

    let (snapshot, total) = compact_controls(&rows, 64);
    assert_eq!(total, 4);
    let ids: Vec<_> = snapshot.iter().filter_map(|e| e["id"].as_str()).collect();
    assert_eq!(
        ids,
        vec!["run-open", "custom-click", "feishu-toggle", "nav-apps"]
    );
    // Primary UIA actions AND UIAScrollIntoView are retained on qualified Windows controls.
    assert_eq!(
        snapshot[2]["actions"],
        json!(["UIAToggle", "UIAScrollIntoView"])
    );
    assert_eq!(snapshot[2]["value"], "on");
    assert_eq!(snapshot[2]["selected"], true);

    let page = control_page(
        &rows,
        &ControlsArgs {
            observation_ref: "obs".into(),
            frame: "frame".into(),
            query: "feishu".into(),
            offset: 0,
            limit: 16,
        },
    );
    assert!(!page.is_error);
    assert_eq!(page.data["matches"], 1);
    assert_eq!(page.data["elements"][0]["id"], "feishu-toggle");
    assert_eq!(
        page.data["elements"][0]["actions"],
        json!(["UIAToggle", "UIAScrollIntoView"])
    );
}

#[test]
fn ax_interactive_role_admits_actionless_swiftui_link_while_excluding_passive_and_unprobed_text_roles()
 {
    let rows = vec![
        // SwiftUI inline Text link: no AXActions and often AXEnabled=false.
        json!({"id":"swiftui-link","name":"Open Docs","role":"AXLink","actions":[],"enabled":false,"point":[40.0,20.0],"visible":true,"occluded":false}),
        // Actionless AXTab / AXCheckBox still qualify.
        json!({"id":"tab-general","name":"General","role":"AXTab","actions":[],"enabled":true,"point":[80.0,20.0],"visible":true,"occluded":false}),
        // Passive roles must NOT qualify without actions.
        json!({"id":"label-1","name":"Heading","role":"AXStaticText","actions":[],"enabled":true,"point":[40.0,50.0],"visible":true,"occluded":false}),
        json!({"id":"group-1","name":"Container","role":"AXGroup","actions":[],"enabled":true,"point":[40.0,80.0],"visible":true,"occluded":false}),
        json!({"id":"img-1","name":"Banner","role":"AXImage","actions":[],"enabled":true,"point":[40.0,110.0],"visible":true,"occluded":false}),
        // Unprobed AXTextField must stay excluded unless admitted via native_plain_display_candidates.
        json!({"id":"secret-field","name":"Password","role":"AXTextField","actions":[],"enabled":true,"point":[40.0,140.0],"visible":true,"occluded":false}),
    ];
    let (snapshot, total) = compact_controls(&rows, 64);
    assert_eq!(total, 2);
    let ids: Vec<_> = snapshot.iter().filter_map(|e| e["id"].as_str()).collect();
    assert_eq!(ids, vec!["swiftui-link", "tab-general"]);
}

#[test]
fn expanded_preserves_false_and_true_while_focused_is_sparse_and_diffable() {
    let rows = vec![
        json!({"id":"disc-1","name":"Details","role":"AXDisclosureTriangle","actions":["AXPress"],"expanded":false,"focused":false,"point":[20.0,20.0],"visible":true,"occluded":false}),
        json!({"id":"popup-1","name":"Format","role":"AXPopUpButton","actions":["AXPress"],"expanded":true,"focused":true,"point":[60.0,20.0],"visible":true,"occluded":false}),
        json!({"id":"btn-1","name":"Save","role":"AXButton","actions":["AXPress"],"point":[100.0,20.0],"visible":true,"occluded":false}),
    ];
    let (compact, total) = compact_controls(&rows, 64);
    assert_eq!(total, 3);
    assert_eq!(compact[0]["expanded"], json!(false));
    assert!(compact[0].get("focused").is_none());
    assert_eq!(compact[1]["expanded"], json!(true));
    assert_eq!(compact[1]["focused"], json!(true));
    assert!(compact[2].get("expanded").is_none());
    assert!(compact[2].get("focused").is_none());
}

#[test]
fn uia_scroll_is_retained_on_qualified_controls_without_admitting_decorative_noise() {
    let rows = vec![
        // Decorative nodes & non-scrollable UIAPane must NOT crowd the 12 KiB budget.
        json!({"id":"img-scroll","name":"","role":"UIAImage","actions":["UIAScroll"],"point":[50.0,50.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"txt-scroll","name":"Paragraph","role":"UIAText","actions":["UIAScroll","UIAScrollIntoView"],"point":[60.0,60.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"group-scroll","name":"Wrapper","role":"UIAGroup","actions":["UIAScroll"],"point":[65.0,65.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"pane-nonscroll","name":"Static Pane","role":"UIAPane","actions":["UIAScrollIntoView"],"point":[70.0,70.0],"enabled":true,"visible":true,"occluded":false}),
        // Qualified scrollable UIAPane (WinUI3/Settings/Explorer ScrollViewer with IUIAutomationScrollPattern).
        json!({"id":"pane-scroll","name":"Scrollable Pane","role":"UIAPane","actions":["UIAScroll"],"point":[75.0,75.0],"enabled":true,"visible":true,"occluded":false}),
        // Qualified UIADocument (Chromium/Edge/Electron/WebView2) retains UIAScroll.
        json!({"id":"edge-doc","name":"Web Page","role":"UIADocument","actions":["UIAScroll"],"point":[400.0,300.0],"enabled":true,"visible":false,"occluded":true}),
        // Qualified custom widget with primary action retains both primary action and UIAScroll.
        json!({"id":"custom-list","name":"Feed","role":"UIACustom","actions":["UIAInvoke","UIAScroll","UIAScrollIntoView"],"point":[400.0,500.0],"enabled":true,"visible":true,"occluded":false}),
    ];
    let (snapshot, total) = compact_controls(&rows, 64);
    assert_eq!(total, 3);
    let ids: Vec<_> = snapshot.iter().filter_map(|e| e["id"].as_str()).collect();
    assert_eq!(ids, vec!["pane-scroll", "edge-doc", "custom-list"]);
    assert_eq!(snapshot[0]["actions"], json!(["UIAScroll"]));
    assert_eq!(snapshot[1]["actions"], json!(["UIAScroll"]));
    assert_eq!(
        snapshot[2]["actions"],
        json!(["UIAInvoke", "UIAScroll", "UIAScrollIntoView"])
    );
    let page = control_page(
        &rows,
        &ControlsArgs {
            observation_ref: "obs".into(),
            frame: "frame".into(),
            query: "web".into(),
            offset: 0,
            limit: 16,
        },
    );
    assert!(!page.is_error);
    assert_eq!(page.data["matches"], 1);
    assert_eq!(page.data["elements"][0]["actions"], json!(["UIAScroll"]));
}

#[test]
fn uia_scrollable_containers_qualify_with_uia_scroll_without_breaking_12_kib_budget() {
    let mut rows = vec![
        // Real Windows scroll containers without `control_type` field (production Element shape),
        // including occluded / unnamed Explorer & WinUI3/WPF lists, grids, trees, and tables.
        json!({"id":"explorer-list","name":"Items View","role":"UIAList","actions":["UIAScroll"],"point":[400.0,300.0],"enabled":true,"visible":false,"occluded":true}),
        json!({"id":"explorer-grid","name":"","role":"UIADataGrid","actions":["UIAScroll","UIAScrollIntoView"],"point":[420.0,320.0],"enabled":true,"visible":false,"occluded":true}),
        json!({"id":"nav-tree","name":"Navigation Pane","role":"UIATree","actions":["UIAScroll"],"point":[120.0,300.0],"enabled":true,"visible":false,"occluded":true}),
        json!({"id":"wpf-table","name":"Results Table","role":"UIATable","actions":["UIAScroll"],"point":[500.0,400.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"settings-pane","name":"Settings Content","role":"UIAPane","actions":["UIAScroll"],"point":[520.0,420.0],"enabled":true,"visible":true,"occluded":false}),
        // Non-scrollable containers (no UIAScroll) must NOT be admitted, including UIAPane without UIAScroll.
        json!({"id":"static-list","name":"Static List","role":"UIAList","actions":[],"point":[100.0,100.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"scrollinto-tree","name":"Child Tree","role":"UIATree","actions":["UIAScrollIntoView"],"point":[110.0,110.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"static-pane","name":"Static Pane","role":"UIAPane","actions":["UIAScrollIntoView"],"point":[115.0,115.0],"enabled":true,"visible":true,"occluded":false}),
    ];
    // Flood with 80 decorative UIAImage/UIAText/UIAGroup nodes exposing UIAScroll + UIAScrollIntoView.
    for i in 0..80 {
        let role = match i % 3 {
            0 => "UIAImage",
            1 => "UIAText",
            _ => "UIAGroup",
        };
        rows.insert(
            0,
            json!({"id":format!("dec-{i}"),"name":format!("Noise {i}"),"role":role,"actions":["UIAScroll","UIAScrollIntoView"],"point":[40.0,40.0],"enabled":true,"visible":true,"occluded":false}),
        );
    }

    let (snapshot, total) = compact_controls(&rows, 64);
    assert_eq!(total, 5);
    let ids: Vec<_> = snapshot.iter().filter_map(|e| e["id"].as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "explorer-list",
            "explorer-grid",
            "nav-tree",
            "wpf-table",
            "settings-pane"
        ]
    );
    assert!(serde_json::to_vec(&snapshot).unwrap().len() < 12 * 1024);
    assert_eq!(snapshot[0]["actions"], json!(["UIAScroll"]));
    assert_eq!(
        snapshot[1]["actions"],
        json!(["UIAScroll", "UIAScrollIntoView"])
    );

    let page = control_page(
        &rows,
        &ControlsArgs {
            observation_ref: "obs".into(),
            frame: "frame".into(),
            query: "tree".into(),
            offset: 0,
            limit: 16,
        },
    );
    assert!(!page.is_error);
    assert_eq!(page.data["matches"], 1);
    assert_eq!(page.data["elements"][0]["id"], "nav-tree");
    assert_eq!(page.data["elements"][0]["actions"], json!(["UIAScroll"]));
}

#[test]
fn control_page_query_matches_element_value_case_insensitively() {
    let rows = vec![
        json!({"id":"addr","name":"Address","role":"AXTextField","value":"https://Example.com/docs","actions":["AXConfirm"],"point":[100.0,40.0],"enabled":true,"visible":true,"occluded":false}),
        json!({"id":"btn","name":"Reload","role":"AXButton","actions":["AXPress"],"point":[40.0,40.0],"enabled":true,"visible":true,"occluded":false}),
    ];
    let page = control_page(
        &rows,
        &ControlsArgs {
            observation_ref: "obs".into(),
            frame: "frame".into(),
            query: "example.com".into(),
            offset: 0,
            limit: 16,
        },
    );
    assert!(!page.is_error);
    assert_eq!(page.data["matches"], 1);
    assert_eq!(page.data["elements"][0]["id"], "addr");
}
