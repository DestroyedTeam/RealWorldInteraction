use super::*;
use std::cell::Cell;

#[test]
fn classifies_chromium_browsers_electron_apps_and_excludes_native_and_wechat() {
    assert_eq!(
        classify_chromium_electron_app("Google Chrome"),
        Some(ChromiumAxMode::ChromiumBrowser)
    );
    assert_eq!(
        classify_chromium_electron_app("Chrome"),
        Some(ChromiumAxMode::ChromiumBrowser)
    );
    assert_eq!(
        classify_chromium_electron_app("Edge"),
        Some(ChromiumAxMode::ChromiumBrowser)
    );
    assert_eq!(
        classify_chromium_electron_app("Microsoft Edge"),
        Some(ChromiumAxMode::ChromiumBrowser)
    );
    assert_eq!(
        classify_chromium_electron_app("Arc"),
        Some(ChromiumAxMode::ChromiumBrowser)
    );
    assert_eq!(
        classify_chromium_electron_app("Visual Studio Code"),
        Some(ChromiumAxMode::ElectronApp)
    );
    assert_eq!(
        classify_chromium_electron_app("Code"),
        Some(ChromiumAxMode::ElectronApp)
    );
    assert_eq!(
        classify_chromium_electron_app("Cursor"),
        Some(ChromiumAxMode::ElectronApp)
    );
    assert_eq!(
        classify_chromium_electron_app("Obsidian"),
        Some(ChromiumAxMode::ElectronApp)
    );
    for excluded in [
        "",
        "Finder",
        "Safari",
        "TextEdit",
        "Krita",
        "Clock",
        "Calculator",
        "Preview",
        "Dictionary",
        "Microsoft Excel",
        "Zed",
        "WeChat",
        "微信",
        "Weixin",
        "WXWork",
        "WeWork",
        "WeWorkMac",
        "WeCom",
        "企业微信",
        "企業微信",
    ] {
        assert_eq!(
            classify_chromium_electron_app(excluded),
            None,
            "must not classify {excluded} as Chromium/Electron"
        );
    }
}

#[test]
fn ax_set_accepted_handles_success_and_not_implemented_only() {
    assert!(ax_set_accepted(0));
    assert!(ax_set_accepted(AX_ERROR_NOT_IMPLEMENTED));
    assert!(!ax_set_accepted(-25204));
    assert!(!ax_set_accepted(-25211));
}

#[test]
fn activation_state_retries_unverified_until_bound_and_stops_when_verified() {
    assert!(should_attempt_activation(999_001, "999001:100:1"));
    record_activation_result(999_001, "999001:100:1", false, None);
    assert!(should_attempt_activation(999_001, "999001:100:1"));
    record_activation_result(999_001, "999001:100:1", true, None);
    assert!(!should_attempt_activation(999_001, "999001:100:1"));
    // New process epoch starts fresh.
    assert!(should_attempt_activation(999_001, "999001:200:2"));
    // Permanently unverified stops after MAX_ACTIVATION_ATTEMPTS.
    for _ in 0..MAX_ACTIVATION_ATTEMPTS {
        record_activation_result(999_002, "999002:300:1", false, None);
    }
    assert!(!should_attempt_activation(999_002, "999002:300:1"));
}

