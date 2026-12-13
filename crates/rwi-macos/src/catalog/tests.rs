use super::*;
pub(super) fn identity() -> Identity {
    Identity {
        host: "mac".into(),
        guest: None,
        session: "uid:501:security:1:boot:1".into(),
        seat: "console:1".into(),
        desktop: "quartz-console".into(),
    }
}
pub(super) fn row(id: u32) -> WindowRecord {
    WindowRecord::from_native(
        &identity(),
        &Window {
            id,
            pid: 100,
            layer: 0,
            rect: Rect {
                x: 0.,
                y: 0.,
                w: 10.,
                h: 10.,
            },
            alpha: 1.,
            title: Some(format!("Window {id}")),
            owner_name: None,
        },
        "100:1:1".into(),
        None,
    )
    .unwrap()
}
pub(super) fn selection(row: &WindowRecord) -> WindowSelection {
    WindowSelection {
        window: row.window.clone(),
        pid: row.pid,
        native_epoch: row.native_epoch.clone(),
        relation: WindowRelation::Initial,
    }
}
pub(super) fn expire(catalog: &mut Catalog, id: &str) {
    catalog
        .snapshots
        .iter_mut()
        .find(|snapshot| snapshot.id == id)
        .unwrap()
        .at = Instant::now() - TTL - Duration::from_secs(1);
}
#[test]
fn empty_catalog_and_pagination_never_imply_hidden_window_coverage() {
    let mut catalog = Catalog::default();
    let header = json!({"enumeration_complete":true,"coverage":"on_screen_only"});
    let empty = catalog.replace(vec![], header.clone()).unwrap();
    assert_eq!(empty["windows"], json!([]));
    assert_eq!(empty["coverage"], "on_screen_only");
    let mut page = catalog
        .replace((1..=25).map(row).collect(), header)
        .unwrap();
    let mut seen = 0;
    loop {
        assert!(page["windows"].as_array().unwrap().len() <= 8);
        assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
        seen += page["windows"].as_array().unwrap().len();
        assert_eq!(page["complete"], false);
        let Some(cursor) = page["next_cursor"].as_str() else {
            break;
        };
        page = catalog.page(Some(cursor)).unwrap();
    }
    assert_eq!(seen, 25);
}
#[test]
fn maximum_display_inventory_stays_inside_window_page_budget() {
    let displays = (0..32)
        .map(|id| DisplayRecord {
            id,
            uuid: Some(format!("00000000-0000-0000-0000-{id:012X}")),
            built_in: id == 0,
            bounds: [f64::from(id) * 1920., 0., 1920., 1080.],
            pixels: [3840, 2160],
            rotation: 0.,
        })
        .collect::<Vec<_>>();
    let mut catalog = Catalog::default();
    let mut page = catalog
        .replace(
            (1..=25).map(row).collect(),
            json!({"enumeration_complete":true,"displays":displays}),
        )
        .unwrap();
    let mut seen = 0;
    loop {
        assert_eq!(page["displays"].as_array().unwrap().len(), 32);
        assert!(serde_json::to_vec(&page).unwrap().len() <= PAGE_BYTES);
        seen += page["windows"].as_array().unwrap().len();
        let Some(cursor) = page["next_cursor"].as_str() else {
            break;
        };
        page = catalog.page(Some(cursor)).unwrap();
    }
    assert_eq!(seen, 25);
}
#[test]
fn exact_pid_epoch_freshness_context_and_owner_transition_are_required() {
    let mut c = Catalog::default();
    c.replace(vec![row(1)], json!({"enumeration_complete":true}))
        .unwrap();
    let initial = selection(&row(1));
    assert!(c.select(&initial).is_ok());
    for change in 0..3 {
        let mut s = initial.clone();
        match change {
            0 => s.pid += 1,
            1 => s.native_epoch = "other".into(),
            _ => s.relation = WindowRelation::OwnedPopup,
        }
        assert!(c.select(&s).is_err());
    }
    assert!(c.page(Some("different-context/0")).is_err());
    let id = c.page(None).unwrap()["catalog_id"]
        .as_str()
        .unwrap()
        .to_owned();
    expire(&mut c, &id);
    assert_eq!(c.select(&initial).unwrap_err().code, "catalog_expired");
}

