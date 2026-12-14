use super::*;

fn rect() -> Rect {
    Rect {
        x: 1800.,
        y: 24.,
        w: 660.,
        h: 552.,
    }
}

fn facts() -> RelayFacts<'static> {
    RelayFacts {
        native_type: true,
        pid: Some(42),
        window: Some(7),
        rect: Some(rect()),
        role: Some("AXWindow"),
    }
}

#[test]
fn exact_relay_requires_all_positive_facts_not_geometry_or_pid_alone() {
    assert!(exact_relay_matches(42, 7, rect(), facts()));
    assert!(exact_relay_matches(
        42,
        7,
        rect(),
        RelayFacts {
            role: Some("AXSheet"),
            ..facts()
        }
    ));
    for candidate in [
        RelayFacts {
            native_type: false,
            ..facts()
        },
        RelayFacts {
            pid: None,
            ..facts()
        },
        RelayFacts {
            pid: Some(43),
            ..facts()
        },
        RelayFacts {
            window: None,
            ..facts()
        },
        RelayFacts {
            window: Some(8),
            ..facts()
        },
        RelayFacts {
            rect: None,
            ..facts()
        },
        RelayFacts {
            rect: Some(Rect {
                x: rect().x + 9.,
                ..rect()
            }),
            ..facts()
        },
        RelayFacts {
            role: None,
            ..facts()
        },
        RelayFacts {
            role: Some("AXButton"),
            ..facts()
        },
    ] {
        assert!(!exact_relay_matches(42, 7, rect(), candidate));
    }
}

#[test]
fn exact_window_child_matches_minimized_window_mode_strictly_requires_axwindow() {
    // Minimized-window-compatible mode (`expected: None`): rect is not required,
    // role MUST be strictly `AXWindow` (rejecting `AXSheet`/other roles/foreign PID).
    assert!(exact_window_child_matches(
        42,
        7,
        None,
        RelayFacts {
            rect: None,
            ..facts()
        }
    ));
    for rejected in [
        RelayFacts {
            role: Some("AXSheet"),
            rect: None,
            ..facts()
        },
        RelayFacts {
            role: Some("AXGroup"),
            rect: None,
            ..facts()
        },
        RelayFacts {
            native_type: false,
            rect: None,
            ..facts()
        },
        RelayFacts {
            pid: Some(43),
            rect: None,
            ..facts()
        },
        RelayFacts {
            window: Some(8),
            rect: None,
            ..facts()
        },
    ] {
        assert!(!exact_window_child_matches(42, 7, None, rejected));
    }
}