#[test]
fn cold_action_readiness_gate_fast_paths_warm_waits_once_and_honors_cancellation() {
    // 1. Untracked (native AppKit/SwiftUI) or warm (cold_activated_at = None) processes: 0ms.
    record_activation_result(999_101, "999101:1:1", true, None);
    assert!(wait_for_cold_action_readiness(999_101, "999101:1:1").is_ok());
    assert!(wait_for_cold_action_readiness(999_102, "999102:1:1").is_ok());

    // 2. Pure bounded wait helper: steps by poll_step until ready_window elapses, then stops.
    let elapsed_ms = Cell::new(0u64);
    let sleeps = Cell::new(0usize);
    let checks = Cell::new(0usize);
    let ready = wait_until_cold_action_ready(
        Duration::from_millis(120),
        Duration::from_millis(50),
        || Duration::from_millis(elapsed_ms.get()),
        |d| {
            sleeps.set(sleeps.get() + 1);
            elapsed_ms.set(elapsed_ms.get() + d.as_millis() as u64);
        },
        || {
            checks.set(checks.get() + 1);
            Ok(None)
        },
    )
    .unwrap();
    assert!(ready);
    assert_eq!(sleeps.get(), 3); // 50ms + 50ms + 20ms
    assert_eq!(checks.get(), 4); // 3 before sleeps + 1 final check before Ok
    assert_eq!(elapsed_ms.get(), 120);

    // 3. Already-elapsed cold activation does 0 sleeps and 1 final budget check.
    let sleeps_after = Cell::new(0usize);
    let ready_now = wait_until_cold_action_ready(
        Duration::from_millis(120),
        Duration::from_millis(50),
        || Duration::from_millis(250),
        |_| sleeps_after.set(sleeps_after.get() + 1),
        || Ok(None),
    )
    .unwrap();
    assert!(ready_now);
    assert_eq!(sleeps_after.get(), 0);

    // 4. Cancellation checkpoint aborts immediately without sleeping.
    let sleeps_cancel = Cell::new(0usize);
    let err = wait_until_cold_action_ready(
        Duration::from_millis(2300),
        Duration::from_millis(50),
        || Duration::from_millis(10),
        |_| sleeps_cancel.set(sleeps_cancel.get() + 1),
        || Err(rwi_core::fault("operation_cancelled", "cancelled")),
    )
    .unwrap_err();
    assert_eq!(err.code, "operation_cancelled");
    assert_eq!(sleeps_cancel.get(), 0);

    // 5. Real cache entry with already-elapsed cold_activated_at clears itself once (at-most-once).
    let old = Instant::now() - Duration::from_millis(COLD_ACTION_READY_MS + 10);
    record_activation_result(999_103, "999103:1:1", true, Some(old));
    assert!(cold_activated_at_for(999_103, "999103:1:1").is_some());
    assert!(wait_for_cold_action_readiness(999_103, "999103:1:1").is_ok());
    assert!(cold_activated_at_for(999_103, "999103:1:1").is_none());
}

#[test]
fn cold_action_readiness_enforces_cooperative_dispatch_budget_and_preserves_marker_on_expiry() {
    // 1. Expired lease fails immediately with 0 sleeps and preserves cold_activated_at (B1).
    let fresh = Instant::now();
    record_activation_result(999_201, "999201:1:1", true, Some(fresh));
    let started = Instant::now();
    let expired_err = rwi_core::operation::with_dispatch_deadline(
        Instant::now() - Duration::from_millis(5),
        || wait_for_cold_action_readiness(999_201, "999201:1:1"),
    )
    .unwrap_err();
    assert_eq!(expired_err.code, "lease_expired_during_dispatch");
    assert!(started.elapsed() < Duration::from_millis(50));
    assert!(
        cold_activated_at_for(999_201, "999201:1:1").is_some(),
        "expired lease must never clear cold_activated_at"
    );

    // 2. Short lease clamps every sleep slice to remaining budget and stops on expiry without overshoot.
    let elapsed_ms = Cell::new(0u64);
    let lease_ms = 85u64;
    let sleep_slices = std::cell::RefCell::new(Vec::<u64>::new());
    let clamp_err = wait_until_cold_action_ready(
        Duration::from_millis(2300),
        Duration::from_millis(50),
        || Duration::from_millis(elapsed_ms.get()),
        |d| {
            let ms = d.as_millis() as u64;
            sleep_slices.borrow_mut().push(ms);
            elapsed_ms.set(elapsed_ms.get() + ms);
        },
        || match lease_ms.checked_sub(elapsed_ms.get()).filter(|&r| r > 0) {
            Some(r) => Ok(Some(Duration::from_millis(r))),
            None => Err(rwi_core::fault("lease_expired_during_dispatch", "expired")),
        },
    )
    .unwrap_err();
    assert_eq!(clamp_err.code, "lease_expired_during_dispatch");
    assert_eq!(*sleep_slices.borrow(), vec![50, 35]);

    // Real wall-clock short lease (75ms) aborts promptly without sleeping 2300ms or clearing marker.
    record_activation_result(999_202, "999202:1:1", true, Some(Instant::now()));
    let short_start = Instant::now();
    let short_err = rwi_core::operation::with_dispatch_deadline(
        Instant::now() + Duration::from_millis(75),
        || wait_for_cold_action_readiness(999_202, "999202:1:1"),
    )
    .unwrap_err();
    assert_eq!(short_err.code, "lease_expired_during_dispatch");
    assert!(short_start.elapsed() < Duration::from_millis(250));
    assert!(cold_activated_at_for(999_202, "999202:1:1").is_some());

    // 3. Outside any cooperative lease, live_dispatch_budget falls back cleanly to checkpoint
    //    with exact stage "macos_chromium_ax_action_ready", and cancelled wait_for_cold_action_readiness
    //    aborts immediately without clearing cold_activated_at.
    assert_eq!(live_dispatch_budget().unwrap(), None);
    let registry = rwi_core::operation::Registry::default();
    let op = registry.begin(Some("cold-ax-cancel-test".into())).unwrap();
    assert_eq!(
        rwi_core::operation::run(&op, live_dispatch_budget).unwrap(),
        None
    );
    assert_eq!(op.status().stage, "macos_chromium_ax_action_ready");
    record_activation_result(999_203, "999203:1:1", true, Some(Instant::now()));
    let _ = registry.get("cold-ax-cancel-test", true).unwrap();
    let cancel_err = rwi_core::operation::run(&op, || {
        wait_for_cold_action_readiness(999_203, "999203:1:1")
    })
    .unwrap_err();
    assert_eq!(cancel_err.code, "operation_cancelled");
    assert!(
        cold_activated_at_for(999_203, "999203:1:1").is_some(),
        "cancelled wait_for_cold_action_readiness must preserve cold_activated_at"
    );
}