#[test]
fn changed_process_window_geometry_title_and_duplicates_cannot_bind() {
    for change in 0..4 {
        let first = row(1);
        let mut now = first.clone();
        match change {
            0 => now.process_start = "100:2:1".into(),
            1 => now.bounds[0] += 1.,
            2 => now.title = Some("different".into()),
            _ => now.pid += 1,
        }
        assert!(first.require_same(&now).is_err());
    }
    assert!(
        Catalog::default()
            .replace(vec![row(1), row(1)], json!({}))
            .is_err()
    );
}
#[test]
fn utf8_and_unknown_titles_are_bounded_and_filters_are_explicit() {
    let w = Window {
        id: 1,
        pid: 100,
        layer: 0,
        rect: row(1).rect(),
        alpha: 1.,
        title: Some("中文🙂".repeat(2000)),
        owner_name: None,
    };
    let r = WindowRecord::from_native(&identity(), &w, "100:1:1".into(), None).unwrap();
    assert!(r.title_truncated && r.title.as_ref().unwrap().len() <= 1024);
    assert!(matches_query(
        &w,
        &DiscoveryQuery {
            title_contains: Some("中文".into()),
            ..Default::default()
        }
    ));
    let missing = Window { title: None, ..w };
    assert!(!matches_query(
        &missing,
        &DiscoveryQuery {
            title_contains: Some("text".into()),
            ..Default::default()
        }
    ));
}
#[test]
fn authorized_display_requires_an_unambiguous_matching_display() {
    let built_in = DisplayRecord {
        id: 1,
        uuid: None,
        built_in: true,
        bounds: [282.0, 1152.0, 1800.0, 1169.0],
        pixels: [3600, 2338],
        rotation: 0.0,
    };
    let external = DisplayRecord {
        id: 3,
        uuid: None,
        built_in: false,
        bounds: [0.0, 0.0, 2048.0, 1152.0],
        pixels: [4096, 2304],
        rotation: 0.0,
    };
    let policy = AuthorizedDisplay {
        place_on_bind: false,
        built_in: true,
        id: None,
    };
    assert!(policy.allows(Some(&built_in)));
    assert!(!policy.allows(Some(&external)));
    assert!(!policy.allows(None));
    assert!(
        AuthorizedDisplay {
            place_on_bind: false,
            built_in: true,
            id: Some(1)
        }
        .allows(Some(&built_in))
    );
    assert!(
        !AuthorizedDisplay {
            place_on_bind: false,
            built_in: true,
            id: Some(2)
        }
        .allows(Some(&built_in))
    );
}
#[test]
fn volatile_memory_counter_in_title_does_not_drift_native_epoch() {
    let base = Window {
        id: 7,
        pid: 100,
        layer: 0,
        rect: row(1).rect(),
        alpha: 1.,
        title: Some("pelican.png (9.6 MiB) — Krita".into()),
        owner_name: None,
    };
    let updated_mem = Window {
        title: Some("pelican.png (10.8 MiB) — Krita".into()),
        ..base.clone()
    };
    let dirty_doc = Window {
        title: Some("pelican.png (10.8 MiB) * — Krita".into()),
        ..base.clone()
    };
    let other_doc = Window {
        title: Some("other.png (9.6 MiB) — Krita".into()),
        ..base.clone()
    };
    let a = WindowRecord::from_native(&identity(), &base, "100:1:1".into(), None).unwrap();
    let b = WindowRecord::from_native(&identity(), &updated_mem, "100:1:1".into(), None).unwrap();
    let c = WindowRecord::from_native(&identity(), &dirty_doc, "100:1:1".into(), None).unwrap();
    let d = WindowRecord::from_native(&identity(), &other_doc, "100:1:1".into(), None).unwrap();
    assert_eq!(a.native_epoch, b.native_epoch);
    assert_ne!(a.native_epoch, c.native_epoch);
    assert_ne!(a.native_epoch, d.native_epoch);
}

#[test]
fn discovery_exposes_owner_and_bundle_id_and_matches_owner_contains_filter() {
    let t3 = Window {
        id: 18119,
        pid: 50453,
        layer: 0,
        rect: row(1).rect(),
        alpha: 1.,
        title: Some("Nexus / Resume Update and AI Harness Design".into()),
        owner_name: Some("T3 Code (Beta)".into()),
    };
    let record = WindowRecord::from_native(&identity(), &t3, "50453:1:1".into(), None)
        .unwrap()
        .with_app_identity(Some("IgnoredFallback"), Some("com.t3tools.t3code"));
    assert_eq!(record.owner_name.as_deref(), Some("T3 Code (Beta)"));
    assert_eq!(record.bundle_id.as_deref(), Some("com.t3tools.t3code"));
    let serialized = serde_json::to_value(&record).unwrap();
    assert_eq!(serialized["owner_name"], "T3 Code (Beta)");
    assert_eq!(serialized["bundle_id"], "com.t3tools.t3code");

    // owner_contains matches app owner_name even when window title only has project name.
    let by_owner: DiscoveryQuery =
        serde_json::from_value(json!({"owner_contains": "t3 code"})).unwrap();
    assert!(by_owner.validate().is_ok());
    assert!(matches_query_with_bundle(
        &t3,
        Some("com.t3tools.t3code"),
        &by_owner
    ));

    // app_contains alias deserializes into owner_contains and matches bundle_id too.
    let by_bundle: DiscoveryQuery =
        serde_json::from_value(json!({"app_contains": "com.t3tools.t3code"})).unwrap();
    assert!(by_bundle.validate().is_ok());
    assert!(matches_query_with_bundle(
        &t3,
        Some("com.t3tools.t3code"),
        &by_bundle
    ));

    // Combined owner_contains + title_contains uses logical AND.
    let both: DiscoveryQuery = serde_json::from_value(json!({
        "owner_contains": "t3",
        "title_contains": "nexus"
    }))
    .unwrap();
    assert!(matches_query_with_bundle(
        &t3,
        Some("com.t3tools.t3code"),
        &both
    ));
    let mismatch: DiscoveryQuery = serde_json::from_value(json!({
        "owner_contains": "t3",
        "title_contains": "calculator"
    }))
    .unwrap();
    assert!(!matches_query_with_bundle(
        &t3,
        Some("com.t3tools.t3code"),
        &mismatch
    ));

    // cursor + owner_contains is rejected just like cursor + title_contains.
    let invalid: DiscoveryQuery = serde_json::from_value(json!({
        "cursor": "c/8",
        "owner_contains": "t3"
    }))
    .unwrap();
    assert!(invalid.validate().is_err());
}

