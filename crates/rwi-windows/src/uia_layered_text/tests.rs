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
        |id| Ok(parents.iter().find(|(n, _)| n == id).map(|(_, p)| *p)),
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
        |id| Ok(parents.iter().find(|(n, _)| n == id).map(|(_, p)| *p)),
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
        |id| Ok(parents.iter().find(|(n, _)| n == id).map(|(_, p)| *p)),
        |id| Ok(*id == 99),
        |_| Ok(true),
        |_, _| Ok(false),
    )
    .unwrap();
    assert!(!mismatch_el);
}