#[test]
fn bundle_framework_classifier_detects_flutter_electron_and_excludes_wechat() {
    let base = std::env::temp_dir().join(format!("rwi-bundle-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    let flutter_exec = base.join("DemoFlutter.app/Contents/MacOS/DemoFlutter");
    std::fs::create_dir_all(
        base.join("DemoFlutter.app/Contents/Frameworks/FlutterMacOS.framework"),
    )
    .unwrap();
    assert_eq!(
        classify_executable_bundle_path(&flutter_exec),
        Some(ChromiumAxMode::FlutterApp)
    );

    let electron_exec = base.join("CustomReact.app/Contents/MacOS/CustomReact");
    std::fs::create_dir_all(
        base.join("CustomReact.app/Contents/Frameworks/Electron Framework.framework"),
    )
    .unwrap();
    assert_eq!(
        classify_executable_bundle_path(&electron_exec),
        Some(ChromiumAxMode::ElectronApp)
    );

    let wechat_exec = base.join("WeChat.app/Contents/MacOS/WeChat");
    std::fs::create_dir_all(
        base.join("WeChat.app/Contents/Frameworks/Electron Framework.framework"),
    )
    .unwrap();
    assert_eq!(classify_executable_bundle_path(&wechat_exec), None);

    let native_exec = base.join("NativeSwift.app/Contents/MacOS/NativeSwift");
    std::fs::create_dir_all(base.join("NativeSwift.app/Contents/Frameworks")).unwrap();
    assert_eq!(classify_executable_bundle_path(&native_exec), None);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn classify_process_for_ax_is_fail_closed_and_checks_exec_path_and_bundle_id_before_title() {
    // Missing executable path (proc_pidpath failed) MUST fail closed even for Chrome title.
    assert_eq!(
        classify_process_for_ax(
            None,
            Some("com.google.Chrome"),
            Some("Google Chrome"),
            "Google Chrome"
        ),
        None
    );
    assert!(
        precheck_process_allowed(None, Some("com.google.Chrome"), Some("Google Chrome")).is_none()
    );
    // Spoofed Chrome/Electron titles on WeChat, WeWork, or WeCom executables/bundle IDs MUST be excluded.
    assert_eq!(
        classify_process_for_ax(
            Some(Path::new("/Applications/WeChat.app/Contents/MacOS/WeChat")),
            Some("com.tencent.xinWeChat"),
            Some("WeChat"),
            "Google Chrome"
        ),
        None
    );
    assert_eq!(
        classify_process_for_ax(
            Some(Path::new("/Applications/WeCom.app/Contents/MacOS/WeCom")),
            Some("com.tencent.WeWorkMac"),
            Some("WeCom"),
            "Google Chrome"
        ),
        None
    );
    // Bundle ID exclusion alone must block even with an opaque executable path and Chrome title.
    assert!(
        precheck_process_allowed(
            Some(Path::new("/tmp/custom-helper")),
            Some("com.tencent.WeWorkMac"),
            Some("Helper"),
        )
        .is_none()
    );
    assert_eq!(
        classify_process_for_ax(
            Some(Path::new("/tmp/custom-helper")),
            Some("com.tencent.xinWeChat"),
            Some("Helper"),
            "Google Chrome"
        ),
        None
    );
    assert_eq!(
        classify_process_for_ax(
            Some(Path::new(
                "/Applications/企業微信.app/Contents/MacOS/WXWork"
            )),
            None,
            Some("企業微信"),
            "Visual Studio Code"
        ),
        None
    );
    // Legitimate Chromium executable path + bundle ID + title classifies normally.
    assert_eq!(
        classify_process_for_ax(
            Some(Path::new(
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
            )),
            Some("com.google.Chrome"),
            Some("Google Chrome"),
            "Google Chrome"
        ),
        Some(ChromiumAxMode::ChromiumBrowser)
    );
}

#[test]
fn window_children_materialized_rejects_three_traffic_lights_only_and_accepts_content_tree() {
    assert!(!window_children_materialized(&[]));
    assert!(!window_children_materialized(&[
        Some("AXButton"),
        Some("AXButton"),
        Some("AXButton"),
    ]));
    assert!(!window_children_materialized(&[
        Some("AXButton"),
        None,
        Some("AXButton"),
    ]));
    assert!(window_children_materialized(&[
        Some("AXButton"),
        Some("AXButton"),
        Some("AXButton"),
        Some("AXWebArea"),
    ]));
    assert!(window_children_materialized(&[Some("AXWebArea")]));
    assert!(window_children_materialized(&[
        Some("AXButton"),
        Some("AXGroup"),
    ]));
    assert!(window_children_materialized(&[
        Some("AXButton"),
        Some("AXScrollArea"),
    ]));
}

#[test]
fn classifies_gecko_firefox_browsers_and_still_excludes_spoofed_wechat() {
    for app in [
        "Firefox",
        "Firefox Developer Edition",
        "Firefox Nightly",
        "LibreWolf",
        "Waterfox",
        "Zen Browser",
        "Zen",
        "Floorp",
    ] {
        assert_eq!(
            classify_chromium_electron_app(app),
            Some(ChromiumAxMode::GeckoBrowser),
            "expected GeckoBrowser for {app}"
        );
    }
    assert_eq!(
        classify_process_for_ax(
            Some(Path::new(
                "/Applications/Firefox.app/Contents/MacOS/firefox"
            )),
            Some("org.mozilla.firefox"),
            Some("Firefox"),
            "Mozilla Firefox"
        ),
        Some(ChromiumAxMode::GeckoBrowser)
    );
    // Spoofed Firefox title on WeChat/WeCom MUST still be excluded before any AX IPC.
    assert_eq!(
        classify_process_for_ax(
            Some(Path::new("/Applications/WeChat.app/Contents/MacOS/WeChat")),
            Some("com.tencent.xinWeChat"),
            Some("WeChat"),
            "Firefox"
        ),
        None
    );

    // XUL binary detection under <Bundle>.app/Contents/MacOS/XUL.
    let base = std::env::temp_dir().join(format!("rwi-gecko-bundle-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let xul_exec = base.join("CustomGecko.app/Contents/MacOS/custom-browser");
    std::fs::create_dir_all(base.join("CustomGecko.app/Contents/MacOS")).unwrap();
    std::fs::write(base.join("CustomGecko.app/Contents/MacOS/XUL"), b"").unwrap();
    assert_eq!(
        classify_executable_bundle_path(&xul_exec),
        Some(ChromiumAxMode::GeckoBrowser)
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn cold_settle_waits_past_600ms_until_content_materializes_and_fast_exits_when_ready() {
    let cfg = ColdSettleConfig {
        max_wait: Duration::from_millis(COLD_SETTLE_MAX_MS),
        content_wait: Duration::from_millis(COLD_SETTLE_CONTENT_WAIT_MS),
        poll_step: Duration::from_millis(50),
    };
    // 1. Immediate materialization exits with 0 sleeps.
    let sleeps = Cell::new(0usize);
    let (v, m) = settle_cold_activation(
        cfg,
        || Duration::from_millis(0),
        |_| sleeps.set(sleeps.get() + 1),
        || Ok(None),
        || true,
        || true,
    )
    .unwrap();
    assert_eq!((v, m), (true, true));
    assert_eq!(sleeps.get(), 0);

    // 2. Slow Chromium/Electron hydration at 1250ms (> old 600ms cutoff) settles cleanly.
    let elapsed_ms = Cell::new(0u64);
    let (v, m) = settle_cold_activation(
        cfg,
        || Duration::from_millis(elapsed_ms.get()),
        |d| elapsed_ms.set(elapsed_ms.get() + d.as_millis() as u64),
        || Ok(None),
        || elapsed_ms.get() >= 50,
        || elapsed_ms.get() >= 1_250,
    )
    .unwrap();
    assert_eq!((v, m), (true, true));
    assert_eq!(elapsed_ms.get(), 1_250);

    // 3. AUDIT-20261214-001 P2-2: Cancellation before first probe returns Err with 0 probes/sleeps.
    let probes = Cell::new(0usize);
    let cancel_sleeps = Cell::new(0usize);
    let err = settle_cold_activation(
        cfg,
        || Duration::from_millis(0),
        |_| cancel_sleeps.set(cancel_sleeps.get() + 1),
        || Err(rwi_core::fault("operation_cancelled", "cancelled")),
        || {
            probes.set(probes.get() + 1);
            true
        },
        || false,
    )
    .unwrap_err();
    assert_eq!(err.code, "operation_cancelled");
    assert_eq!(probes.get(), 0);
    assert_eq!(cancel_sleeps.get(), 0);

    // 4. P2-2: Sleep duration is clamped to cooperative dispatch_budget and checks after sleep.
    let clamp_elapsed = Cell::new(0u64);
    let lease_ms = 70u64;
    let slices = std::cell::RefCell::new(Vec::<u64>::new());
    let lease_err = settle_cold_activation(
        cfg,
        || Duration::from_millis(clamp_elapsed.get()),
        |d| {
            let ms = d.as_millis() as u64;
            slices.borrow_mut().push(ms);
            clamp_elapsed.set(clamp_elapsed.get() + ms);
        },
        || match lease_ms.checked_sub(clamp_elapsed.get()).filter(|&r| r > 0) {
            Some(rem) => Ok(Some(Duration::from_millis(rem))),
            None => Err(rwi_core::fault("lease_expired_during_dispatch", "expired")),
        },
        || true,
        || false,
    )
    .unwrap_err();
    assert_eq!(lease_err.code, "lease_expired_during_dispatch");
    assert_eq!(*slices.borrow(), vec![50, 20]);

    // 5. P2-2: Fast-path cache requires BOTH readback_active AND materialized children.
    assert!(fast_path_is_fully_ready(true, true));
    assert!(!fast_path_is_fully_ready(true, false));
    assert!(!fast_path_is_fully_ready(false, true));
}

#[test]
fn production_activation_decision_enforces_all_five_exclusion_fields_before_any_ax_ipc() {
    let chrome_exec = Path::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    // Baseline legitimate Chrome resolves cleanly without calling ax_title.
    let ax_called = Cell::new(false);
    assert_eq!(
        resolve_activation_mode(
            Some(chrome_exec),
            Some("com.google.Chrome"),
            Some("Google Chrome"),
            Some("Google Chrome"),
            Some("Docs - Google Chrome"),
            || {
                ax_called.set(true);
                Some("Docs".into())
            }
        ),
        Some(ChromiumAxMode::ChromiumBrowser)
    );
    assert!(!ax_called.get());

    // Even when localized_name matches Chrome, ANY of the 5 fields containing WeChat/WeCom/WXWork
    // MUST block with ZERO AX IPC (ax_title closure never called).
    let cases = [
        (
            "exec_path",
            Path::new("/Applications/WeChat.app/Contents/MacOS/WeChat"),
            Some("com.google.Chrome"),
            Some("Google Chrome"),
            Some("Google Chrome"),
            Some("Main"),
        ),
        (
            "bundle_id",
            chrome_exec,
            Some("com.tencent.WeWorkMac"),
            Some("Google Chrome"),
            Some("Google Chrome"),
            Some("Main"),
        ),
        (
            "localized_name",
            chrome_exec,
            Some("com.google.Chrome"),
            Some("企业微信"),
            Some("Google Chrome"),
            Some("Main"),
        ),
        (
            "cg_owner_name",
            chrome_exec,
            Some("com.google.Chrome"),
            Some("Google Chrome"),
            Some("WeChat"),
            Some("Main"),
        ),
        (
            "cg_title",
            chrome_exec,
            Some("com.google.Chrome"),
            Some("Google Chrome"),
            Some("Google Chrome"),
            Some("WXWork - Chat"),
        ),
    ];
    for (label, exec, bundle, loc, owner, title) in cases {
        let called = Cell::new(false);
        assert_eq!(
            resolve_activation_mode(Some(exec), bundle, loc, owner, title, || {
                called.set(true);
                Some("Google Chrome".into())
            }),
            None,
            "field {label} must exclude before mode match"
        );
        assert!(
            !called.get(),
            "field {label} must block BEFORE any AXTitle IPC"
        );
    }
}
