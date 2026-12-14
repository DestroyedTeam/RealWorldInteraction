use super::wake::is_libreoffice_vcl_wake_target;
use super::*;
use std::cell::Cell;
use std::sync::Mutex;

fn make_wake_el(id: &str, role: &str) -> rwi_core::Element {
    rwi_core::Element {
        id: id.into(),
        name: role.into(),
        role: Some(role.into()),
        enabled: Some(true),
        actions: vec![],
        point: [10.0, 10.0],
        visible: Some(true),
        occluded: Some(false),
        state_revision: None,
        selected: None,
        expanded: None,
        focused: None,
        value: None,
        value_truncated: false,
        children_truncated: false,
        description: None,
    }
}

struct MockWakeHost {
    is_window: bool,
    process_identity: Option<String>,
    window_class: Option<String>,
    window_title: Option<String>,
    dead_entries: HashSet<(usize, u32)>,
    send_result: bool,
    window_class_calls: Cell<usize>,
    send_calls: usize,
    sleep_durations: Vec<Duration>,
}

impl MockWakeHost {
    fn new(process_identity: Option<&str>, window_class: Option<&str>, send_result: bool) -> Self {
        Self {
            is_window: true,
            process_identity: process_identity.map(ToOwned::to_owned),
            window_class: window_class.map(ToOwned::to_owned),
            window_title: Some(String::new()),
            dead_entries: HashSet::new(),
            send_result,
            window_class_calls: Cell::new(0),
            send_calls: 0,
            sleep_durations: Vec::new(),
        }
    }

    fn with_dead_entry(mut self, hwnd_raw: usize, pid: u32) -> Self {
        self.dead_entries.insert((hwnd_raw, pid));
        self
    }

    fn with_title(mut self, title: &str) -> Self {
        self.window_title = Some(title.to_owned());
        self
    }

    fn with_unreadable_title(mut self) -> Self {
        self.window_title = None;
        self
    }
}

impl ChromiumWakeHost for MockWakeHost {
    fn is_window(&self) -> bool {
        self.is_window
    }

    fn process_identity(&mut self) -> Option<String> {
        self.process_identity.clone()
    }

    fn window_class(&self) -> Option<String> {
        self.window_class_calls
            .set(self.window_class_calls.get() + 1);
        self.window_class.clone()
    }

    fn window_title(&self) -> Option<String> {
        self.window_title.clone()
    }

    fn is_entry_alive(&self, hwnd_raw: usize, pid: u32) -> bool {
        !self.dead_entries.contains(&(hwnd_raw, pid))
    }

    fn send_wm_getobject(&mut self) -> bool {
        self.send_calls += 1;
        self.send_result
    }

    fn sleep(&mut self, duration: Duration) {
        self.sleep_durations.push(duration);
    }
}

#[test]
fn chromium_wake_fails_closed_when_process_identity_is_none() {
    let probes = Mutex::new(HashSet::new());
    let mut host = MockWakeHost::new(None, Some("Chrome_WidgetWin_1"), true);
    assert!(!run_chromium_uia_wake(
        &probes, 0x1001, 4242, "ep1", &mut host
    ));
    assert_eq!(host.window_class_calls.get(), 0);
    assert_eq!(host.send_calls, 0);
    assert!(host.sleep_durations.is_empty());
    assert!(probes.lock().unwrap().is_empty());
}

#[test]
fn chromium_wake_blocks_all_wechat_wework_wecom_variants_before_sending_message() {
    let probes = Mutex::new(HashSet::new());
    let excluded = [
        "WeChat.exe",
        "WeChatAppEx.exe",
        "Weixin.exe",
        "WXWork.exe",
        "WXWorkWeb.exe",
        "WeWork.exe",
        "WeCom.exe",
        "微信",
        "微信.exe",
        "企业微信",
        "企业微信.exe",
        "企業微信",
        "企業微信.exe",
        r"C:\Program Files\Tencent\WeCom\WeCom.exe",
        r"C:\Program Files (x86)\Tencent\WeChat\WeChat.exe",
        "   ",
    ];
    for (idx, proc_name) in excluded.into_iter().enumerate() {
        let mut host = MockWakeHost::new(Some(proc_name), Some("Chrome_WidgetWin_1"), true);
        assert!(
            !run_chromium_uia_wake(&probes, 0x2000 + idx, 5000 + idx as u32, "ep1", &mut host),
            "must block excluded process: {proc_name}"
        );
        assert_eq!(
            host.window_class_calls.get(),
            0,
            "must fail closed before GetClassNameW for {proc_name}"
        );
        assert_eq!(
            host.send_calls, 0,
            "must never send WM_GETOBJECT to {proc_name}"
        );
        assert!(
            host.sleep_durations.is_empty(),
            "must never sleep for {proc_name}"
        );
    }
    assert!(probes.lock().unwrap().is_empty());
}

