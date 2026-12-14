use super::*;

fn base(role: OverlayRole) -> LayeredTextFacts {
    LayeredTextFacts {
        role,
        same_provider: true,
        same_window: true,
        contains_point: true,
        plain_text_class: role == OverlayRole::TextArea,
        not_disabled: true,
        value_writable: role == OverlayRole::TextArea,
        passive_overlay: matches!(
            role,
            OverlayRole::StaticText | OverlayRole::Group | OverlayRole::Container
        ),
    }
}

fn web_area() -> LayeredTextFacts {
    let mut f = base(OverlayRole::Other);
    f.passive_overlay = true;
    f
}

fn eval(
    facts: &[(u8, LayeredTextFacts)],
    parents: &[(u8, u8)],
    window_id: u8,
    original: u8,
    hit: u8,
) -> bool {
    layered_text_overlay_allowed(
        &original,
        &hit,
        |id| {
            Ok(facts
                .iter()
                .find(|(n, _)| n == id)
                .map(|(_, f)| *f)
                .unwrap_or_else(|| base(OverlayRole::Other)))
        },
        |id| Ok(parents.iter().find(|(n, _)| n == id).map(|(_, p)| *p)),
        |id| *id == window_id,
        || Ok(()),
    )
    .unwrap()
}

#[test]
fn monaco_hidden_textarea_covered_by_same_window_view_lines_passes() {
    // Tree: Window(99) -> WebArea(10, real OverlayRole::Other) -> MonacoGroup(20) -> { TextArea(1), LinesGroup(2) -> StaticText(3) }
    let parents = [(1, 20), (2, 20), (3, 2), (20, 10), (10, 99)];
    let facts = [
        (1, base(OverlayRole::TextArea)),
        (2, base(OverlayRole::Group)),
        (3, base(OverlayRole::StaticText)),
        (20, base(OverlayRole::Group)),
        (10, web_area()),
    ];
    assert!(eval(&facts, &parents, 99, 1, 3));
    assert!(eval(&facts, &parents, 99, 1, 2));
}

#[test]
fn draftjs_passive_direct_and_nested_child_inside_writable_textarea_passes_and_invalid_descendants_fail()
 {
    // Positive 1: Direct passive AXGroup child of AXTextArea (even directly under passive AXWebArea(10)).
    // Tree: Window(99) -> WebArea(10) -> TextArea(1) -> PassiveGroup(2) -> PassiveStaticText(3)
    let parents = [(3, 2), (2, 1), (1, 10), (10, 99)];
    let facts = [
        (1, base(OverlayRole::TextArea)),
        (2, base(OverlayRole::Group)),
        (3, base(OverlayRole::StaticText)),
        (10, web_area()), // real passive AXWebArea (OverlayRole::Other)
    ];
    assert!(eval(&facts, &parents, 99, 1, 2));
    assert!(eval(&facts, &parents, 99, 1, 3));

    // Negative 0 (AUDIT-20261214-011 P1-1): Dialog or interactive ancestor ABOVE original TextArea
    // MUST fail closed even when `hit` is a direct passive child `ChildGroup` of `TextArea`.
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (2, base(OverlayRole::Group)),
            (30, base(OverlayRole::Dialog)),
        ],
        &[(2, 1), (1, 30), (30, 99)],
        99,
        1,
        2
    ));
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (2, base(OverlayRole::Group)),
            (40, base(OverlayRole::Other)), // interactive AXButton/AXLink (`passive_overlay=false`)
        ],
        &[(2, 1), (1, 40), (40, 99)],
        99,
        1,
        2
    ));

    // Negative 1: Direct child AXGroup that is interactive (non-passive) fails closed.
    let mut interactive_group = base(OverlayRole::Group);
    interactive_group.passive_overlay = false;
    assert!(!eval(
        &[(1, base(OverlayRole::TextArea)), (2, interactive_group)],
        &[(2, 1), (1, 99)],
        99,
        1,
        2
    ));

    // Negative 2: Passive AXStaticText inside an interactive AXButton/AXGroup child of AXTextArea fails closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (40, base(OverlayRole::Other)), // AXButton / AXLink
            (3, base(OverlayRole::StaticText)),
        ],
        &[(3, 40), (40, 1), (1, 99)],
        99,
        1,
        3
    ));
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (41, interactive_group),
            (3, base(OverlayRole::StaticText)),
        ],
        &[(3, 41), (41, 1), (1, 99)],
        99,
        1,
        3
    ));

    // Negative 3: Passive descendant separated by a Dialog/Popover fails closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (30, base(OverlayRole::Dialog)),
            (3, base(OverlayRole::StaticText)),
        ],
        &[(3, 30), (30, 1), (1, 99)],
        99,
        1,
        3
    ));

    // Negative 4: Foreign PID / foreign window / out-of-bounds child fails closed.
    let mut foreign_pid = base(OverlayRole::Group);
    foreign_pid.same_provider = false;
    assert!(!eval(
        &[(1, base(OverlayRole::TextArea)), (2, foreign_pid)],
        &[(2, 1), (1, 99)],
        99,
        1,
        2
    ));
    let mut foreign_win = base(OverlayRole::Group);
    foreign_win.same_window = false;
    assert!(!eval(
        &[(1, base(OverlayRole::TextArea)), (2, foreign_win)],
        &[(2, 1), (1, 99)],
        99,
        1,
        2
    ));

    // Negative 5: Secure, disabled, or read-only AXTextArea with passive direct child fails closed.
    let mut secure = base(OverlayRole::TextArea);
    secure.plain_text_class = false;
    assert!(!eval(
        &[(1, secure), (2, base(OverlayRole::Group))],
        &[(2, 1), (1, 99)],
        99,
        1,
        2
    ));
    let mut readonly = base(OverlayRole::TextArea);
    readonly.value_writable = false;
    assert!(!eval(
        &[(1, readonly), (2, base(OverlayRole::Group))],
        &[(2, 1), (1, 99)],
        99,
        1,
        2
    ));
}

