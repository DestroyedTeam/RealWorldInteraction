use super::*;
use crate::uia_semantics::{HitMatch, resolve_same_window_occlusion};

fn base(role: OverlayRole) -> LayeredTextFacts {
    LayeredTextFacts {
        role,
        same_provider: true,
        same_window: true,
        contains_point: true,
        onscreen: true,
        plain_non_password: true,
        enabled: true,
        writable: role == OverlayRole::Edit,
        passive_overlay: matches!(
            role,
            OverlayRole::Text | OverlayRole::Group | OverlayRole::Container
        ),
    }
}

fn eval(
    facts: &[(u8, LayeredTextFacts)],
    parents: &[(u8, u8)],
    window_id: u8,
    original: u8,
    hit: u8,
) -> bool {
    let under_window_calls = std::cell::Cell::new(0usize);
    let ok = layered_text_overlay_allowed(
        &original,
        &hit,
        || false,
        || Ok(()),
        |id| Ok(Some(*id)),
        |id, _, _| {
            Ok(facts
                .iter()
                .find(|(n, _)| n == id)
                .map(|(_, f)| *f)
                .unwrap_or_else(|| base(OverlayRole::Other)))
        },
        |id| {
            Ok(parents
                .iter()
                .find(|(n, _)| n == id)
                .map_or(ParentStep::RootEnd, |(_, p)| ParentStep::Parent(*p)))
        },
        |id| Ok(*id == window_id),
        |id| {
            under_window_calls.set(under_window_calls.get() + 1);
            Ok(facts
                .iter()
                .find(|(n, _)| n == id)
                .map(|(_, f)| f.same_window)
                .unwrap_or(true))
        },
        |lhs, rhs| Ok(lhs == rhs),
    )
    .unwrap();
    assert!(
        under_window_calls.get() <= 3,
        "verify_under_window must stay bounded at <= 3 calls, got {}",
        under_window_calls.get()
    );
    ok
}

#[test]
fn monaco_hidden_textarea_covered_by_same_window_view_lines_passes() {
    // Tree: Window(99) -> UIADocument(10) -> MonacoGroup(20) -> { UIAEdit(1), LinesGroup(2) -> UIAText(3) }
    let parents = [(1, 20), (2, 20), (3, 2), (20, 10), (10, 99)];
    let facts = [
        (1, base(OverlayRole::Edit)),
        (2, base(OverlayRole::Group)),
        (3, base(OverlayRole::Text)),
        (20, base(OverlayRole::Group)),
        (10, base(OverlayRole::Document)),
    ];
    assert!(eval(&facts, &parents, 99, 1, 3));
    assert!(eval(&facts, &parents, 99, 1, 2));

    // resolve_same_window_occlusion clears LayeredTextOverlay ONLY when on-screen & unblocked.
    assert_eq!(
        resolve_same_window_occlusion(
            HitMatch::LayeredTextOverlay,
            false,
            false,
            Some(false),
            true
        ),
        Some(false)
    );
    assert_eq!(
        resolve_same_window_occlusion(HitMatch::LayeredTextOverlay, false, true, Some(false), true),
        Some(true)
    );
    assert_eq!(
        resolve_same_window_occlusion(HitMatch::LayeredTextOverlay, false, false, Some(true), true),
        Some(true)
    );
    assert_eq!(
        resolve_same_window_occlusion(
            HitMatch::LayeredTextOverlay,
            false,
            false,
            Some(false),
            false
        ),
        Some(true)
    );
}

