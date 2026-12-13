use super::*;
use crate::native::occlusion::chrome::ChromeEnv;
use std::collections::HashMap;

struct StubEnv {
    displays: Vec<Rect>,
    nc_regions: Option<Vec<Rect>>,
    same_uid: HashMap<u32, bool>,
    exec_paths: HashMap<u32, String>,
    app_ids: HashMap<u32, (Option<String>, Option<String>)>,
}

impl StubEnv {
    fn new(displays: &[Display]) -> Self {
        Self {
            displays: displays.iter().map(|d| d.rect).collect(),
            nc_regions: Some(vec![]),
            same_uid: HashMap::new(),
            exec_paths: HashMap::new(),
            app_ids: HashMap::new(),
        }
    }
}

impl ChromeEnv for StubEnv {
    fn executable_path(&mut self, pid: u32) -> Option<String> {
        self.exec_paths.get(&pid).cloned()
    }
    fn active_displays(&self) -> &[Rect] {
        &self.displays
    }
    fn notification_center_regions(
        &mut self,
        _pid: u32,
        _window_id: u32,
        _window_rect: Rect,
    ) -> Option<Vec<Rect>> {
        self.nc_regions.clone()
    }
    fn is_same_uid(&mut self, pid: u32) -> bool {
        self.same_uid.get(&pid).copied().unwrap_or(false)
    }
    fn app_identity(&mut self, pid: u32) -> (Option<String>, Option<String>) {
        self.app_ids.get(&pid).cloned().unwrap_or((None, None))
    }
}

fn test_displays() -> Vec<Display> {
    vec![
        Display {
            id: 1,
            uuid: None,
            built_in: true,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 1800.0,
                h: 1169.0,
            },
            pixels: [3600, 2338],
            rotation: 0.0,
        },
        Display {
            id: 2,
            uuid: None,
            built_in: false,
            rect: Rect {
                x: 1800.0,
                y: 0.0,
                w: 1920.0,
                h: 1080.0,
            },
            pixels: [1920, 1080],
            rotation: 0.0,
        },
    ]
}

#[test]
fn collects_and_sorts_cross_display_os_modals_while_ignoring_nc_and_ordinary_apps() {
    let displays = test_displays();
    let windows = vec![
        Window {
            id: 10,
            pid: 900,
            layer: 23,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 1800.0,
                h: 1169.0,
            },
            alpha: 1.0,
            title: None,
            owner_name: Some("NotificationCenter".into()),
        },
        Window {
            id: 20,
            pid: 500,
            layer: 8,
            rect: Rect {
                x: 2000.0,
                y: 300.0,
                w: 420.0,
                h: 220.0,
            },
            alpha: 1.0,
            title: Some("Blender".into()),
            owner_name: Some("CoreServicesUIAgent".into()),
        },
        Window {
            id: 30,
            pid: 600,
            layer: 1000,
            rect: Rect {
                x: 600.0,
                y: 300.0,
                w: 440.0,
                h: 240.0,
            },
            alpha: 1.0,
            title: Some("Touch ID".into()),
            owner_name: Some("SecurityAgent".into()),
        },
        Window {
            id: 40,
            pid: 700,
            layer: 0,
            rect: Rect {
                x: 100.0,
                y: 100.0,
                w: 800.0,
                h: 600.0,
            },
            alpha: 1.0,
            title: Some("Krita".into()),
            owner_name: Some("Krita".into()),
        },
    ];
    let mut env = StubEnv::new(&displays);
    env.exec_paths.insert(
        900,
        "/System/Library/CoreServices/NotificationCenter.app/Contents/MacOS/NotificationCenter"
            .into(),
    );
    env.same_uid.insert(500, true);
    env.exec_paths.insert(
        500,
        "/System/Library/CoreServices/CoreServicesUIAgent.app/Contents/MacOS/CoreServicesUIAgent"
            .into(),
    );
    // SecurityAgent runs under foreign `_securityagent` UID 92: allowed as core system daemon,
    // with raw title redacted (`None`) because non-console UID.
    env.same_uid.insert(600, false);
    env.exec_paths.insert(
        600,
        "/System/Library/Frameworks/Security.framework/Versions/A/MachServices/SecurityAgent.bundle/Contents/MacOS/SecurityAgent"
            .into(),
    );
    env.same_uid.insert(700, true);
    env.exec_paths
        .insert(700, "/Applications/krita.app/Contents/MacOS/krita".into());

    let modals = collect_desktop_system_modals_from_windows(&windows, Some(&displays), 1, &mut env);
    assert_eq!(modals.len(), 2);
    // ProtectedSecurityModal (requires_human_action=true) sorts before DismissibleOsDialog.
    assert_eq!(modals[0].owner_name, "SecurityAgent");
    assert!(modals[0].requires_human_action);
    assert_eq!(modals[0].title, None);
    assert_eq!(modals[0].display.as_ref().unwrap().id, 1);

    assert_eq!(modals[1].owner_name, "CoreServicesUIAgent");
    assert!(!modals[1].requires_human_action);
    assert_eq!(modals[1].title.as_deref(), Some("Blender"));
    assert!(modals[1].semantic_only);
    assert_eq!(modals[1].display.as_ref().unwrap().id, 2);
    assert!(!modals[1].display.as_ref().unwrap().built_in);
}