#[test]
fn layered_text_overlay_rejects_secure_disabled_interactive_foreign_and_dialog_cases() {
    let parents = [(1, 20), (3, 20), (20, 99)];

    // 1. Secure / non-plain text field MUST fail closed.
    let mut secure = base(OverlayRole::TextArea);
    secure.plain_text_class = false;
    assert!(!eval(
        &[
            (1, secure),
            (3, base(OverlayRole::StaticText)),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));

    // 2. Disabled or read-only textarea MUST fail closed.
    let mut disabled = base(OverlayRole::TextArea);
    disabled.not_disabled = false;
    assert!(!eval(
        &[
            (1, disabled),
            (3, base(OverlayRole::StaticText)),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));
    let mut readonly = base(OverlayRole::TextArea);
    readonly.value_writable = false;
    assert!(!eval(
        &[
            (1, readonly),
            (3, base(OverlayRole::StaticText)),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));

    // 3. Interactive overlay (e.g. AXButton or non-passive AXGroup) MUST fail closed.
    let mut interactive_group = base(OverlayRole::Group);
    interactive_group.passive_overlay = false;
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, interactive_group),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::Other)),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));

    // 4. Foreign PID or foreign window overlay MUST fail closed.
    let mut foreign_pid = base(OverlayRole::StaticText);
    foreign_pid.same_provider = false;
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, foreign_pid),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));
    let mut foreign_win = base(OverlayRole::StaticText);
    foreign_win.same_window = false;
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, foreign_win),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));

    // 5. Overlay inside an AXDialog / AXSheet / AXPopover MUST fail closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::StaticText)),
            (20, base(OverlayRole::Group)),
            (30, base(OverlayRole::Dialog)),
        ],
        &[(1, 20), (3, 30), (30, 20), (20, 99)],
        99,
        1,
        3
    ));

    // 6. Unrelated top-level children sharing ONLY the window (no common container) fail closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::StaticText))
        ],
        &[(1, 99), (3, 99)],
        99,
        1,
        3
    ));

    // 7. AUDIT-20261214-001 P1-2: Page-wide AXWebArea (even when passive) is NOT an allowed common container.
    assert_eq!(classify_overlay_role("AXWebArea", None), OverlayRole::Other);
    assert_eq!(
        classify_overlay_role("AXScrollArea", None),
        OverlayRole::Container
    );
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::StaticText)),
            (10, web_area()), // passive AXWebArea
        ],
        &[(1, 10), (3, 10), (10, 99)],
        99,
        1,
        3
    ));

    // 8. AUDIT-20261214-001 P1-2: Passive AXStaticText inside a sibling AXButton/AXLink fails closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::StaticText)),
            (40, base(OverlayRole::Other)), // AXButton / AXLink
            (20, base(OverlayRole::Group)),
        ],
        &[(1, 20), (3, 40), (40, 20), (20, 99)],
        99,
        1,
        3
    ));

    // 9. AUDIT-20261214-001 P1-2: Passive AXStaticText inside an interactive (non-passive) AXGroup fails closed.
    let mut clickable_group = base(OverlayRole::Group);
    clickable_group.passive_overlay = false;
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::StaticText)),
            (41, clickable_group),
            (20, base(OverlayRole::Group)),
        ],
        &[(1, 20), (3, 41), (41, 20), (20, 99)],
        99,
        1,
        3
    ));

    // 10. AUDIT-20261214-003 P1-R1: Symmetric mirror — `original` inside a non-passive AXGroup
    // sharing a higher passive container with `hit` MUST fail closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::StaticText)),
            (42, clickable_group),
            (20, base(OverlayRole::Group)),
        ],
        &[(1, 42), (42, 20), (3, 20), (20, 99)],
        99,
        1,
        3
    ));

    // 11. AUDIT-20261214-011 P1-1: Interactive ancestor (AXButton/AXLink) or Dialog ABOVE a shared
    // PassiveGroup (`InteractiveButton/Dialog -> PassiveGroup -> {original, hit}`) MUST fail closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::StaticText)),
            (20, base(OverlayRole::Group)),
            (40, base(OverlayRole::Other)), // InteractiveButton (`passive_overlay=false`)
        ],
        &[(1, 20), (3, 20), (20, 40), (40, 99)],
        99,
        1,
        3
    ));
    assert!(!eval(
        &[
            (1, base(OverlayRole::TextArea)),
            (3, base(OverlayRole::StaticText)),
            (20, base(OverlayRole::Group)),
            (30, base(OverlayRole::Dialog)),
        ],
        &[(1, 20), (3, 20), (20, 30), (30, 99)],
        99,
        1,
        3
    ));
}
