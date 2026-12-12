//! Offline Windows policy, ROI, catalog and grant contract matrix.
use rwi_core::Identity;
use rwi_imaging::Rect;
use rwi_windows::{InputGrant, NativeWindowKey, WindowRecord, catalog_page, scoped_region};

fn identity() -> Identity {
    Identity {
        host: "host".into(),
        guest: None,
        session: "session".into(),
        seat: "WinSta0".into(),
        desktop: "Default".into(),
    }
}
fn window(n: u32) -> WindowRecord {
    WindowRecord {
        window: format!("hwnd:{n}"),
        pid: n + 1,
        process_created: Some(100 + n as u64),
        native_epoch: Some(format!("epoch-{n}")),
        title: format!("Window {n}"),
        title_truncated: false,
        owner_name: None,
        class: "Class".into(),
        rectangle: Some(Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        }),
        dwm_visible_frame: None,
        visible: true,
        enabled: true,
        minimized: false,
        cloaked: Some(false),
        foreground: n == 0,
        window_dpi: Some(96),
        window_dpi_awareness: 2,
        owner_chain: Vec::new(),
        owner_chain_complete: true,
        parent: None,
        z_index: n as usize,
    }
}

#[test]
fn windows_roi_case_0() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [0, 0, 1, 1],
    );
    assert!(out.is_ok());
}

#[test]
fn windows_roi_case_1() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [10, 20, 100, 200],
    );
    assert!(out.is_ok());
}

#[test]
fn windows_roi_case_2() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [0, 0, 800, 600],
    );
    assert!(out.is_ok());
}

#[test]
fn windows_roi_rejects_right_edge_overflow() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [799, 0, 2, 1],
    );
    assert_eq!(out.unwrap_err().code, "invalid_native_roi");
}

#[test]
fn windows_roi_case_4() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [799, 599, 1, 1],
    );
    assert!(out.is_ok());
}

#[test]
fn windows_roi_case_5() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [800, 0, 1, 1],
    );
    assert!(out.is_err());
}

#[test]
fn windows_roi_case_6() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [0, 600, 1, 1],
    );
    assert!(out.is_err());
}

#[test]
fn windows_roi_case_7() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [0, 0, 0, 1],
    );
    assert!(out.is_err());
}

#[test]
fn windows_roi_case_8() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [0, 0, 801, 1],
    );
    assert!(out.is_err());
}

#[test]
fn windows_roi_case_9() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [2147483647, 0, 1, 1],
    );
    assert!(out.is_err());
}

#[test]
fn windows_roi_case_10() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [0, 0, 400, 300],
    );
    assert!(out.is_ok());
}

#[test]
fn windows_roi_case_11() {
    let out = scoped_region(
        Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        [400, 300, 400, 300],
    );
    assert!(out.is_ok());
}

#[test]
fn windows_catalog_page_case_0() {
    let rows = (0..0).map(window).collect::<Vec<_>>();
    let page = catalog_page(serde_json::json!({"header":true}), &rows, "cat", 0, true).unwrap();
    assert!(page["windows"].as_array().unwrap().len() <= 8);
    assert_eq!(page["matched_windows"], 0);
}

#[test]
fn windows_catalog_page_case_1() {
    let rows = (0..1).map(window).collect::<Vec<_>>();
    let page = catalog_page(serde_json::json!({"header":true}), &rows, "cat", 0, true).unwrap();
    assert!(page["windows"].as_array().unwrap().len() <= 8);
    assert_eq!(page["matched_windows"], 1);
}

#[test]
fn windows_catalog_page_case_2() {
    let rows = (0..2).map(window).collect::<Vec<_>>();
    let page = catalog_page(serde_json::json!({"header":true}), &rows, "cat", 0, true).unwrap();
    assert!(page["windows"].as_array().unwrap().len() <= 8);
    assert_eq!(page["matched_windows"], 2);
}

#[test]
fn windows_catalog_page_case_3() {
    let rows = (0..7).map(window).collect::<Vec<_>>();
    let page = catalog_page(serde_json::json!({"header":true}), &rows, "cat", 0, true).unwrap();
    assert!(page["windows"].as_array().unwrap().len() <= 8);
    assert_eq!(page["matched_windows"], 7);
}

