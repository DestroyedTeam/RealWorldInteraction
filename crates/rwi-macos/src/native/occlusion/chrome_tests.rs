use super::chrome::*;
use super::*;
use std::collections::HashMap;

struct MockChromeEnv {
    paths: HashMap<u32, Option<String>>,
    displays: Vec<Rect>,
    nc_regions: HashMap<(u32, u32), Option<Vec<Rect>>>,
    path_lookups: HashMap<u32, usize>,
}

impl MockChromeEnv {
    fn new(displays: Vec<Rect>) -> Self {
        let mut paths = HashMap::new();
        paths.insert(824, Some(MACOS_MENUBAR_AGENT_PATH.to_owned()));
        paths.insert(412, Some(MACOS_DOCK_PATH.to_owned()));
        paths.insert(848, Some(MACOS_NOTIFICATION_CENTER_PATH.to_owned()));
        paths.insert(
            9001,
            Some("/Applications/FakeMenuBarAgent.app/Contents/MacOS/MenuBarAgent".into()),
        );
        paths.insert(9002, None);
        Self {
            paths,
            displays,
            nc_regions: HashMap::new(),
            path_lookups: HashMap::new(),
        }
    }
}

impl ChromeEnv for MockChromeEnv {
    fn executable_path(&mut self, pid: u32) -> Option<String> {
        *self.path_lookups.entry(pid).or_insert(0) += 1;
        self.paths.get(&pid).cloned().flatten()
    }
    fn active_displays(&self) -> &[Rect] {
        &self.displays
    }
    fn notification_center_regions(
        &mut self,
        pid: u32,
        window_id: u32,
        _window_rect: Rect,
    ) -> Option<Vec<Rect>> {
        self.nc_regions.get(&(pid, window_id)).cloned().flatten()
    }
}

fn row(
    id: u32,
    pid: u32,
    owner: Option<&str>,
    title: Option<&str>,
    layer: i64,
    rect: Rect,
) -> OnScreenWindow {
    OnScreenWindow {
        id,
        pid,
        owner_name: owner.map(str::to_owned),
        title: title.map(str::to_owned),
        layer,
        alpha: 1.0,
        rect,
    }
}

#[test]
fn fullscreen_menubar_agent_and_dock_are_ignored_while_local_surfaces_and_spoofs_fail_closed() {
    let display = Rect {
        x: 0.0,
        y: 0.0,
        w: 1800.0,
        h: 1169.0,
    };
    let notch_shell = Rect {
        x: 0.0,
        y: 0.0,
        w: 1800.0,
        h: 1169.0,
    };
    let target = Rect {
        x: 100.0,
        y: 100.0,
        w: 1400.0,
        h: 1020.0,
    };
    let mut env = MockChromeEnv::new(vec![display]);

    // 1. Positive: authentic full-screen untitled MenuBarAgent (layer 26) and Dock (layer 20).
    let authentic = vec![
        row(10, 824, Some("MenuBarAgent"), None, 26, notch_shell),
        row(11, 824, Some("MenuBarAgent"), Some("   "), 26, notch_shell),
        row(12, 412, Some("Dock"), None, 20, notch_shell),
        row(13, 412, Some("Dock"), Some(""), 20, notch_shell),
        row(500, 500, Some("Notes"), Some("Draft"), 0, target),
    ];
    let summary = analyze_occlusion_with_env(500, 500, target, &authentic, 1, &mut env).unwrap();
    assert!(!summary.window_occluded && !summary.system_modal_present);
    assert!(summary.occluding_windows.is_empty());
    let top = analyze_top_windows_with_env(&authentic, 1, &mut env);
    assert_eq!(top.len(), 1);
    assert_eq!(top[0]["owner_name"], "Notes");

    // 2. Negative B2/P1 fail-closed matrix: non-fullscreen Dock bar, localized MenuBarAgent popup,
    //    spoofed path, unreadable path (None), mismatched owner_name, titled/auth windows, wrong layers.
    let dock_bar = Rect {
        x: 300.0,
        y: 1080.0,
        w: 1200.0,
        h: 80.0,
    };
    let menubar_popup = Rect {
        x: 1200.0,
        y: 39.0,
        w: 320.0,
        h: 420.0,
    };
    use InterruptionClass::{DismissibleOsDialog as Dialog, ProtectedSecurityModal as Security};
    for (label, candidate, expected_class) in [
        (
            "local_dock_bar",
            row(20, 412, Some("Dock"), None, 20, dock_bar),
            Dialog,
        ),
        (
            "local_menubar_popup",
            row(21, 824, Some("MenuBarAgent"), None, 26, menubar_popup),
            Dialog,
        ),
        (
            "spoofed_menubar_path",
            row(22, 9001, Some("MenuBarAgent"), None, 26, notch_shell),
            Dialog,
        ),
        (
            "unreadable_menubar_path",
            row(23, 9002, Some("MenuBarAgent"), None, 26, notch_shell),
            Dialog,
        ),
        (
            "unreadable_dock_path",
            row(24, 9002, Some("Dock"), None, 20, notch_shell),
            Dialog,
        ),
        (
            "owner_name_mismatch_pid_reuse",
            row(25, 824, Some("OtherApp"), None, 26, notch_shell),
            Dialog,
        ),
        (
            "titled_menubar_agent",
            row(
                26,
                824,
                Some("MenuBarAgent"),
                Some("Alert"),
                26,
                notch_shell,
            ),
            Dialog,
        ),
        (
            "auth_menubar_agent",
            row(
                27,
                824,
                Some("MenuBarAgent"),
                Some("Keychain Password"),
                26,
                notch_shell,
            ),
            Security,
        ),
        (
            "titled_dock",
            row(28, 412, Some("Dock"), Some("Confirm"), 20, notch_shell),
            Dialog,
        ),
        (
            "menubar_wrong_layer_20",
            row(29, 824, Some("MenuBarAgent"), None, 20, notch_shell),
            Dialog,
        ),
        (
            "dock_wrong_layer_26",
            row(30, 412, Some("Dock"), None, 26, notch_shell),
            Dialog,
        ),
    ] {
        let rows = vec![
            candidate,
            row(500, 500, Some("Notes"), Some("Draft"), 0, target),
        ];
        let res = analyze_occlusion_with_env(500, 500, target, &rows, 1, &mut env).unwrap();
        assert!(res.window_occluded && res.system_modal_present, "{label}");
        assert_eq!(res.primary_interruption, Some(expected_class), "{label}");
        assert_eq!(
            analyze_top_windows_with_env(&rows, 1, &mut env).len(),
            2,
            "{label}"
        );
    }

    // 3. Empty active display list must fail closed even for authentic full-screen chrome.
    let mut no_display_env = MockChromeEnv::new(vec![]);
    let rows = vec![
        row(10, 824, Some("MenuBarAgent"), None, 26, notch_shell),
        row(500, 500, Some("Notes"), Some("Draft"), 0, target),
    ];
    let res = analyze_occlusion_with_env(500, 500, target, &rows, 1, &mut no_display_env).unwrap();
    assert!(res.window_occluded && res.system_modal_present);
}

