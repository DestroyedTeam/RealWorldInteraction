use super::*;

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
        memory_bytes: None,
        rect,
    }
}

#[test]
fn z_order_occlusion_detects_system_modal_and_ignores_windows_behind_target() {
    let target = Rect {
        x: 100.0,
        y: 100.0,
        w: 1000.0,
        h: 800.0,
    };
    let rows = vec![
        row(
            1,
            10,
            Some("Control Center"),
            None,
            25,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 1512.0,
                h: 32.0,
            },
        ),
        row(
            2,
            999,
            Some("RWI Agent"),
            Some("Pointer Feedback"),
            1000,
            Rect {
                x: 200.0,
                y: 200.0,
                w: 24.0,
                h: 24.0,
            },
        ),
        row(
            7414,
            1505,
            Some("UserNotificationCenter"),
            Some("Notification"),
            1000,
            Rect {
                x: 400.0,
                y: 300.0,
                w: 300.0,
                h: 200.0,
            },
        ),
        row(
            50,
            200,
            Some("Finder"),
            Some("Desktop"),
            0,
            Rect {
                x: 1200.0,
                y: 100.0,
                w: 300.0,
                h: 300.0,
            },
        ),
        row(100, 500, Some("Krita"), Some("canvas.png"), 0, target),
        row(
            200,
            600,
            Some("Safari"),
            Some("Behind"),
            0,
            Rect {
                x: 150.0,
                y: 150.0,
                w: 800.0,
                h: 600.0,
            },
        ),
    ];
    let summary = analyze_occlusion(100, 500, target, &rows, 999).unwrap();
    assert!(summary.window_occluded);
    assert!(summary.system_modal_present);
    assert_eq!(summary.total_occluding_windows, 1);
    assert_eq!(summary.occluding_windows.len(), 1);
    let modal = &summary.occluding_windows[0];
    assert_eq!(modal.window, "cgwindow:7414");
    assert_eq!(modal.pid, 1505);
    assert_eq!(modal.owner_name.as_deref(), Some("UserNotificationCenter"));
    assert!(modal.system_modal_likely);
    assert_eq!(
        modal.interruption_class,
        InterruptionClass::ProtectedSecurityModal
    );
    assert!(modal.requires_human_action);
    assert!(!modal.same_pid);
    assert_eq!(modal.overlap_bounds, [400.0, 300.0, 300.0, 200.0]);
    assert!((modal.overlap_ratio - 0.075).abs() < 1e-6);
}

#[test]
fn missing_target_returns_none_instead_of_claiming_unoccluded() {
    let target = Rect {
        x: 0.0,
        y: 0.0,
        w: 500.0,
        h: 400.0,
    };
    let rows = vec![row(1, 10, Some("Finder"), None, 0, target)];
    assert!(analyze_occlusion(999, 500, target, &rows, 1).is_none());
}

#[test]
fn unoccluded_target_and_cap_of_five_occluders_work_cleanly() {
    let target = Rect {
        x: 0.0,
        y: 0.0,
        w: 500.0,
        h: 400.0,
    };
    let clean = analyze_occlusion(
        10,
        50,
        target,
        &[row(10, 50, Some("Krita"), None, 0, target)],
        1,
    )
    .unwrap();
    assert!(!clean.window_occluded);
    assert!(!clean.system_modal_present);
    assert!(clean.occluding_windows.is_empty());
    assert!(clean.owned_popups.is_empty());

    let mut stacked: Vec<_> = (1..=8)
        .map(|i| {
            row(
                i,
                100 + i,
                Some("App"),
                Some("Over"),
                0,
                Rect {
                    x: 10.0,
                    y: 10.0,
                    w: 100.0,
                    h: 100.0,
                },
            )
        })
        .collect();
    stacked.push(row(99, 50, Some("Krita"), None, 0, target));
    let crowded = analyze_occlusion(99, 50, target, &stacked, 1).unwrap();
    assert!(crowded.window_occluded);
    assert_eq!(crowded.total_occluding_windows, 8);
    assert_eq!(crowded.occluding_windows.len(), MAX_OCCLUDING_WINDOWS);
}