#[test]
fn windows_catalog_page_case_4() {
    let rows = (0..8).map(window).collect::<Vec<_>>();
    let page = catalog_page(serde_json::json!({"header":true}), &rows, "cat", 0, true).unwrap();
    assert!(page["windows"].as_array().unwrap().len() <= 8);
    assert_eq!(page["matched_windows"], 8);
}

#[test]
fn windows_catalog_page_case_5() {
    let rows = (0..9).map(window).collect::<Vec<_>>();
    let page = catalog_page(serde_json::json!({"header":true}), &rows, "cat", 0, true).unwrap();
    assert!(page["windows"].as_array().unwrap().len() <= 8);
    assert_eq!(page["matched_windows"], 9);
}

#[test]
fn windows_catalog_page_case_6() {
    let rows = (0..16).map(window).collect::<Vec<_>>();
    let page = catalog_page(serde_json::json!({"header":true}), &rows, "cat", 0, true).unwrap();
    assert!(page["windows"].as_array().unwrap().len() <= 8);
    assert_eq!(page["matched_windows"], 16);
}

#[test]
fn windows_catalog_page_case_7() {
    let rows = (0..31).map(window).collect::<Vec<_>>();
    let page = catalog_page(serde_json::json!({"header":true}), &rows, "cat", 0, true).unwrap();
    assert!(page["windows"].as_array().unwrap().len() <= 8);
    assert_eq!(page["matched_windows"], 31);
}

#[test]
fn windows_grant_case_0() {
    let id = identity();
    let g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000,
    };
    assert!(g.validate(&id, 1000).is_ok());
    assert!(g.allows(&window(0)));
}

#[test]
fn windows_grant_case_1() {
    let id = identity();
    let g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000 + 1,
    };
    assert!(g.validate(&id, 1000).is_ok());
    assert!(g.allows(&window(0)));
}

#[test]
fn windows_grant_case_2() {
    let id = identity();
    let g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000 + 2,
    };
    assert!(g.validate(&id, 1000).is_ok());
    assert!(g.allows(&window(0)));
}

#[test]
fn windows_grant_case_3() {
    let id = identity();
    let g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000 + 3,
    };
    assert!(g.validate(&id, 1000).is_ok());
    assert!(g.allows(&window(0)));
}

#[test]
fn windows_grant_case_4() {
    let id = identity();
    let g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000 + 4,
    };
    assert!(g.validate(&id, 1000).is_ok());
    assert!(g.allows(&window(0)));
}

#[test]
fn windows_grant_case_5() {
    let id = identity();
    let g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000 + 5,
    };
    assert!(g.validate(&id, 1000).is_ok());
    assert!(g.allows(&window(0)));
}

#[test]
fn windows_grant_case_6() {
    let id = identity();
    let g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000 + 6,
    };
    assert!(g.validate(&id, 1000).is_ok());
    assert!(g.allows(&window(0)));
}

#[test]
fn windows_grant_case_7() {
    let id = identity();
    let g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000 + 7,
    };
    assert!(g.validate(&id, 1000).is_ok());
    assert!(g.allows(&window(0)));
}

#[test]
fn windows_grant_reject_case_0() {
    let id = identity();
    let mut g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000,
    };
    g.run_id = "".into();
    assert!(g.validate(&id, 1000).is_err());
}

#[test]
fn windows_grant_reject_case_1() {
    let id = identity();
    let mut g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000,
    };
    g.route_vm_id = "bad".into();
    assert!(g.validate(&id, 1000).is_err());
}

#[test]
fn windows_grant_reject_case_2() {
    let id = identity();
    let mut g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000,
    };
    g.root.pid = 0;
    assert!(g.validate(&id, 1000).is_err());
}

#[test]
fn windows_grant_reject_case_3() {
    let id = identity();
    let mut g = InputGrant {
        run_id: "run-1".into(),
        route_vm_id: "1d91ce65-b3ef-4bdd-a60c-5e556ee4ad4a".into(),
        expected_identity: id.clone(),
        root: NativeWindowKey {
            window: "hwnd:0".into(),
            pid: 1,
            process_created: 100,
        },
        expires_unix_ms: 2000,
    };
    g.root.window = "window".into();
    assert!(g.validate(&id, 1000).is_err());
}
