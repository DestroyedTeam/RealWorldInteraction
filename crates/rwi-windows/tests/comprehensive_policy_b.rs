//! Offline Windows policy, ROI, catalog and grant contract matrix.
use rwi_core::{Identity, WindowRelation};
use rwi_imaging::Rect;
use rwi_windows::{InputGrant, NativeWindowKey, WindowRecord, check_relation};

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
fn windows_grant_reject_case_4() {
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
    g.expires_unix_ms = 1000;
    assert!(g.validate(&id, 1000).is_err());
}

#[test]
fn windows_grant_reject_case_5() {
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
    let wrong = Identity {
        host: "wrong".into(),
        ..id.clone()
    };
    assert!(g.validate(&wrong, 1000).is_err());
}

#[test]
fn windows_relation_case_0() {
    let selected = window(0);
    let out = check_relation(None, &selected, &WindowRelation::Initial);
    assert!(out.is_ok());
}

#[test]
fn windows_relation_case_1() {
    let selected = window(0);
    let out = check_relation(None, &selected, &WindowRelation::OwnedPopup);
    assert!(out.is_err());
}

#[test]
fn windows_relation_case_2() {
    let selected = window(0);
    let out = check_relation(None, &selected, &WindowRelation::ReturnToOwner);
    assert!(out.is_err());
}
