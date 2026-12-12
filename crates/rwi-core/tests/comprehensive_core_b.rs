//! Comprehensive offline contract matrix for core identity, input and lease boundaries.
use rwi_core::trajectory::{DragPath, Waypoint};
use rwi_core::{ScrollDelta, WindowSize, WindowStateAction};

#[test]
fn core_scroll_case_3() {
    let r = ScrollDelta::new(-120, 0, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_4() {
    let r = ScrollDelta::new(120, -240, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_5() {
    let r = ScrollDelta::new(-360, 600, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_6() {
    let r = ScrollDelta::new(1200, 0, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_7() {
    let r = ScrollDelta::new(-1200, 1200, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_8() {
    let r = ScrollDelta::new(1, 0, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_9() {
    let r = ScrollDelta::new(0, 1, 1200);
    if false {
        assert!(r.is_err());
    } else {
        let delta = r.unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&delta.encode_wire()), 1200).unwrap(),
            delta
        );
    }
}

#[test]
fn core_scroll_case_10() {
    let r = ScrollDelta::new(0, 0, 1200);
    assert!(r.is_err());
}

#[test]
fn core_scroll_case_11() {
    let r = ScrollDelta::new(1201, 0, 1200);
    assert!(r.is_err());
}

#[test]
fn core_scroll_case_12() {
    let r = ScrollDelta::new(-1201, 0, 1200);
    assert!(r.is_err());
}

#[test]
fn core_scroll_parse_case_0() {
    let out = ScrollDelta::parse(None, 1200);
    assert!(out.is_err());
}

#[test]
fn core_scroll_parse_case_1() {
    let out = ScrollDelta::parse(Some(""), 1200);
    assert!(out.is_err());
}

#[test]
fn core_scroll_parse_case_2() {
    let out = ScrollDelta::parse(Some("0"), 1200);
    assert!(out.is_err());
}

#[test]
fn core_scroll_parse_case_3() {
    let out = ScrollDelta::parse(Some(" 0 "), 1200);
    assert!(out.is_err());
}

#[test]
fn core_scroll_parse_case_4() {
    let out = ScrollDelta::parse(Some("-120"), 1200);
    assert!(out.is_ok());
}

#[test]
fn core_scroll_parse_case_5() {
    let out = ScrollDelta::parse(Some("120"), 1200);
    assert!(out.is_ok());
}

#[test]
fn core_scroll_parse_case_6() {
    let out = ScrollDelta::parse(Some("  -600\n"), 1200);
    assert!(out.is_ok());
}

#[test]
fn core_scroll_parse_case_7() {
    let out = ScrollDelta::parse(Some(r#"{"delta_x":120,"delta_y":-240}"#), 1200);
    assert!(out.is_ok());
}

#[test]
fn core_scroll_parse_case_8() {
    let out = ScrollDelta::parse(Some(r#"{"delta_x":0,"delta_y":120}"#), 1200);
    assert!(out.is_ok());
}

#[test]
fn core_scroll_parse_case_9() {
    let out = ScrollDelta::parse(Some(r#"{"delta_x":1201,"delta_y":0}"#), 1200);
    assert!(out.is_err());
}

#[test]
fn core_scroll_parse_case_10() {
    let out = ScrollDelta::parse(Some(r#"{"delta_x":120,"extra":1}"#), 1200);
    assert!(out.is_err());
}

#[test]
fn core_scroll_parse_case_11() {
    let out = ScrollDelta::parse(Some("{\"delta_x\":1.5,\"delta_y\":0}"), 1200);
    assert!(out.is_err());
}

#[test]
fn core_scroll_parse_case_12() {
    let out = ScrollDelta::parse(Some("x"), 1200);
    assert!(out.is_err());
}

#[test]
fn core_window_size_case_0() {
    let result = WindowSize {
        width: 64,
        height: 64,
    }
    .validate();
    assert!(result.is_ok());
}

#[test]
fn core_window_size_case_1() {
    let result = WindowSize {
        width: 65,
        height: 64,
    }
    .validate();
    assert!(result.is_ok());
}

#[test]
fn core_window_size_case_2() {
    let result = WindowSize {
        width: 1920,
        height: 1080,
    }
    .validate();
    assert!(result.is_ok());
}

#[test]
fn core_window_size_case_3() {
    let result = WindowSize {
        width: 16384,
        height: 16384,
    }
    .validate();
    assert!(result.is_ok());
}

#[test]
fn core_window_size_case_4() {
    let result = WindowSize {
        width: 63,
        height: 64,
    }
    .validate();
    assert!(result.is_err());
}

#[test]
fn core_window_size_case_5() {
    let result = WindowSize {
        width: 64,
        height: 63,
    }
    .validate();
    assert!(result.is_err());
}

#[test]
fn core_window_size_case_6() {
    let result = WindowSize {
        width: 16385,
        height: 64,
    }
    .validate();
    assert!(result.is_err());
}

#[test]
fn core_window_size_case_7() {
    let result = WindowSize {
        width: 64,
        height: 16385,
    }
    .validate();
    assert!(result.is_err());
}

#[test]
fn core_window_size_case_8() {
    let result = WindowSize {
        width: 0,
        height: 100,
    }
    .validate();
    assert!(result.is_err());
}

#[test]
fn core_window_size_case_9() {
    let result = WindowSize {
        width: 100,
        height: 0,
    }
    .validate();
    assert!(result.is_err());
}

#[test]
fn core_window_size_case_10() {
    let result = WindowSize {
        width: 1,
        height: 1,
    }
    .validate();
    assert!(result.is_err());
}

#[test]
fn core_window_size_case_11() {
    let result = WindowSize {
        width: 8192,
        height: 4096,
    }
    .validate();
    assert!(result.is_ok());
}

#[test]
fn core_window_size_case_12() {
    let result = WindowSize {
        width: 100,
        height: 16384,
    }
    .validate();
    assert!(result.is_ok());
}

#[test]
fn core_window_size_case_13() {
    let result = WindowSize {
        width: 16384,
        height: 100,
    }
    .validate();
    assert!(result.is_ok());
}

#[test]
fn core_window_state_case_0() {
    let action = WindowStateAction::Minimize;
    assert_eq!(action.as_str(), "minimize");
}

#[test]
fn core_window_state_case_1() {
    let action = WindowStateAction::Maximize;
    assert_eq!(action.as_str(), "maximize");
}

#[test]
fn core_window_state_case_2() {
    let action = WindowStateAction::Restore;
    assert_eq!(action.as_str(), "restore");
}

#[test]
fn core_drag_path_case_0() {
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
        ],
    };
    assert!(p.validate().is_ok());
}

#[test]
fn core_drag_path_case_1() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 0,
                offset: [0.0, 0.0],
            },
            Waypoint {
                at_ms: 5000,
                offset: [1.0, 1.0],
            },
        ],
    };
    assert!(p.validate().is_ok());
}

#[test]
fn core_drag_path_case_2() {
    let p = DragPath {
        waypoints: vec![
            Waypoint {
                at_ms: 0,
                offset: [0.0, 0.0],
            },
            Waypoint {
                at_ms: 16,
                offset: [16384.0, -16384.0],
            },
        ],
    };
    assert!(p.validate().is_ok());
}