fn frame(x: f64, y: f64) -> Rect {
    Rect {
        x,
        y,
        w: 1280.,
        h: 800.,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FakeChild {
    obj: u32,
    native_type: bool,
    pid: Option<u32>,
    window: Option<u32>,
    rect: Option<Rect>,
    role: Option<&'static str>,
}

impl FakeChild {
    fn to_facts(self) -> OwnedRelayFacts {
        OwnedRelayFacts {
            native_type: self.native_type,
            pid: self.pid,
            window: self.window,
            rect: self.rect,
            role: self.role.map(str::to_owned),
        }
    }
}

#[test]
fn multi_window_secondary_child_resolves_when_frontmost_sibling_does_not_match() {
    let target_rect = frame(1920., 40.);
    let menu_bar = FakeChild {
        obj: 1,
        native_type: true,
        pid: Some(77),
        window: None,
        rect: None,
        role: Some("AXMenuBar"),
    };
    let frontmost_sibling = FakeChild {
        obj: 2,
        native_type: true,
        pid: Some(77),
        window: Some(1001),
        rect: Some(frame(0., 40.)),
        role: Some("AXWindow"),
    };
    let secondary_target = FakeChild {
        obj: 3,
        native_type: true,
        pid: Some(77),
        window: Some(1002),
        rect: Some(target_rect),
        role: Some("AXWindow"),
    };
    let duplicate_ref = FakeChild {
        obj: 3,
        ..secondary_target
    };
    let selected = select_app_children_relay_candidate(
        true,
        RelayTarget {
            pid: 77,
            window: 1002,
            expected: Some(target_rect),
        },
        [menu_bar, frontmost_sibling, secondary_target, duplicate_ref],
        |c| Ok(c.to_facts()),
        || Ok(()),
        || Duration::from_millis(5),
    )
    .unwrap();
    assert_eq!(selected.obj, 3);

    // Minimized window restore (`expected: None`, `rect: None`) also resolves uniquely
    // via `AXChildren` when `AXWindows` hits `-25204` (`AUDIT-20261214-011` P1-2).
    let minimized_secondary = FakeChild {
        rect: None,
        ..secondary_target
    };
    let selected_min = select_app_children_relay_candidate(
        true,
        RelayTarget {
            pid: 77,
            window: 1002,
            expected: None,
        },
        [
            menu_bar,
            frontmost_sibling,
            minimized_secondary,
            minimized_secondary,
        ],
        |c| Ok(c.to_facts()),
        || Ok(()),
        || Duration::from_millis(5),
    )
    .unwrap();
    assert_eq!(selected_min.obj, 3);
}

#[test]
fn app_children_relay_enforces_exclusion_ambiguity_budget_and_real_cancellation_codes() {
    let target_rect = frame(100., 100.);
    let a = FakeChild {
        obj: 10,
        native_type: true,
        pid: Some(77),
        window: Some(1002),
        rect: Some(target_rect),
        role: Some("AXWindow"),
    };
    let b = FakeChild { obj: 11, ..a };

    let target = || RelayTarget {
        pid: 77,
        window: 1002,
        expected: Some(target_rect),
    };

    // 1. Excluded app (WeChat/WXWork/WeCom) fails closed with ZERO child reads.
    let mut reads = 0usize;
    let err = select_app_children_relay_candidate(
        false,
        target(),
        [a],
        |c| {
            reads += 1;
            Ok(c.to_facts())
        },
        || Ok(()),
        || Duration::ZERO,
    )
    .unwrap_err();
    assert_eq!(err.code, "excluded_application");
    assert_eq!(reads, 0);

    // 2. Two distinct matching children -> fail closed ambiguous.
    let amb = select_app_children_relay_candidate(
        true,
        target(),
        [a, b],
        |c| Ok(c.to_facts()),
        || Ok(()),
        || Duration::from_millis(10),
    )
    .unwrap_err();
    assert_eq!(amb.code, "ax_app_children_relay_ambiguous");

    // 3. Budget exhausted -> fail closed.
    let budget = select_app_children_relay_candidate(
        true,
        target(),
        [a],
        |c| Ok(c.to_facts()),
        || Ok(()),
        || Duration::from_millis(500),
    )
    .unwrap_err();
    assert_eq!(budget.code, "ax_app_children_relay_budget");

    // 4. Real `operation::checkpoint` / lease codes propagate immediately (`AUDIT-20261214-011` P1-3).
    for real_code in [
        "operation_cancelled",
        "operation_deadline",
        "operation_finishing",
        "lease_expired_during_dispatch",
    ] {
        let err = select_app_children_relay_candidate(
            true,
            target(),
            [a],
            |c| Ok(c.to_facts()),
            || Err(fault(real_code, "stop")),
            || Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(err.code, real_code);
    }

    // 5. Wrong CGWindowID / wrong frame / non-window role -> no exact window.
    let wrong_id = FakeChild {
        window: Some(9999),
        ..a
    };
    let wrong_rect = FakeChild {
        rect: Some(frame(500., 500.)),
        ..a
    };
    let wrong_role = FakeChild {
        role: Some("AXGroup"),
        ..a
    };
    let none = select_app_children_relay_candidate(
        true,
        target(),
        [wrong_id, wrong_rect, wrong_role],
        |c| Ok(c.to_facts()),
        || Ok(()),
        || Duration::ZERO,
    )
    .unwrap_err();
    assert_eq!(none.code, "ax_app_children_relay_no_exact_window");
}

#[test]
fn relay_outcome_propagates_exclusion_cancellation_deadline_finishing_and_lease_expiry() {
    for fatal_code in [
        "excluded_application",
        "operation_cancelled",
        "operation_deadline",
        "operation_finishing",
        "lease_expired_during_dispatch",
    ] {
        assert!(relay_error_must_propagate(&fault(fatal_code, "fatal")));
        let mut note = serde_json::json!({});
        let err =
            classify_app_children_relay_outcome::<u32>(Err(fault(fatal_code, "stop")), &mut note)
                .unwrap_err();
        assert_eq!(err.code, fatal_code);
        assert!(
            note.get("app_children_relay_error").is_none(),
            "fatal code {fatal_code} must propagate directly without being swallowed into note"
        );
    }

    // Ordinary relay miss records into `note` and returns `Ok(None)`.
    let mut note = serde_json::json!({});
    let miss = classify_app_children_relay_outcome::<u32>(
        Err(fault("ax_app_children_relay_no_exact_window", "none")),
        &mut note,
    )
    .unwrap();
    assert!(miss.is_none());
    assert_eq!(
        note["app_children_relay_error"]["code"],
        "ax_app_children_relay_no_exact_window"
    );

    // Success records route metadata and returns `Ok(Some(candidate))`.
    let mut ok_note = serde_json::json!({});
    let found = classify_app_children_relay_outcome(Ok(42u32), &mut ok_note).unwrap();
    assert_eq!(found, Some(42));
    assert_eq!(ok_note["resolved_attribute"], "AXChildren");
    assert_eq!(ok_note["candidate_count"], 1);
}

#[test]
fn inventory_recovery_never_retries_input_denial_unknown_or_ambiguous_aliases() {
    let original = || {
        let mut error = fault("ax_attribute_unavailable", "test inventory read");
        error.diagnostic = Some(Box::new(serde_json::json!({
            "api":"AXUIElementCopyAttributeValue", "attribute":"AXWindows",
            "ax_error":-25204,"operation_kind":"read","replay_allowed":false
        })));
        error
    };
    assert!(inventory_retry_allowed(&original(), 0));
    assert!(!inventory_retry_allowed(&original(), 1));
    assert!(!inventory_retry_allowed(&original(), 2));
    for (key, value) in [
        ("api", serde_json::json!("AXUIElementPerformAction")),
        ("attribute", serde_json::json!("AXValue")),
        ("ax_error", serde_json::json!(-25211)),
        ("operation_kind", serde_json::json!("write")),
        ("replay_allowed", serde_json::json!(true)),
    ] {
        let mut error = original();
        error.diagnostic.as_mut().unwrap()[key] = value;
        assert!(!inventory_retry_allowed(&error, 0));
    }
    assert!(!inventory_retry_allowed(
        &fault("native_action_unconfirmed", "unknown"),
        0
    ));
}

#[test]
fn missing_foreign_or_non_ax_provider_never_introduces_a_top_level_candidate() {
    assert!(focused_provider_matches(17, true, Some(17)));
    assert!(!focused_provider_matches(17, false, Some(17)));
    assert!(!focused_provider_matches(17, true, None));
    assert!(!focused_provider_matches(17, true, Some(18)));
}