#[test]
fn chromium_wake_failed_or_timed_out_send_skips_sleep_and_returns_false() {
    let probes = Mutex::new(HashSet::new());
    let mut host = MockWakeHost::new(
        Some(r"C:\Program Files\Google\Chrome\chrome.exe"),
        Some("Chrome_WidgetWin_1"),
        false,
    );
    assert!(!run_chromium_uia_wake(
        &probes, 0x3001, 7001, "ep1", &mut host
    ));
    assert_eq!(host.send_calls, 1);
    assert!(host.sleep_durations.is_empty());
    // Bounded at-most-once: subsequent call for the same (hwnd, pid, epoch) does not re-send.
    assert!(!run_chromium_uia_wake(
        &probes, 0x3001, 7001, "ep1", &mut host
    ));
    assert_eq!(host.send_calls, 1);
}

#[test]
fn chromium_wake_succeeds_once_sleeps_120ms_and_rejects_non_chromium_class() {
    let probes = Mutex::new(HashSet::new());
    let mut non_chromium = MockWakeHost::new(Some("Notepad.exe"), Some("Notepad"), true);
    assert!(!run_chromium_uia_wake(
        &probes,
        0x4001,
        8001,
        "ep1",
        &mut non_chromium
    ));
    assert_eq!(non_chromium.send_calls, 0);
    assert!(non_chromium.sleep_durations.is_empty());

    let mut chrome = MockWakeHost::new(
        Some(r"C:\Program Files (x86)\Microsoft\Edge\msedge.exe"),
        Some("Chrome_WidgetWin_1"),
        true,
    );
    assert!(run_chromium_uia_wake(
        &probes,
        0x4002,
        8002,
        "ep1",
        &mut chrome
    ));
    assert_eq!(chrome.send_calls, 1);
    assert_eq!(
        chrome.sleep_durations,
        vec![Duration::from_millis(CHROMIUM_WAKE_SETTLE_MS)]
    );
    assert!(!run_chromium_uia_wake(
        &probes,
        0x4002,
        8002,
        "ep1",
        &mut chrome
    ));
    assert_eq!(chrome.send_calls, 1);
    assert_eq!(chrome.window_class_calls.get(), 2);
}