#[test]
fn app_identity_enrichment_does_not_break_require_same_or_catalog_select() {
    let raw_window = Window {
        id: 20429,
        pid: 16051,
        layer: 0,
        rect: Rect {
            x: 786.,
            y: 280.,
            w: 1002.,
            h: 650.,
        },
        alpha: 1.,
        title: Some("App Cleaner & Uninstaller".into()),
        owner_name: Some("App Cleaner & Uninstaller".into()),
    };
    let unenriched =
        WindowRecord::from_native(&identity(), &raw_window, "16051:1:1".into(), None).unwrap();
    let enriched = unenriched.clone().with_app_identity(
        Some("App Cleaner & Uninstaller"),
        Some("com.nektony.App-Cleaner-SIII"),
    );
    assert_eq!(
        enriched.bundle_id.as_deref(),
        Some("com.nektony.App-Cleaner-SIII")
    );
    assert_eq!(unenriched.bundle_id, None);
    // Selection revalidation compares enriched catalog row against fresh from_native() row.
    assert!(enriched.require_same(&unenriched).is_ok());
    assert!(unenriched.require_same(&enriched).is_ok());

    // Even when fallback owner_name filled a missing CG owner, authoritative identity matches.
    let missing_owner_window = Window {
        owner_name: None,
        ..raw_window.clone()
    };
    let raw_missing_owner =
        WindowRecord::from_native(&identity(), &missing_owner_window, "16051:1:1".into(), None)
            .unwrap();
    let fallback_enriched = raw_missing_owner.clone().with_app_identity(
        Some("App Cleaner & Uninstaller"),
        Some("com.nektony.App-Cleaner-SIII"),
    );
    assert!(fallback_enriched.require_same(&raw_missing_owner).is_ok());

    // Two fresh catalog snapshots differing only in app-identity enrichment do not trigger ambiguity.
    let mut catalog = Catalog::default();
    catalog
        .replace(
            vec![enriched.clone()],
            json!({"enumeration_complete": true}),
        )
        .unwrap();
    catalog
        .replace(
            vec![unenriched.clone()],
            json!({"enumeration_complete": true}),
        )
        .unwrap();
    assert!(catalog.select(&selection(&enriched)).is_ok());

    // Real authoritative mutations still fail closed with window_epoch_changed.
    let mut moved = unenriched.clone();
    moved.bounds[0] += 1.;
    assert_eq!(
        enriched.require_same(&moved).unwrap_err().code,
        "window_epoch_changed"
    );
    let mut renamed = unenriched.clone();
    renamed.title = Some("Other Window".into());
    assert_eq!(
        enriched.require_same(&renamed).unwrap_err().code,
        "window_epoch_changed"
    );
    let logical = unenriched.clone().logical();
    assert_eq!(
        enriched.require_same(&logical).unwrap_err().code,
        "window_epoch_changed"
    );
}