#[test]
fn top_windows_surfaces_security_agent_for_foreground_diagnostics() {
    let rows = vec![
        row(
            1,
            10,
            Some("Window Server"),
            None,
            0,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 1512.0,
                h: 982.0,
            },
        ),
        row(
            7414,
            1505,
            Some("SecurityAgent"),
            Some("Authentication"),
            1000,
            Rect {
                x: 400.0,
                y: 300.0,
                w: 420.0,
                h: 220.0,
            },
        ),
        row(
            100,
            500,
            Some("Photoshop"),
            Some("Doc"),
            0,
            Rect {
                x: 50.0,
                y: 50.0,
                w: 1200.0,
                h: 800.0,
            },
        ),
    ];
    let top = analyze_top_windows(&rows, 999);
    assert_eq!(top.len(), 2);
    assert_eq!(top[0]["owner_name"], "SecurityAgent");
    assert_eq!(top[0]["system_modal_likely"], true);
    assert_eq!(top[0]["interruption_class"], "protected_security_modal");
    assert_eq!(top[0]["requires_human_action"], true);
    assert_eq!(top[1]["owner_name"], "Photoshop");
    assert_eq!(top[1]["system_modal_likely"], false);
    assert_eq!(top[1]["interruption_class"], "ordinary_app_interruption");
    assert_eq!(top[1]["requires_human_action"], false);
}

#[test]
fn classifies_apple_id_keychain_and_surfaces_non_overlapping_owned_popups() {
    let apple_id_alert = row(
        901,
        88,
        Some("FollowUpUI"),
        Some("Apple ID Sign In Requested"),
        8,
        Rect {
            x: 500.0,
            y: 240.0,
            w: 420.0,
            h: 280.0,
        },
    );
    assert_eq!(
        classify_interruption(&apple_id_alert, Some(500), None),
        InterruptionClass::ProtectedSecurityModal
    );

    let cn_keychain = row(
        902,
        89,
        Some("CoreServicesUIAgent"),
        Some("钥匙串访问请求权限"),
        8,
        Rect {
            x: 500.0,
            y: 240.0,
            w: 420.0,
            h: 220.0,
        },
    );
    assert_eq!(
        classify_interruption(&cn_keychain, Some(500), None),
        InterruptionClass::ProtectedSecurityModal
    );

    let ordinary_followup = row(
        903,
        90,
        Some("FollowUpUI"),
        Some("macOS Software Update Ready"),
        8,
        Rect {
            x: 500.0,
            y: 240.0,
            w: 420.0,
            h: 180.0,
        },
    );
    assert_eq!(
        classify_interruption(&ordinary_followup, Some(500), None),
        InterruptionClass::DismissibleOsDialog
    );

    // Krita on Display 3 pops PNG export dialog on Display 1 (non-overlapping same PID!).
    let target = Rect {
        x: 1824.0,
        y: 32.0,
        w: 1200.0,
        h: 786.0,
    };
    let rows = vec![
        row(
            13907,
            500,
            Some("Krita"),
            Some("PNG image"),
            0,
            Rect {
                x: 640.0,
                y: 320.0,
                w: 514.0,
                h: 455.0,
            },
        ),
        row(13777, 500, Some("Krita"), Some("canvas.png"), 0, target),
    ];
    let summary = analyze_occlusion(13777, 500, target, &rows, 999).unwrap();
    assert!(!summary.window_occluded);
    assert_eq!(summary.owned_popups.len(), 1);
    assert_eq!(summary.owned_popups[0].window, "cgwindow:13907");
    assert_eq!(summary.owned_popups[0].title.as_deref(), Some("PNG image"));
    assert!(!summary.owned_popups[0].overlaps_target);
    let mut payload = json!({});
    summary.apply_to(&mut payload);
    assert_eq!(payload["owned_popups"][0]["window"], "cgwindow:13907");
}