#[test]
fn layered_text_overlay_rejects_password_disabled_interactive_document_dialog_and_cycles() {
    let parents = [(1, 20), (3, 20), (20, 99)];

    // 1. Password or non-plain UIAEdit MUST fail closed.
    let mut pw = base(OverlayRole::Edit);
    pw.plain_non_password = false;
    assert!(!eval(
        &[
            (1, pw),
            (3, base(OverlayRole::Text)),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));

    // 2. Disabled or read-only UIAEdit MUST fail closed.
    let mut disabled = base(OverlayRole::Edit);
    disabled.enabled = false;
    assert!(!eval(
        &[
            (1, disabled),
            (3, base(OverlayRole::Text)),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));
    let mut readonly = base(OverlayRole::Edit);
    readonly.writable = false;
    assert!(!eval(
        &[
            (1, readonly),
            (3, base(OverlayRole::Text)),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));

    // 3. Interactive overlay (UIAButton / UIAHyperlink / non-passive UIAGroup) MUST fail closed.
    let mut clickable_group = base(OverlayRole::Group);
    clickable_group.passive_overlay = false;
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, clickable_group),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, base(OverlayRole::Other)),
            (20, base(OverlayRole::Group))
        ],
        &parents,
        99,
        1,
        3
    ));

    // 4. Foreign PID, foreign window, or point outside bounds MUST fail closed.
    for mut bad in [
        base(OverlayRole::Text),
        base(OverlayRole::Text),
        base(OverlayRole::Text),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, mut f)| {
        match i {
            0 => f.same_provider = false,
            1 => f.same_window = false,
            _ => f.contains_point = false,
        }
        f
    }) {
        bad.role = OverlayRole::Text;
        assert!(!eval(
            &[
                (1, base(OverlayRole::Edit)),
                (3, bad),
                (20, base(OverlayRole::Group))
            ],
            &parents,
            99,
            1,
            3
        ));
    }

    // 5. Dialog / popup / ARIA alert / alertdialog (even on zh-CN localized Windows) / UIAWindow MUST fail closed.
    assert_eq!(
        classify_uia_overlay_role(Some("UIAGroup"), Some(true), None, None),
        OverlayRole::DialogOrPopup
    );
    assert_eq!(
        classify_uia_overlay_role(Some("UIAGroup"), Some(false), Some("alert"), Some("警告")),
        OverlayRole::DialogOrPopup
    );
    assert_eq!(
        classify_uia_overlay_role(Some("UIAGroup"), Some(false), None, Some("alert dialog")),
        OverlayRole::DialogOrPopup
    );
    assert_eq!(
        classify_uia_overlay_role(Some("UIAGroup"), Some(false), Some("button"), Some("按钮")),
        OverlayRole::Other
    );
    assert_eq!(
        classify_uia_overlay_role(Some("UIADocument"), Some(false), None, None),
        OverlayRole::Document
    );
    assert_eq!(
        classify_uia_overlay_role(Some("UIAButton"), Some(false), None, None),
        OverlayRole::Other
    );
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, base(OverlayRole::Text)),
            (20, base(OverlayRole::Group)),
            (30, base(OverlayRole::DialogOrPopup)),
        ],
        &[(1, 20), (3, 30), (30, 20), (20, 99)],
        99,
        1,
        3
    ));

    // 6. Page-wide UIADocument is NOT an allowed common container.
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, base(OverlayRole::Text)),
            (10, base(OverlayRole::Document)),
        ],
        &[(1, 10), (3, 10), (10, 99)],
        99,
        1,
        3
    ));

    // 7. Passive UIAText inside a sibling UIAButton/UIAHyperlink or clickable UIAGroup MUST fail closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, base(OverlayRole::Text)),
            (40, base(OverlayRole::Other)), // UIAButton / UIAHyperlink
            (20, base(OverlayRole::Group)),
        ],
        &[(1, 20), (3, 40), (40, 20), (20, 99)],
        99,
        1,
        3
    ));
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, base(OverlayRole::Text)),
            (41, clickable_group),
            (20, base(OverlayRole::Group)),
        ],
        &[(1, 20), (3, 41), (41, 20), (20, 99)],
        99,
        1,
        3
    ));

    // 8. Symmetric mirror: `original` inside a non-passive UIAGroup sharing a higher passive
    //    container with `hit` MUST fail closed.
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, base(OverlayRole::Text)),
            (42, clickable_group),
            (20, base(OverlayRole::Group)),
        ],
        &[(1, 42), (42, 20), (3, 20), (20, 99)],
        99,
        1,
        3
    ));

    // 8b. Enclosing interactive control (`UIAButton(30) -> PassiveGroup(20) -> { UIAEdit(1), UIAText(3) }`)
    //     MUST fail closed on Chain 1 instead of breaking and allowing `20` to match.
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, base(OverlayRole::Text)),
            (20, base(OverlayRole::Group)),
            (30, base(OverlayRole::Other)), // UIAButton
        ],
        &[(1, 20), (3, 20), (20, 30), (30, 99)],
        99,
        1,
        3
    ));

    // 8c. Scroll-clipped/offscreen target or hit (`onscreen == false`) MUST fail closed.
    let mut offscreen_edit = base(OverlayRole::Edit);
    offscreen_edit.onscreen = false;
    assert!(!eval(
        &[
            (1, offscreen_edit),
            (3, base(OverlayRole::Text)),
            (20, base(OverlayRole::Group)),
        ],
        &parents,
        99,
        1,
        3
    ));

    // 9. Parent cycle on either chain fails closed cleanly without hanging.
    assert!(!eval(
        &[
            (1, base(OverlayRole::Edit)),
            (3, base(OverlayRole::Text)),
            (20, base(OverlayRole::Group)),
            (21, base(OverlayRole::Group)),
        ],
        &[(1, 20), (20, 21), (21, 20), (3, 20)],
        99,
        1,
        3
    ));

    // 10. Deadline expiring before acceptance or `same_element == false` fails closed.
    let expired = std::cell::Cell::new(false);
    let timed_out = layered_text_overlay_allowed(
        &1u8,
        &3u8,
        || expired.get(),
        || Ok(()),
        |id| Ok(Some(*id)),
        |id, _, _| {
            if *id == 20 {
                expired.set(true);
            }
            Ok(match *id {
                1 => base(OverlayRole::Edit),
                3 => base(OverlayRole::Text),
                20 => base(OverlayRole::Group),
                _ => base(OverlayRole::Other),
            })
        },
        |id| {
            Ok(parents
                .iter()
                .find(|(n, _)| n == id)
                .map_or(ParentStep::RootEnd, |(_, p)| ParentStep::Parent(*p)))
        },
        |id| Ok(*id == 99),
        |_| Ok(true),
        |lhs, rhs| Ok(lhs == rhs),
    )
    .unwrap();
    assert!(!timed_out);

    let mismatch_el = layered_text_overlay_allowed(
        &1u8,
        &3u8,
        || false,
        || Ok(()),
        |id| Ok(Some(*id)),
        |id, _, _| {
            Ok(match *id {
                1 => base(OverlayRole::Edit),
                3 => base(OverlayRole::Text),
                20 => base(OverlayRole::Group),
                _ => base(OverlayRole::Other),
            })
        },
        |id| {
            Ok(parents
                .iter()
                .find(|(n, _)| n == id)
                .map_or(ParentStep::RootEnd, |(_, p)| ParentStep::Parent(*p)))
        },
        |id| Ok(*id == 99),
        |_| Ok(true),
        |_, _| Ok(false),
    )
    .unwrap();
    assert!(!mismatch_el);
}

