use super::*;

struct TestChromeEnv;
impl ChromeEnv for TestChromeEnv {
    fn executable_path(&mut self, _pid: u32) -> Option<String> {
        None
    }
    fn active_displays(&self) -> &[Rect] {
        &[]
    }
    fn notification_center_regions(
        &mut self,
        _pid: u32,
        _window_id: u32,
        _window_rect: Rect,
    ) -> Option<Vec<Rect>> {
        None
    }
}

fn row(id: u32, pid: u32, owner: &str, layer: i64, rect: Rect) -> OnScreenWindow {
    OnScreenWindow {
        id,
        pid,
        owner_name: Some(owner.into()),
        title: Some(format!("{owner} window")),
        layer,
        alpha: 1.0,
        rect,
    }
}

#[test]
fn only_exact_ax_not_implemented_enters_cg_fallback() {
    let mut not_impl = fault("hit_test_unknown", "unavailable");
    not_impl.diagnostic = Some(Box::new(serde_json::json!({
        "api": "AXUIElementCopyElementAtPosition",
        "ax_error": -25208,
    })));
    assert!(is_ax_hit_test_not_implemented(&not_impl));

    for code in [-25204i64, -25200, -25205, -25212, 0] {
        let mut other = fault("hit_test_unknown", "unavailable");
        other.diagnostic = Some(Box::new(serde_json::json!({
            "api": "AXUIElementCopyElementAtPosition",
            "ax_error": code,
        })));
        assert!(
            !is_ax_hit_test_not_implemented(&other),
            "ax_error {code} must never trigger -25208 fallback"
        );
    }
    assert!(!is_ax_hit_test_not_implemented(&fault(
        "hit_test_unknown",
        "no diagnostic"
    )));
}

#[test]
fn z_order_point_check_allows_unoccluded_point_and_rejects_any_covering_window_or_modal() {
    let target_rect = Rect {
        x: 100.0,
        y: 100.0,
        w: 1000.0,
        h: 800.0,
    };
    let target = row(77, 500, "LibreOffice", 0, target_rect);
    let side_foreign = row(
        88,
        600,
        "Finder",
        0,
        Rect {
            x: 1200.0,
            y: 100.0,
            w: 400.0,
            h: 400.0,
        },
    );
    let mut env = TestChromeEnv;
    assert!(
        verify_point_unoccluded_in_z_order(
            77,
            500,
            target_rect,
            [300.0, 300.0],
            &[side_foreign.clone(), target.clone()],
            999,
            &mut env,
        )
        .is_ok()
    );

    // Even a tiny (<1% area) foreign floating widget covering the exact point fails closed.
    let tiny_foreign = row(
        89,
        601,
        "MiniWidget",
        3,
        Rect {
            x: 295.0,
            y: 295.0,
            w: 20.0,
            h: 20.0,
        },
    );
    let err = verify_point_unoccluded_in_z_order(
        77,
        500,
        target_rect,
        [300.0, 300.0],
        &[tiny_foreign, target.clone()],
        999,
        &mut env,
    )
    .unwrap_err();
    assert_eq!(err.code, "foreground_hit_unproven");
    assert_eq!(
        err.diagnostic.unwrap()["reason"],
        "point_occluded_in_cg_z_order"
    );

    // Same-PID popup/sheet above target covering point also fails closed.
    let same_pid_popup = row(
        90,
        500,
        "LibreOffice",
        0,
        Rect {
            x: 200.0,
            y: 200.0,
            w: 300.0,
            h: 200.0,
        },
    );
    let err = verify_point_unoccluded_in_z_order(
        77,
        500,
        target_rect,
        [300.0, 300.0],
        &[same_pid_popup, target.clone()],
        999,
        &mut env,
    )
    .unwrap_err();
    assert_eq!(err.code, "foreground_hit_unproven");

    // Protected security system modal fails closed even when disjoint from point.
    let security_modal = row(
        91,
        700,
        "SecurityAgent",
        1000,
        Rect {
            x: 1500.0,
            y: 500.0,
            w: 400.0,
            h: 250.0,
        },
    );
    let err = verify_point_unoccluded_in_z_order(
        77,
        500,
        target_rect,
        [300.0, 300.0],
        &[security_modal, target.clone()],
        999,
        &mut env,
    )
    .unwrap_err();
    assert_eq!(err.code, "foreground_hit_unproven");
    assert_eq!(
        err.diagnostic.unwrap()["reason"],
        "desktop_system_modal_present"
    );

    // Point outside target bounds or missing target window fails closed.
    assert_eq!(
        verify_point_unoccluded_in_z_order(
            77,
            500,
            target_rect,
            [50.0, 50.0],
            std::slice::from_ref(&target),
            999,
            &mut env,
        )
        .unwrap_err()
        .code,
        "foreground_hit_unproven"
    );
    assert_eq!(
        verify_point_unoccluded_in_z_order(
            77,
            500,
            target_rect,
            [300.0, 300.0],
            &[side_foreign],
            999,
            &mut env,
        )
        .unwrap_err()
        .code,
        "foreground_hit_unproven"
    );
}