#[test]
fn notification_center_ax_subregion_clipping_distinguishes_idle_shell_visible_banner_and_ax_failure()
 {
    let display = Rect {
        x: 0.0,
        y: 0.0,
        w: 1800.0,
        h: 1169.0,
    };
    let banner = Rect {
        x: 1440.0,
        y: 47.0,
        w: 344.0,
        h: 90.0,
    };
    let under_banner = Rect {
        x: 1420.0,
        y: 38.0,
        w: 360.0,
        h: 172.0,
    };
    let away_from_banner = Rect {
        x: 120.0,
        y: 120.0,
        w: 800.0,
        h: 600.0,
    };
    let nc_row = row(
        26,
        848,
        Some("Notification Centre"),
        Some("Notification Center"),
        23,
        display,
    );

    // 1. Idle NotificationCenter shell (AX positively returned 0 visible regions) -> 0 occlusion.
    let mut idle_env = MockChromeEnv::new(vec![display]);
    idle_env.nc_regions.insert((848, 26), Some(vec![]));
    let rows = vec![
        nc_row.clone(),
        row(500, 500, Some("App"), Some("TopRight"), 0, under_banner),
    ];
    let idle = analyze_occlusion_with_env(500, 500, under_banner, &rows, 1, &mut idle_env).unwrap();
    assert!(!idle.window_occluded && !idle.system_modal_present);
    assert_eq!(
        analyze_top_windows_with_env(&rows, 1, &mut idle_env).len(),
        1
    );

    // 2. Visible AXNotificationCenterAlert banner at (1440, 47, 344x90):
    //    - window underneath banner is occluded & system_modal_present=true;
    //    - window away from banner is unoccluded (window_occluded=false, system_modal_present=false).
    let mut banner_env = MockChromeEnv::new(vec![display]);
    banner_env.nc_regions.insert((848, 26), Some(vec![banner]));
    let blocked =
        analyze_occlusion_with_env(500, 500, under_banner, &rows, 1, &mut banner_env).unwrap();
    assert!(blocked.window_occluded && blocked.system_modal_present);
    assert_eq!(
        blocked.primary_interruption,
        Some(InterruptionClass::DismissibleOsDialog)
    );
    assert_eq!(
        blocked.occluding_windows[0].bounds,
        [1440.0, 47.0, 344.0, 90.0]
    );
    let top_with_banner = analyze_top_windows_with_env(&rows, 1, &mut banner_env);
    assert_eq!(top_with_banner.len(), 2);
    assert_eq!(
        top_with_banner[0]["bounds"],
        json!([1440.0, 47.0, 344.0, 90.0])
    );

    let away_rows = vec![
        nc_row.clone(),
        row(501, 500, Some("App"), Some("Left"), 0, away_from_banner),
    ];
    let clear =
        analyze_occlusion_with_env(501, 500, away_from_banner, &away_rows, 1, &mut banner_env)
            .unwrap();
    assert!(!clear.window_occluded && !clear.system_modal_present);

    // 3. AX probe timeout/error/untrusted (None) -> strict fail-closed on full shell rect.
    let mut failed_ax_env = MockChromeEnv::new(vec![display]);
    failed_ax_env.nc_regions.insert((848, 26), None);
    let fail_closed = analyze_occlusion_with_env(
        501,
        500,
        away_from_banner,
        &away_rows,
        1,
        &mut failed_ax_env,
    )
    .unwrap();
    assert!(fail_closed.window_occluded && fail_closed.system_modal_present);

    // 4. AX node classifier unit checks matching live macOS 27.3 hierarchy.
    assert_eq!(
        classify_nc_ax_node(Some("AXGroup"), Some("AXHostingView"), Some(display), true),
        NcNodeDecision::Descend
    );
    assert_eq!(
        classify_nc_ax_node(Some("AXScrollArea"), None, Some(display), false),
        NcNodeDecision::Skip
    );
    assert_eq!(
        classify_nc_ax_node(
            Some("AXGroup"),
            Some("AXNotificationCenterAlert"),
            Some(banner),
            true
        ),
        NcNodeDecision::EmitRegion
    );
    assert_eq!(
        classify_nc_ax_node(
            Some("AXGroup"),
            None,
            Some(Rect {
                x: 900.0,
                y: 584.5,
                w: 0.0,
                h: 0.0
            }),
            false
        ),
        NcNodeDecision::Skip
    );
}