#[test]
fn classifies_powerbox_save_panel_same_pid_sheets_and_osascript_alerts() {
    let rect = Rect {
        x: 400.0,
        y: 200.0,
        w: 420.0,
        h: 240.0,
    };
    let same_pid_save = row(16790, 500, Some("TextEdit"), Some("Save"), 0, rect);
    assert_eq!(
        classify_interruption(&same_pid_save, Some(500), None),
        InterruptionClass::DismissibleOsDialog
    );
    let same_pid_unsaved = row(
        16791,
        500,
        Some("krita"),
        Some("Save changes to document?"),
        0,
        rect,
    );
    assert_eq!(
        classify_interruption(&same_pid_unsaved, Some(500), None),
        InterruptionClass::DismissibleOsDialog
    );
    let normal_doc = row(
        16792,
        500,
        Some("TextEdit"),
        Some("my_save_notes.txt"),
        0,
        rect,
    );
    assert_eq!(
        classify_interruption(&normal_doc, Some(500), None),
        InterruptionClass::OrdinaryAppInterruption
    );
    let xpc_panel = row(
        16793,
        610,
        Some("Open and Save Panel Service (TextEdit)"),
        Some("Save"),
        0,
        rect,
    );
    assert_eq!(
        classify_interruption(&xpc_panel, Some(500), None),
        InterruptionClass::DismissibleOsDialog
    );
    // Cross-process osascript OS alert window.
    let osascript_alert = row(16797, 700, Some("osascript"), Some(""), 0, rect);
    assert_eq!(
        classify_interruption(&osascript_alert, Some(500), None),
        InterruptionClass::DismissibleOsDialog
    );
    // Security auth title on same-PID or XPC panel still escalates to ProtectedSecurityModal.
    let auth_panel = row(
        16798,
        500,
        Some("TextEdit"),
        Some("Keychain Password Required"),
        0,
        rect,
    );
    assert_eq!(
        classify_interruption(&auth_panel, Some(500), None),
        InterruptionClass::ProtectedSecurityModal
    );
}

#[test]
fn sixth_security_modal_beyond_cap_still_wins_top_interrupter() {
    let target = Rect {
        x: 0.0,
        y: 0.0,
        w: 1000.0,
        h: 800.0,
    };
    let overlap = Rect {
        x: 100.0,
        y: 100.0,
        w: 400.0,
        h: 300.0,
    };
    let mut rows = Vec::new();
    for i in 0..5u32 {
        rows.push(row(
            100 + i,
            200 + i,
            Some("OrdinaryApp"),
            Some("Doc"),
            0,
            overlap,
        ));
    }
    // 6th occluding window (past MAX_OCCLUDING_WINDOWS=5) is a ProtectedSecurityModal.
    rows.push(row(
        999,
        888,
        Some("SecurityAgent"),
        Some("Touch ID or Password"),
        8,
        overlap,
    ));
    rows.push(row(500, 500, Some("TargetApp"), Some("Main"), 0, target));
    let summary = analyze_occlusion(500, 500, target, &rows, 1).unwrap();
    assert_eq!(
        summary.primary_interruption,
        Some(InterruptionClass::ProtectedSecurityModal)
    );
    let mut out = json!({});
    summary.apply_to(&mut out);
    assert_eq!(
        out["interruption"]["primary_class"],
        "protected_security_modal"
    );
    assert_eq!(
        out["interruption"]["top_interrupter"]["interruption_class"],
        "protected_security_modal"
    );
    assert_eq!(
        out["interruption"]["top_interrupter"]["window"],
        "cgwindow:999"
    );
}