#[test]
fn effective_owner_filter_matches_emitted_row_and_rejects_whitespace_only_owner() {
    // When CGWindowOwnerName is non-empty ("Foo"), fallback_owner ("Bar") is NOT emitted by
    // with_app_identity, so owner_contains="Bar" must NOT admit a row emitted as owner_name="Foo".
    let cg_named = Window {
        id: 501,
        pid: 42,
        layer: 0,
        rect: row(1).rect(),
        alpha: 1.,
        title: Some("Doc".into()),
        owner_name: Some("Foo".into()),
    };
    let q_bar: DiscoveryQuery = serde_json::from_value(json!({"owner_contains": "Bar"})).unwrap();
    assert!(!matches_effective_query(
        &cg_named,
        Some("Bar"),
        Some("com.example.foo"),
        &q_bar
    ));
    let q_foo: DiscoveryQuery = serde_json::from_value(json!({"owner_contains": "foo"})).unwrap();
    assert!(matches_effective_query(
        &cg_named,
        Some("Bar"),
        Some("com.example.foo"),
        &q_foo
    ));

    // When CGWindowOwnerName is whitespace-only, effective_app_identity falls back to fallback_owner.
    let ws_cg = Window {
        owner_name: Some("   ".into()),
        ..cg_named
    };
    let (eff_owner, eff_bundle) = effective_app_identity(
        ws_cg.owner_name.as_deref(),
        Some("Bar"),
        Some("com.example.bar"),
    );
    assert_eq!(eff_owner.as_deref(), Some("Bar"));
    assert_eq!(eff_bundle.as_deref(), Some("com.example.bar"));
    assert!(matches_effective_query(
        &ws_cg,
        Some("Bar"),
        Some("com.example.bar"),
        &q_bar
    ));

    // Pure-whitespace owner_contains is rejected by DiscoveryQuery::validate().
    let ws_query: DiscoveryQuery =
        serde_json::from_value(json!({"owner_contains": "   "})).unwrap();
    assert!(ws_query.validate().is_err());
}

#[test]
fn replace_with_modals_trims_and_omits_cjk_modals_within_12kib_and_never_repeats_on_cursor_pages() {
    let id = Identity {
        host: "mac-host".into(),
        guest: None,
        session: "console".into(),
        seat: "seat0".into(),
        desktop: "main".into(),
    };
    let rows: Vec<WindowRecord> = (1..=10)
        .map(|i| {
            WindowRecord::from_native(
                &id,
                &Window {
                    id: i,
                    pid: 500 + i,
                    layer: 0,
                    rect: Rect {
                        x: 0.0,
                        y: 0.0,
                        w: 1200.0,
                        h: 800.0,
                    },
                    alpha: 1.0,
                    title: Some(format!("Window {i}")),
                    owner_name: Some("DemoApp".into()),
                },
                format!("epoch-{i}"),
                None,
            )
            .unwrap()
        })
        .collect();
    let cjk_owner: String = "系统安全授权提示弹窗所有者".repeat(10); // ~120 CJK chars -> 360+ UTF-8 B
    let cjk_title: String = "请验证管理员密码以继续安装应用程序".repeat(7); // ~119 CJK chars -> 357+ UTF-8 B
    let modals: Vec<Value> = (0..8)
        .map(|i| {
            json!({
                "window": format!("cgwindow:{}", 9000 + i),
                "pid": 8000 + i,
                "owner_name": format!("{cjk_owner}-{i}"),
                "title": format!("{cjk_title}-{i}"),
                "interruption_class": if i == 0 { "protected_security_modal" } else { "dismissible_os_dialog" },
                "requires_human_action": i == 0,
                "recommended_action": if i == 0 { "escalate_to_human_and_wait" } else { "inspect_or_dismiss_dialog" },
                "display": {"id": 1, "built_in": true},
                "rectangle": [100.0, 100.0, 440.0, 240.0]
            })
        })
        .collect();
    // 1. Heavy Page-0 + 8 max-length CJK modals trims gracefully without `catalog_page_budget` error.
    let mut catalog = Catalog::default();
    let heavy_header = json!({
        "enumeration_complete": true,
        "extra_padding": "x".repeat(4_500)
    });
    let page0 = catalog
        .replace_with_modals(rows.clone(), heavy_header, &modals)
        .expect("Page-0 must trim modals instead of failing catalog_page_budget");
    assert!(serde_json::to_vec(&page0).unwrap().len() <= PAGE_BYTES);
    let kept = page0["desktop_system_modals"]
        .as_array()
        .expect("partial headroom should retain highest-priority modals");
    assert!(!kept.is_empty() && kept.len() < modals.len());
    assert_eq!(kept[0]["requires_human_action"], true);
    // Cursor page 2 MUST NOT repeat `desktop_system_modals`.
    let cursor = page0["next_cursor"].as_str().expect("10 rows span 2 pages");
    let page1 = catalog.page(Some(cursor)).unwrap();
    assert!(page1.get("desktop_system_modals").is_none());

    // 2. Saturated header leaving < 1 modal headroom omits `desktop_system_modals` cleanly.
    let tight_header = json!({
        "enumeration_complete": true,
        "extra_padding": "x".repeat(10_800)
    });
    let tight_page0 = catalog
        .replace_with_modals(rows[..1].to_vec(), tight_header, &modals)
        .expect("saturated header must omit advisory modals rather than fail discover");
    assert!(serde_json::to_vec(&tight_page0).unwrap().len() <= PAGE_BYTES);
    assert!(tight_page0.get("desktop_system_modals").is_none());
}