#[test]
fn deep_monaco_view_line_beyond_descendant_cap_and_pointer_ancestry_aligns() {
    use crate::uia_ancestry::{
        HIT_ANCESTOR_MAX_STEPS, HIT_DESCENDANT_MAX_STEPS, PointerAncestry, classify_hit_match,
    };

    // Deep Electron/VS Code DOM (> 20 hops and > 32 hops below Desktop root 0):
    // 0 = Desktop -> 1 = Window -> 2..=34 = wrapper chain -> 35 = UIADocument ->
    // 36 = MonacoGroup -> { 37 = UIAEdit, 38 = ViewLinesGroup -> 39 = UIAText (view-line) }
    // Plus 40 = sibling modal dialog under 36, 41 = UIAText inside modal dialog.
    let parent_fn = |node: &u8| -> Result<Option<u8>> {
        match *node {
            0 => Ok(None),
            37 | 38 | 40 => Ok(Some(36)),
            39 => Ok(Some(38)),
            41 => Ok(Some(40)),
            n => Ok(Some(n - 1)),
        }
    };

    // 1. In a 39-hop deep VS Code tree, Pass 1 (0..=16) cannot reach Desktop root,
    //    so `classify_hit_match` returns `HitMatch::Unknown` rather than `OtherElement`.
    let raw_match = classify_hit_match(
        &37u8,
        39u8,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        |n| Ok(Some(*n)),
        |a, b| Ok(Some(a == b)),
        parent_fn,
    )
    .unwrap();
    assert_eq!(raw_match, HitMatch::Unknown);

    // 2. `should_check_layered_text_overlay` admits BOTH `OtherElement` and `Unknown`
    //    strictly when `check_layered_text == true` (plain UIAEdit), never Matched/Ancestor.
    assert!(should_check_layered_text_overlay(raw_match, true));
    assert!(should_check_layered_text_overlay(
        HitMatch::OtherElement,
        true
    ));
    assert!(!should_check_layered_text_overlay(raw_match, false));
    assert!(!should_check_layered_text_overlay(HitMatch::Matched, true));
    assert!(!should_check_layered_text_overlay(
        HitMatch::AncestorContainer,
        true
    ));

    // 3. Full layered-text equivalence on the 39-hop deep sibling `.view-line` succeeds
    //    and promotes `HitMatch::Unknown` -> `HitMatch::LayeredTextOverlay` -> unoccluded.
    let mut parents = Vec::new();
    for n in 1u8..=36 {
        parents.push((n, n - 1));
    }
    parents.extend([(37, 36), (38, 36), (39, 38), (40, 36), (41, 40)]);
    let facts = [
        (35, base(OverlayRole::Document)),
        (36, base(OverlayRole::Group)),
        (37, base(OverlayRole::Edit)),
        (38, base(OverlayRole::Group)),
        (39, base(OverlayRole::Text)),
        (40, base(OverlayRole::DialogOrPopup)),
        (41, base(OverlayRole::Text)),
    ];
    assert!(eval(&facts, &parents, 1, 37, 39));
    assert_eq!(
        resolve_same_window_occlusion(
            HitMatch::LayeredTextOverlay,
            false,
            false,
            Some(false),
            true
        ),
        Some(false)
    );

    // 4. Deep sibling modal dialog text (node 41) also yields `HitMatch::Unknown`,
    //    but `layered_text_overlay_allowed` rejects it so occlusion stays `None` (fail closed).
    let modal_match = classify_hit_match(
        &37u8,
        41u8,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        |n| Ok(Some(*n)),
        |a, b| Ok(Some(a == b)),
        parent_fn,
    )
    .unwrap();
    assert_eq!(modal_match, HitMatch::Unknown);
    assert!(!eval(&facts, &parents, 1, 37, 41));
    assert_eq!(
        resolve_same_window_occlusion(modal_match, false, false, Some(false), true),
        None
    );

    // 5. `PointerAncestry` aligns deep >32-hop foreground clicks: only wanted targets
    //    that were never matched along the 32-hop loop qualify for layered-text fallback.
    let mut deep_wanted = PointerAncestry::new(true);
    for _ in 0..32 {
        assert!(!deep_wanted.visit(false, false).unwrap());
    }
    assert!(deep_wanted.should_try_layered_text_on_incomplete());

    let mut deep_seen = PointerAncestry::new(true);
    assert!(!deep_seen.visit(false, true).unwrap());
    assert!(!deep_seen.should_try_layered_text_on_incomplete());

    let mut deep_unwanted = PointerAncestry::new(false);
    assert!(!deep_unwanted.visit(false, false).unwrap());
    assert!(!deep_unwanted.should_try_layered_text_on_incomplete());

    // 6. Transient COM parent-lookup error (`ParentStep::Unavailable`) above a shared
    //    passive container MUST fail closed (`false`), never silently keep Chain 1 ancestors.
    let com_parent_err = layered_text_overlay_allowed(
        &37u8,
        &39u8,
        || false,
        || Ok(()),
        |n| Ok(Some(*n)),
        |id, _, _| {
            Ok(facts
                .iter()
                .find(|(n, _)| n == id)
                .map(|(_, f)| *f)
                .unwrap_or_else(|| base(OverlayRole::Other)))
        },
        |id| match *id {
            37 | 38 => Ok(ParentStep::Parent(36)),
            39 => Ok(ParentStep::Parent(38)),
            // Simulate COM failure reading parent of shared PassiveGroup(36):
            // could conceal an enclosing UIAButton or DialogOrPopup above 36!
            36 => Ok(ParentStep::Unavailable),
            _ => Ok(ParentStep::RootEnd),
        },
        |id| Ok(*id == 1),
        |_| Ok(true),
        |lhs, rhs| Ok(lhs == rhs),
    )
    .unwrap();
    assert!(
        !com_parent_err,
        "COM parent error above shared passive group must fail closed"
    );
}