#[test]
fn excludes_wechat_wxwork_foreign_uid_and_unreadable_owners_before_classification() {
    let displays = test_displays();
    let rect = Rect {
        x: 200.0,
        y: 200.0,
        w: 420.0,
        h: 260.0,
    };
    let windows = vec![
        // 1. WeChat matched by CG owner_name with elevated layer + "登录" auth title
        Window {
            id: 101,
            pid: 1001,
            layer: 12,
            rect,
            alpha: 1.0,
            title: Some("微信登录".into()),
            owner_name: Some("WeChat".into()),
        },
        // 2. WXWork with missing CG owner_name, matched via bundle_id / exec_path
        Window {
            id: 102,
            pid: 1002,
            layer: 10,
            rect,
            alpha: 1.0,
            title: Some("密码验证".into()),
            owner_name: None,
        },
        // 3. Spoofed explicit owner_name on WeCom executable path
        Window {
            id: 103,
            pid: 1003,
            layer: 10,
            rect,
            alpha: 1.0,
            title: Some("Sign In".into()),
            owner_name: Some("CoreServicesUIAgent".into()),
        },
        // 4. Foreign-UID ordinary app with elevated layer + auth title
        Window {
            id: 104,
            pid: 1004,
            layer: 10,
            rect,
            alpha: 1.0,
            title: Some("Enter Password".into()),
            owner_name: Some("OtherUserApp".into()),
        },
        // 5. Same-UID process with unreadable owner_name AND localized_name -> must NEVER emit "unknown" or leak title
        Window {
            id: 105,
            pid: 1005,
            layer: 10,
            rect,
            alpha: 1.0,
            title: Some("Sensitive Keychain Password".into()),
            owner_name: None,
        },
        // 6. Same-UID process with unreadable exec_path -> fail closed
        Window {
            id: 106,
            pid: 1006,
            layer: 10,
            rect,
            alpha: 1.0,
            title: Some("Two-Factor Verification Code".into()),
            owner_name: Some("UnverifiedHelper".into()),
        },
        // 7. Spoofed SecurityAgent with non-Apple exec path under foreign UID -> fail closed
        Window {
            id: 107,
            pid: 1007,
            layer: 1000,
            rect,
            alpha: 1.0,
            title: Some("Authenticate".into()),
            owner_name: Some("SecurityAgent".into()),
        },
        // 8. Missing CG owner_name even when `localized` basename is populated -> fail closed
        //    (AUDIT-20261213-026 P1-4: never leak raw title via localized fallback).
        Window {
            id: 108,
            pid: 1008,
            layer: 12,
            rect,
            alpha: 1.0,
            title: Some("Private Account Password".into()),
            owner_name: None,
        },
    ];
    let mut env = StubEnv::new(&displays);
    // 1001: WeChat
    env.same_uid.insert(1001, true);
    env.exec_paths.insert(
        1001,
        "/Applications/WeChat.app/Contents/MacOS/WeChat".into(),
    );
    // 1002: WXWork via bundle_id/path
    env.same_uid.insert(1002, true);
    env.exec_paths.insert(
        1002,
        "/Applications/企业微信.app/Contents/MacOS/WXWork".into(),
    );
    env.app_ids.insert(
        1002,
        (
            Some("企业微信".into()),
            Some("com.tencent.WeWorkMac".into()),
        ),
    );
    // 1003: Spoofed CoreServicesUIAgent on WeCom binary
    env.same_uid.insert(1003, true);
    env.exec_paths
        .insert(1003, "/Applications/WeCom.app/Contents/MacOS/WeCom".into());
    // 1004: Foreign UID app
    env.same_uid.insert(1004, false);
    env.exec_paths.insert(
        1004,
        "/Applications/OtherUserApp.app/Contents/MacOS/OtherUserApp".into(),
    );
    // 1005: Same UID, readable exec path, missing owner & localized name
    env.same_uid.insert(1005, true);
    env.exec_paths
        .insert(1005, "/usr/local/bin/unnamed-helper".into());
    // 1006: Same UID, unreadable exec_path (absent from map)
    env.same_uid.insert(1006, true);
    // 1007: Spoofed SecurityAgent with non-Apple binary
    env.same_uid.insert(1007, false);
    env.exec_paths
        .insert(1007, "/tmp/fake-securityagent".into());
    // 1008: Same UID + readable exec_path + localized basename, but CG owner_name is None
    env.same_uid.insert(1008, true);
    env.exec_paths
        .insert(1008, "/usr/local/bin/helper-agent".into());
    env.app_ids
        .insert(1008, (Some("helper-agent".into()), None));

    let modals = collect_desktop_system_modals_from_windows(&windows, Some(&displays), 1, &mut env);
    assert!(
        modals.is_empty(),
        "excluded/foreign-UID/unreadable-owner windows must produce 0 modals, got: {modals:?}"
    );
}

#[test]
fn allows_security_agent_under_eperm_with_redacted_title() {
    let displays = test_displays();
    let windows = vec![Window {
        id: 201,
        pid: 9200,
        layer: 1000,
        rect: Rect {
            x: 600.0,
            y: 300.0,
            w: 440.0,
            h: 240.0,
        },
        alpha: 1.0,
        title: Some("Touch ID or Enter Password".into()),
        owner_name: Some("SecurityAgent".into()),
    }];
    // SecurityAgent (UID 92): same_uid=false, proc_pidpath EPERM -> exec_path=None.
    let mut env = StubEnv::new(&displays);
    let modals = collect_desktop_system_modals_from_windows(&windows, Some(&displays), 1, &mut env);
    assert_eq!(modals.len(), 1);
    assert_eq!(modals[0].owner_name, "SecurityAgent");
    assert!(modals[0].requires_human_action);
    assert_eq!(modals[0].title, None);
}