#[test]
fn chromium_wake_handles_invalid_handles_nested_wechat_helpers_and_probe_cap() {
    let probes = Mutex::new(HashSet::new());
    let mut bad_hwnd = MockWakeHost::new(Some("chrome.exe"), Some("Chrome_WidgetWin_1"), true);
    assert!(!run_chromium_uia_wake(
        &probes,
        0,
        100,
        "ep1",
        &mut bad_hwnd
    ));
    assert!(!run_chromium_uia_wake(
        &probes,
        0x5000,
        0,
        "ep1",
        &mut bad_hwnd
    ));
    bad_hwnd.is_window = false;
    assert!(!run_chromium_uia_wake(
        &probes,
        0x5000,
        100,
        "ep1",
        &mut bad_hwnd
    ));
    assert_eq!(bad_hwnd.send_calls, 0);

    let mut no_class = MockWakeHost::new(Some("chrome.exe"), None, true);
    assert!(!run_chromium_uia_wake(
        &probes,
        0x5001,
        101,
        "ep1",
        &mut no_class
    ));
    assert_eq!(no_class.send_calls, 0);

    let mut helper = MockWakeHost::new(
        Some(r"C:\Program Files\Tencent\Weixin\QtWebEngineProcess.exe"),
        Some("Chrome_WidgetWin_1"),
        true,
    );
    assert!(!run_chromium_uia_wake(
        &probes,
        0x5002,
        102,
        "ep1",
        &mut helper
    ));
    assert_eq!(helper.window_class_calls.get(), 0);
    assert_eq!(helper.send_calls, 0);

    // Fill cache to MAX_WAKE_PROBES (256) with live windows, then verify AUDIT-20261214-010 P2-2:
    // 1. Saturated cache fails closed for new windows (zero WM_GETOBJECT sends, zero live eviction).
    // 2. Every existing live (hwnd, pid, epoch) identity stays cached and is NEVER re-probed.
    // 3. Reclaiming a dead window lets a new live window probe while keeping all other live entries.
    for i in 0..MAX_WAKE_PROBES {
        let mut h = MockWakeHost::new(Some("chrome.exe"), Some("Chrome_WidgetWin_1"), true);
        assert!(run_chromium_uia_wake(
            &probes,
            0x6000 + i,
            9000 + i as u32,
            "ep1",
            &mut h
        ));
        assert_eq!(h.send_calls, 1);
    }
    assert_eq!(probes.lock().unwrap().len(), MAX_WAKE_PROBES);

    for extra in 0..8 {
        let mut overflow = MockWakeHost::new(Some("chrome.exe"), Some("Chrome_WidgetWin_1"), true);
        assert!(!run_chromium_uia_wake(
            &probes,
            0x7000 + extra,
            19000 + extra as u32,
            "ep1",
            &mut overflow
        ));
        assert_eq!(
            overflow.send_calls, 0,
            "saturated live cache must fail closed without sending WM_GETOBJECT"
        );
    }
    assert_eq!(probes.lock().unwrap().len(), MAX_WAKE_PROBES);

    for i in 0..MAX_WAKE_PROBES {
        let mut retry = MockWakeHost::new(Some("chrome.exe"), Some("Chrome_WidgetWin_1"), true);
        assert!(!run_chromium_uia_wake(
            &probes,
            0x6000 + i,
            9000 + i as u32,
            "ep1",
            &mut retry
        ));
        assert_eq!(
            retry.send_calls, 0,
            "live identity #{i} must never be evicted or re-probed in same epoch"
        );
    }

    let mut after_close = MockWakeHost::new(Some("chrome.exe"), Some("Chrome_WidgetWin_1"), true)
        .with_dead_entry(0x6000, 9000);
    assert!(run_chromium_uia_wake(
        &probes,
        0x7100,
        19100,
        "ep1",
        &mut after_close
    ));
    assert_eq!(after_close.send_calls, 1);
    assert_eq!(probes.lock().unwrap().len(), MAX_WAKE_PROBES);
    let mut live_still_cached =
        MockWakeHost::new(Some("chrome.exe"), Some("Chrome_WidgetWin_1"), true);
    assert!(!run_chromium_uia_wake(
        &probes,
        0x6001,
        9001,
        "ep1",
        &mut live_still_cached
    ));
    assert_eq!(live_still_cached.send_calls, 0);
}

#[test]
fn needs_chromium_uia_wake_detects_missing_document_even_with_browser_chrome_controls() {
    let make_el = |role: &str| make_wake_el(&format!("id-{role}"), role);
    // Empty or <= 2 elements -> needs wake.
    assert!(needs_chromium_uia_wake(&[]));
    assert!(needs_chromium_uia_wake(&[
        make_el("UIAWindow"),
        make_el("UIAPane")
    ]));
    // 25 outer Views toolbar elements with NO UIADocument -> still needs wake!
    let chrome_only: Vec<_> = (0..25).map(|_| make_el("UIAButton")).collect();
    assert!(needs_chromium_uia_wake(&chrome_only));
    // Once a UIADocument node is materialized alongside toolbar controls -> no wake needed!
    let mut with_doc = chrome_only;
    with_doc.push(make_el("UIADocument"));
    assert!(!needs_chromium_uia_wake(&with_doc));
}

