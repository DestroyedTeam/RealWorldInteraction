//! Comprehensive offline contract matrix for core identity, input and lease boundaries.
use rwi_core::device::catalog;
use rwi_core::trajectory::{DragPath, Waypoint};
use rwi_core::{digest, lease::LeaseBook};

#[test]
fn core_drag_path_case_3() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 0,
                offset: [0.0, 0.0],
            },
            Waypoint {
                at_ms: 15,
                offset: [1.0, 1.0],
            },
        ],
    };
    assert!(p.validate().is_err());
}

#[test]
fn core_drag_path_case_4() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 1,
                offset: [0.0, 0.0],
            },
            Waypoint {
                at_ms: 16,
                offset: [1.0, 1.0],
            },
        ],
    };
    assert!(p.validate().is_err());
}

#[test]
fn core_drag_path_case_5() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 0,
                offset: [1.0, 0.0],
            },
            Waypoint {
                at_ms: 16,
                offset: [1.0, 1.0],
            },
        ],
    };
    assert!(p.validate().is_err());
}

#[test]
fn core_drag_path_case_6() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 0,
                offset: [0.0, 0.0],
            },
            Waypoint {
                at_ms: 16,
                offset: [f64::NAN, 1.0],
            },
        ],
    };
    assert!(p.validate().is_err());
}

#[test]
fn core_drag_path_case_7() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 0,
                offset: [0.0, 0.0],
            },
            Waypoint {
                at_ms: 17,
                offset: [f64::INFINITY, 1.0],
            },
        ],
    };
    assert!(p.validate().is_err());
}

#[test]
fn core_drag_path_case_8() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 0,
                offset: [0.0, 0.0],
            },
            Waypoint {
                at_ms: 16,
                offset: [1.0, 1.0],
            },
            Waypoint {
                at_ms: 16,
                offset: [2.0, 2.0],
            },
        ],
    };
    assert!(p.validate().is_err());
}

#[test]
fn core_drag_path_case_9() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 0,
                offset: [0.0, 0.0],
            },
            Waypoint {
                at_ms: 16,
                offset: [20000.0, 1.0],
            },
        ],
    };
    assert!(p.validate().is_err());
}

#[test]
fn core_lease_case_0() {
    let dir = std::env::temp_dir().join(format!("rwi-core-lease-0-{}", digest(b"0")));
    let mut book = LeaseBook::new(dir.clone());
    let claim = book.claim("window", "desktop", 1000);
    assert!(claim.is_ok());
    let token = claim.unwrap();
    assert_eq!(book.active(), 1);
    assert!(
        book.shared()
            .lock()
            .unwrap()
            .check(&token, "window", "desktop")
            .is_ok()
    );
    book.release(&token).unwrap();
    assert_eq!(book.active(), 0);
    let _ = std::fs::remove_dir_all(dir);
}
#[test]
fn core_catalog_tool_case_0() {
    let tools = catalog::definitions();
    let found = tools.iter().find(|t| t.name == "computer.targets");
    assert!(found.is_some());
    assert!(!found.unwrap().description.is_empty());
}