#[test]
fn process_executable_path_handles_invalid_and_self_pids() {
    assert!(process_executable_path(0).is_none());
    assert!(process_executable_path(u32::MAX).is_none());
    assert!(process_executable_path(std::process::id()).is_some_and(|p| !p.is_empty()));
}

#[test]
fn notification_center_missing_rect_alerts_descend_or_fail_closed_and_timeout_clamps_budget() {
    // P3-009: explicit alert/dialog subroles with absent rect descend when children exist
    // and fail closed when childless, never silently skipping.
    for subrole in [
        "AXNotificationCenterAlert",
        "AXDialog",
        "AXSheet",
        "AXPopover",
        "AXSystemFloatingWindow",
    ] {
        assert_eq!(
            classify_nc_ax_node(Some("AXGroup"), Some(subrole), None, true),
            NcNodeDecision::Descend,
            "{subrole} with children"
        );
        assert_eq!(
            classify_nc_ax_node(Some("AXGroup"), Some(subrole), None, false),
            NcNodeDecision::FailClosed,
            "{subrole} childless"
        );
    }
    let zero = Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };
    assert_eq!(
        classify_nc_ax_node(
            Some("AXGroup"),
            Some("AXNotificationCenterAlert"),
            Some(zero),
            true
        ),
        NcNodeDecision::Descend
    );
    assert_eq!(
        classify_nc_ax_node(
            Some("AXGroup"),
            Some("AXNotificationCenterAlert"),
            Some(zero),
            false
        ),
        NcNodeDecision::Skip
    );
    // P3-012: non-finite (NaN/Infinity) or negative dimensions on childless explicit modal
    // subroles must fail closed instead of skipping.
    for malformed in [
        Rect {
            x: 0.0,
            y: 0.0,
            w: f64::NAN,
            h: 0.0,
        },
        Rect {
            x: 0.0,
            y: 0.0,
            w: f64::INFINITY,
            h: 10.0,
        },
        Rect {
            x: f64::NEG_INFINITY,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        },
        Rect {
            x: 0.0,
            y: 0.0,
            w: -10.0,
            h: 0.0,
        },
        Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: -1.0,
        },
    ] {
        assert_eq!(
            classify_nc_ax_node(
                Some("AXGroup"),
                Some("AXNotificationCenterAlert"),
                Some(malformed),
                false
            ),
            NcNodeDecision::FailClosed,
            "malformed rect {malformed:?} must fail closed"
        );
    }

    // P3-010: remaining_ax_timeout clamps to remaining budget, never returns 0.0 (macOS 6s reset),
    // and fails closed (None) once deadline is reached or passed.
    let now = Instant::now();
    assert!(remaining_ax_timeout(now, now, 0.10).is_none());
    assert!(remaining_ax_timeout(now + Duration::from_millis(1), now, 0.10).is_none());
    assert_eq!(
        remaining_ax_timeout(now, now + Duration::from_millis(200), 0.10),
        Some(0.10)
    );
    let partial = remaining_ax_timeout(now, now + Duration::from_millis(35), 0.10).unwrap();
    assert!((partial - 0.035).abs() < 0.002);
    let tiny = remaining_ax_timeout(now, now + Duration::from_micros(100), 0.10).unwrap();
    assert!((0.001..=0.10).contains(&tiny));
}