#[test]
fn verified_system_menubar_agent_and_dock_chrome_are_ignored_while_spoofs_and_titled_fail_closed() {
    let full_notch = Rect {
        x: 0.0,
        y: 0.0,
        w: 1512.0,
        h: 993.0,
    };
    let target = Rect {
        x: 80.0,
        y: 80.0,
        w: 900.0,
        h: 700.0,
    };
    let resolver = |pid: u32| -> Option<String> {
        match pid {
            824 => Some(MACOS_MENUBAR_AGENT_PATH.to_owned()),
            412 => Some(MACOS_DOCK_PATH.to_owned()),
            848 => Some(MACOS_NOTIFICATION_CENTER_PATH.to_owned()),
            9001 => Some("/Applications/FakeMenuBarAgent.app/Contents/MacOS/MenuBarAgent".into()),
            9002 => None,
            _ => Some("/Applications/Safari.app/Contents/MacOS/Safari".into()),
        }
    };
    let mk = |id, pid, owner, title, layer, mem| {
        let mut w = row(id, pid, Some(owner), title, layer, full_notch);
        w.memory_bytes = mem;
        w
    };

    // 1. Positive: authentic MenuBarAgent (layer 26), Dock (layer 20), and unbacked
    //    NotificationCenter host shell (layer 23, memory=2448) must NOT trigger occlusion.
    let authentic_rows = vec![
        mk(10, 824, "MenuBarAgent", None, 26, None),
        mk(11, 824, "MenuBarAgent", Some("   "), 26, None),
        mk(12, 412, "Dock", None, 20, None),
        mk(13, 412, "Dock", Some(""), 20, None),
        mk(
            14,
            848,
            "Notification Centre",
            Some("Notification Center"),
            23,
            Some(2448),
        ),
        row(500, 500, Some("Notes"), Some("Draft"), 0, target),
    ];
    let summary =
        analyze_occlusion_with_resolver(500, 500, target, &authentic_rows, 1, &resolver).unwrap();
    assert!(!summary.window_occluded && !summary.system_modal_present);
    assert!(summary.occluding_windows.is_empty());
    let top = analyze_top_windows_with_resolver(&authentic_rows, 1, &resolver);
    assert_eq!(top.len(), 1);
    assert_eq!(top[0]["owner_name"], "Notes");

    // 2. Negative fail-closed matrix: spoofed paths, unreadable proc_pidpath (None),
    //    non-empty/auth titles, wrong layers, or rendered/unknown-memory NC stay occluded.
    use InterruptionClass::{DismissibleOsDialog as Dialog, ProtectedSecurityModal as Security};
    for (label, candidate, expected_class) in [
        (
            "spoof_menubar",
            mk(20, 9001, "MenuBarAgent", None, 26, None),
            Dialog,
        ),
        (
            "none_menubar",
            mk(21, 9002, "MenuBarAgent", None, 26, None),
            Dialog,
        ),
        ("none_dock", mk(22, 9002, "Dock", None, 20, None), Dialog),
        (
            "titled_menubar",
            mk(23, 824, "MenuBarAgent", Some("Menu Alert"), 26, None),
            Dialog,
        ),
        (
            "auth_menubar",
            mk(24, 824, "MenuBarAgent", Some("Keychain Password"), 26, None),
            Security,
        ),
        (
            "titled_dock",
            mk(25, 412, "Dock", Some("Confirm"), 20, None),
            Dialog,
        ),
        (
            "menubar_layer20",
            mk(26, 824, "MenuBarAgent", None, 20, None),
            Dialog,
        ),
        ("dock_layer26", mk(27, 412, "Dock", None, 26, None), Dialog),
        (
            "nc_rendered",
            mk(
                28,
                848,
                "Notification Centre",
                Some("Notification Center"),
                23,
                Some(524_288),
            ),
            Dialog,
        ),
        (
            "nc_none_mem",
            mk(
                29,
                848,
                "Notification Centre",
                Some("Notification Center"),
                23,
                None,
            ),
            Dialog,
        ),
        (
            "spoof_nc",
            mk(
                30,
                9001,
                "Notification Centre",
                Some("Notification Center"),
                23,
                Some(2448),
            ),
            Dialog,
        ),
        (
            "auth_nc",
            mk(
                31,
                848,
                "Notification Centre",
                Some("Keychain Password"),
                23,
                Some(2448),
            ),
            Security,
        ),
    ] {
        let rows = vec![
            candidate,
            row(500, 500, Some("Notes"), Some("Draft"), 0, target),
        ];
        let res = analyze_occlusion_with_resolver(500, 500, target, &rows, 1, &resolver).unwrap();
        assert!(res.window_occluded && res.system_modal_present, "{label}");
        assert_eq!(res.primary_interruption, Some(expected_class), "{label}");
        assert_eq!(
            analyze_top_windows_with_resolver(&rows, 1, &resolver).len(),
            2,
            "{label}"
        );
    }
}