#[test]
fn should_adopt_wake_retry_preserves_richer_initial_walk_during_uia_rebuild() {
    let make_el = make_wake_el;
    let initial_chrome: Vec<_> = (0..6)
        .map(|i| make_el(&format!("init-{i}"), "UIAButton"))
        .collect();
    let transient_root = vec![make_el("root-only", "UIAWindow")];
    let materialized_doc = vec![
        make_el("doc-win", "UIAWindow"),
        make_el("doc-root", "UIADocument"),
        make_el("doc-btn", "UIAButton"),
    ];

    let mk_outcome = |offscreen: usize, truncation: Option<&str>| WalkOutcome {
        truncation: truncation.map(str::to_owned),
        focus_unavailable: None,
        skipped_transparent_wrappers: 0,
        offscreen_rows_omitted: offscreen,
        passive_text_nodes_omitted: 0,
    };
    let clean = mk_outcome(0, None);
    let pruned_42 = mk_outcome(42, Some("offscreen_rows_omitted"));
    let timed_out = mk_outcome(0, Some(&budget_message()));

    let adopt = should_adopt_wake_retry;
    // AUDIT-20261207-008 C2 exact regression: initial Chromium walk collected outer chrome
    // plus offscreen_rows_omitted > 0; post-wake retry hit UIA tree rebuild returning only
    // 1 root node without UIADocument -> MUST NOT overwrite initial walk or flip complete=true.
    assert!(!adopt(&initial_chrome, &pruned_42, &transient_root, &clean));
    // Equal element count without UIADocument that silently drops offscreen_rows_omitted -> reject.
    assert!(!adopt(&initial_chrome, &pruned_42, &initial_chrome, &clean));
    // Materializing UIADocument without budget timeout wins over a doc-less initial walk.
    assert!(adopt(
        &initial_chrome,
        &pruned_42,
        &materialized_doc,
        &clean
    ));
    // AUDIT-20261207-009 P3: shared-budget timeout truncation returning fewer nodes than
    // an untruncated initial walk MUST NOT overwrite initial even if retry saw a bare UIADocument.
    assert!(!adopt(
        &initial_chrome,
        &clean,
        &materialized_doc,
        &timed_out
    ));
    // Equal-length or even larger doc-less retry degraded by budget timeout MUST NOT replace
    // an untruncated initial walk.
    assert!(!adopt(&initial_chrome, &clean, &initial_chrome, &timed_out));
    let timed_out_more_chrome: Vec<_> = (0..8)
        .map(|i| make_el(&format!("to-exp-{i}"), "UIAButton"))
        .collect();
    assert!(!adopt(
        &initial_chrome,
        &clean,
        &timed_out_more_chrome,
        &timed_out
    ));
    // Large web page hitting budget ONLY after expanding >= initial elements with UIADocument IS adopted.
    let mut big_doc_page: Vec<_> = (0..8)
        .map(|i| make_el(&format!("web-{i}"), "UIAButton"))
        .collect();
    big_doc_page.push(make_el("web-doc", "UIADocument"));
    assert!(adopt(&initial_chrome, &clean, &big_doc_page, &timed_out));
    // Strictly richer non-doc retry or equal count preserving offscreen coverage is accepted.
    let expanded_chrome: Vec<_> = (0..8)
        .map(|i| make_el(&format!("exp-{i}"), "UIAButton"))
        .collect();
    assert!(adopt(&initial_chrome, &pruned_42, &expanded_chrome, &clean));
    assert!(adopt(
        &initial_chrome,
        &pruned_42,
        &initial_chrome,
        &pruned_42
    ));
    // Empty initial recovers on non-empty retry; empty retry never replaces initial.
    assert!(adopt(&[], &clean, &transient_root, &clean));
    assert!(!adopt(&initial_chrome, &clean, &[], &clean));
    assert!(!adopt(&[], &clean, &[], &clean));
    // If initial already had UIADocument (<=2 elements), never regress to doc-less or fewer nodes.
    let small_with_doc = vec![make_el("w0", "UIAWindow"), make_el("d0", "UIADocument")];
    let doc_only = vec![make_el("d1", "UIADocument")];
    assert!(!adopt(&small_with_doc, &clean, &expanded_chrome, &clean));
    assert!(!adopt(&small_with_doc, &clean, &doc_only, &clean));
    assert!(adopt(&small_with_doc, &clean, &materialized_doc, &clean));
}