#[test]
fn excluded_app_occlusion_redacts_identity_across_all_five_fields_with_zero_serialization_leak() {
    struct ConfigurableEnv {
        exec: Option<String>,
        localized: Option<String>,
        bundle: Option<String>,
    }
    impl ChromeEnv for ConfigurableEnv {
        fn executable_path(&mut self, _pid: u32) -> Option<String> {
            self.exec.clone()
        }
        fn active_displays(&self) -> &[Rect] {
            &[]
        }
        fn notification_center_regions(
            &mut self,
            _pid: u32,
            _window_id: u32,
            _window_rect: Rect,
        ) -> Option<Vec<Rect>> {
            None
        }
        fn app_identity(&mut self, _pid: u32) -> (Option<String>, Option<String>) {
            (self.localized.clone(), self.bundle.clone())
        }
    }

    let target_rect = Rect {
        x: 100.0,
        y: 100.0,
        w: 1000.0,
        h: 800.0,
    };
    let target = row(77, 500, "LibreOffice", 0, target_rect);
    let overlap_rect = Rect {
        x: 250.0,
        y: 250.0,
        w: 200.0,
        h: 200.0,
    };
    let cases: Vec<(&str, OnScreenWindow, ConfigurableEnv)> = vec![
        (
            "cg_owner",
            OnScreenWindow {
                id: 901,
                pid: 8801,
                owner_name: Some("WeChat".into()),
                title: Some("Main".into()),
                layer: 0,
                alpha: 1.0,
                rect: overlap_rect,
            },
            ConfigurableEnv {
                exec: None,
                localized: None,
                bundle: None,
            },
        ),
        (
            "cg_title",
            OnScreenWindow {
                id: 902,
                pid: 8802,
                owner_name: Some("Helper".into()),
                title: Some("企业微信".into()),
                layer: 0,
                alpha: 1.0,
                rect: overlap_rect,
            },
            ConfigurableEnv {
                exec: None,
                localized: None,
                bundle: None,
            },
        ),
        (
            "exec_path",
            OnScreenWindow {
                id: 903,
                pid: 8803,
                owner_name: Some("Helper".into()),
                title: Some("Chat".into()),
                layer: 0,
                alpha: 1.0,
                rect: overlap_rect,
            },
            ConfigurableEnv {
                exec: Some("/Applications/WeChat.app/Contents/MacOS/WeChat".into()),
                localized: None,
                bundle: None,
            },
        ),
        (
            "localized_name",
            OnScreenWindow {
                id: 904,
                pid: 8804,
                owner_name: Some("Helper".into()),
                title: Some("Chat".into()),
                layer: 0,
                alpha: 1.0,
                rect: overlap_rect,
            },
            ConfigurableEnv {
                exec: Some("/Applications/Helper.app/Contents/MacOS/Helper".into()),
                localized: Some("微信".into()),
                bundle: None,
            },
        ),
        (
            "bundle_id",
            OnScreenWindow {
                id: 905,
                pid: 8805,
                owner_name: Some("Helper".into()),
                title: Some("Chat".into()),
                layer: 0,
                alpha: 1.0,
                rect: overlap_rect,
            },
            ConfigurableEnv {
                exec: Some("/Applications/Helper.app/Contents/MacOS/Helper".into()),
                localized: Some("Helper".into()),
                bundle: Some("com.tencent.WeWorkMac".into()),
            },
        ),
    ];

    for (label, occluder, mut env) in cases {
        let pid_str = occluder.pid.to_string();
        let win_str = format!("cgwindow:{}", occluder.id);
        let err = verify_point_unoccluded_in_z_order(
            77,
            500,
            target_rect,
            [300.0, 300.0],
            &[occluder, target.clone()],
            999,
            &mut env,
        )
        .unwrap_err();
        assert_eq!(err.code, "foreground_hit_unproven", "case {label}");
        let diag = err.diagnostic.as_deref().unwrap();
        assert_eq!(diag["redacted_excluded_app"], true, "case {label}");
        assert!(diag["occluding_window"].is_null(), "case {label}");
        assert!(diag["occluding_pid"].is_null(), "case {label}");
        assert!(diag["occluding_owner"].is_null(), "case {label}");
        let serialized = serde_json::to_string(diag).unwrap();
        for forbidden in [
            "WeChat",
            "WXWork",
            "WeCom",
            "WeWork",
            "微信",
            "企业微信",
            pid_str.as_str(),
            win_str.as_str(),
        ] {
            assert!(
                !serialized.contains(forbidden),
                "case {label} leaked {forbidden:?} in {serialized}"
            );
        }
    }
}

#[test]
fn fallback_runs_ax_walk_before_final_z_order_and_foreground_checks() {
    let src = include_str!("foreground_hit.rs");
    let prod = src.split("#[cfg(test)]").next().unwrap();
    let fn_body = prod
        .split("pub(super) fn verify_not_implemented_fallback(")
        .nth(1)
        .unwrap();
    let ax_walk_pos = fn_body
        .find("element_at_point(root, point)?")
        .expect("element_at_point missing");
    let cg_list_pos = fn_body
        .find("on_screen_windows()?")
        .expect("on_screen_windows missing");
    let z_order_pos = fn_body
        .find("verify_point_unoccluded_in_z_order(")
        .expect("verify_point_unoccluded_in_z_order missing");
    let final_fg_pos = fn_body
        .rfind("activation::foreground_state()? != *expected")
        .expect("final foreground_state missing");
    assert!(
        ax_walk_pos < cg_list_pos && cg_list_pos < z_order_pos && z_order_pos < final_fg_pos,
        "fallback must execute slow AX walk BEFORE fresh CGWindowList z-order and final foreground check"
    );
}