#[test]
fn libreoffice_salframe_wakes_at_most_once_and_fails_closed_for_non_libreoffice_or_wechat() {
    let probes = Mutex::new(HashSet::new());

    // 1. Legitimate LibreOffice VCL `SALFRAME` (`soffice.bin`) wakes once, settles 200ms,
    //    and suppresses duplicate probes for the same (hwnd, pid, epoch).
    let mut lo = MockWakeHost::new(
        Some(r"C:\Program Files\LibreOffice\program\soffice.bin"),
        Some("SALFRAME"),
        true,
    )
    .with_title("Untitled 1 - LibreOffice Writer");
    assert!(run_chromium_uia_wake(
        &probes, 0x7001, 9101, "ep-lo", &mut lo
    ));
    assert_eq!(lo.send_calls, 1);
    assert_eq!(
        lo.sleep_durations,
        vec![Duration::from_millis(CHROMIUM_WAKE_SETTLE_MS)]
    );
    // Same epoch never probes twice.
    assert!(!run_chromium_uia_wake(
        &probes, 0x7001, 9101, "ep-lo", &mut lo
    ));
    assert_eq!(lo.send_calls, 1);

    // Other LibreOffice executables (`swriter.exe`, `scalc.exe`) also qualify strictly on SALFRAME.
    assert!(is_libreoffice_vcl_wake_target(
        "SALFRAME",
        r"C:\Program Files\LibreOffice\program\swriter.exe"
    ));
    assert!(is_libreoffice_vcl_wake_target(
        "SALFRAME",
        r"C:\Program Files\LibreOffice\program\SCALC.EXE"
    ));
    assert!(!is_libreoffice_vcl_wake_target(
        "SALSUBFRAME",
        r"C:\Program Files\LibreOffice\program\soffice.bin"
    ));

    // 2. Unrelated process on `SALFRAME`, unreadable process (`None`), or any WeChat/WeCom
    //    token in process path / window title MUST fail closed with zero WM_GETOBJECT sends.
    for (proc_opt, title_opt) in [
        (Some(r"C:\Windows\System32\notepad.exe"), Some("Notes")),
        (None, Some("Untitled 1 - LibreOffice Writer")),
        (
            Some(r"C:\Program Files\Tencent\WeChat\WeChat.exe"),
            Some("SALFRAME"),
        ),
        (
            Some(r"C:\Program Files\LibreOffice\program\soffice.bin"),
            Some("微信 - LibreOffice Writer"),
        ),
        (
            Some(r"C:\Program Files\LibreOffice\program\soffice.bin"),
            Some("WeCom Draft.odt - LibreOffice Writer"),
        ),
    ] {
        let mut denied = MockWakeHost::new(proc_opt, Some("SALFRAME"), true);
        if let Some(t) = title_opt {
            denied = denied.with_title(t);
        }
        assert!(
            !run_chromium_uia_wake(&probes, 0x7002, 9102, "ep-denied", &mut denied),
            "must fail closed for proc={proc_opt:?} title={title_opt:?}"
        );
        assert_eq!(denied.send_calls, 0);
        assert!(denied.sleep_durations.is_empty());
    }

    // Unreadable/truncated window title (`None`) MUST fail closed with zero sends.
    let mut unreadable_title = MockWakeHost::new(
        Some(r"C:\Program Files\LibreOffice\program\soffice.bin"),
        Some("SALFRAME"),
        true,
    )
    .with_unreadable_title();
    assert!(!run_chromium_uia_wake(
        &probes,
        0x7003,
        9103,
        "ep-unreadable-title",
        &mut unreadable_title
    ));
    assert_eq!(unreadable_title.send_calls, 0);
    assert!(unreadable_title.sleep_durations.is_empty());

    // 3. Initial LibreOffice walk returning only 5 titlebar elements (UIAWindow + 4 buttons)
    //    triggers wake (`needs_chromium_uia_wake == true`) and adopts post-wake document tree.
    let titlebar_only = vec![
        make_wake_el("w0", "UIAWindow"),
        make_wake_el("b1", "UIAButton"),
        make_wake_el("b2", "UIAButton"),
        make_wake_el("b3", "UIAButton"),
        make_wake_el("b4", "UIAButton"),
    ];
    assert!(needs_chromium_uia_wake(&titlebar_only));
    let lo_materialized = vec![
        make_wake_el("w0", "UIAWindow"),
        make_wake_el("doc", "UIADocument"),
        make_wake_el("p1", "UIAText"),
    ];
    let clean = WalkOutcome {
        truncation: None,
        focus_unavailable: None,
        skipped_transparent_wrappers: 0,
        offscreen_rows_omitted: 0,
        passive_text_nodes_omitted: 0,
    };
    assert!(should_adopt_wake_retry(
        &titlebar_only,
        &clean,
        &lo_materialized,
        &clean
    ));
}
