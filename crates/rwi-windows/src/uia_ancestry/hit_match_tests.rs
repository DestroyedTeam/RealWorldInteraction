use super::*;
use crate::uia_semantics::resolve_same_window_occlusion;

fn id_key(node: &usize) -> Result<Option<usize>> {
    Ok(Some(*node))
}

#[test]
fn classify_hit_match_recognizes_deep_unfocused_iframe_ancestor_and_blocks_overlays() {
    // Tree layout (0 = Desktop root, parent(n) = n - 1 along main chain 0..=40):
    // - 0: Desktop
    // - 1..=20: Chrome_WidgetWin_1 -> ... -> outer UIADocument (node 20, >16 hops from desktop!)
    // - 21..=35: Shadow DOM wrappers -> iframe UIADocument -> iframe UIAEdit (node 35, 15 hops below node 20!)
    // - 100: sibling modal overlay whose parent is outer UIADocument (node 20)
    let parent_fn = |node: &usize| -> Result<Option<usize>> {
        match *node {
            0 => Ok(None),
            100 => Ok(Some(20)),
            n => Ok(Some(n - 1)),
        }
    };

    // 1. Exact target hit -> Matched -> unoccluded.
    let exact = classify_hit_match(
        &35usize,
        35usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        parent_fn,
    )
    .unwrap();
    assert_eq!(exact, HitMatch::Matched);
    assert_eq!(
        resolve_same_window_occlusion(exact, false, false, Some(false), true),
        Some(false)
    );

    // 2. Unfocused iframe: ElementFromPoint returns outer UIADocument (node 20), which is
    //    20 hops below Desktop (> HIT_DESCENDANT_MAX_STEPS=16) and 15 hops above iframe UIAEdit (node 35).
    let iframe_compares = std::cell::Cell::new(0usize);
    let iframe_ancestor = classify_hit_match(
        &35usize,
        20usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| {
            iframe_compares.set(iframe_compares.get() + 1);
            Ok(Some(a == b))
        },
        parent_fn,
    )
    .unwrap();
    assert_eq!(iframe_ancestor, HitMatch::AncestorContainer);
    assert_eq!(
        iframe_compares.get(),
        (HIT_DESCENDANT_MAX_STEPS + 1) + 15,
        "O(N) identity cycle tracking must add zero extra same_element COM calls"
    );
    assert_eq!(
        resolve_same_window_occlusion(iframe_ancestor, false, false, Some(false), true),
        Some(false)
    );
    // Window blocked / offscreen / outside-window still fail closed even for AncestorContainer.
    assert_eq!(
        resolve_same_window_occlusion(iframe_ancestor, false, true, Some(false), true),
        Some(true)
    );
    assert_eq!(
        resolve_same_window_occlusion(iframe_ancestor, false, false, Some(true), true),
        Some(true)
    );
    assert_eq!(
        resolve_same_window_occlusion(iframe_ancestor, false, false, Some(false), false),
        Some(true)
    );

    // 3. Same-window sibling modal overlay (node 100 under node 10, <= 16 hops to desktop) -> OtherElement -> occluded.
    let shallow_parent = |node: &usize| -> Result<Option<usize>> {
        match *node {
            0 => Ok(None),
            100 => Ok(Some(10)),
            n => Ok(Some(n - 1)),
        }
    };
    let sibling_overlay = classify_hit_match(
        &24usize,
        100usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        shallow_parent,
    )
    .unwrap();
    assert_eq!(sibling_overlay, HitMatch::OtherElement);
    assert_eq!(
        resolve_same_window_occlusion(sibling_overlay, false, false, Some(false), true),
        Some(true)
    );

    // 4. Desktop root (parent == None) is NEVER treated as AncestorContainer.
    let desktop_hit = classify_hit_match(
        &35usize,
        0usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        parent_fn,
    )
    .unwrap();
    assert_eq!(desktop_hit, HitMatch::OtherElement);

    // 5. Deep sibling overlay whose chain exceeds descendant cap fails closed (Unknown, never false).
    let deep_sibling = classify_hit_match(
        &35usize,
        100usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        parent_fn,
    )
    .unwrap();
    assert_eq!(deep_sibling, HitMatch::Unknown);
    assert_eq!(
        resolve_same_window_occlusion(deep_sibling, false, false, Some(false), true),
        None
    );

    // 6. COM comparison error, unreadable node key, and cancellation propagate cleanly / fail closed.
    let com_err = classify_hit_match(
        &35usize,
        20usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |_, _| Ok(None),
        parent_fn,
    )
    .unwrap();
    assert_eq!(com_err, HitMatch::Unknown);

    let unreadable_key = classify_hit_match(
        &35usize,
        20usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        |_| Ok::<Option<usize>, _>(None),
        |a, b| Ok(Some(a == b)),
        parent_fn,
    )
    .unwrap();
    assert_eq!(unreadable_key, HitMatch::Unknown);

    let aborted = classify_hit_match(
        &35usize,
        20usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |_, _| Ok(Some(false)),
        |_| Err(fault("operation_cancelled", "cancelled")),
    )
    .unwrap_err();
    assert_eq!(aborted.code, "operation_cancelled");

    // 7. Deadline expiring DURING same_element (Pass 1 or Pass 2) or right before Pass 2
    //    must fail closed with Unknown rather than accepting late positive evidence.
    let expired = std::cell::Cell::new(false);
    let late_match = classify_hit_match(
        &35usize,
        35usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || expired.get(),
        || Ok(()),
        id_key,
        |a, b| {
            expired.set(true);
            Ok(Some(a == b))
        },
        parent_fn,
    )
    .unwrap();
    assert_eq!(late_match, HitMatch::Unknown);

    let expired_p2 = std::cell::Cell::new(false);
    let late_ancestor = classify_hit_match(
        &3usize,
        1usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || expired_p2.get(),
        || Ok(()),
        id_key,
        |a, b| {
            if *a == 1 && *b == 1 {
                expired_p2.set(true);
                Ok(Some(true))
            } else {
                Ok(Some(false))
            }
        },
        parent_fn,
    )
    .unwrap();
    assert_eq!(late_ancestor, HitMatch::Unknown);

    let expired_transition = std::cell::Cell::new(false);
    let target_parent_called = std::cell::Cell::new(false);
    let transition_timeout = classify_hit_match(
        &35usize,
        1usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || expired_transition.get(),
        || Ok(()),
        id_key,
        |_, _| Ok(Some(false)),
        |node| {
            if *node == 35 {
                target_parent_called.set(true);
            }
            if *node == 0 {
                expired_transition.set(true);
            }
            parent_fn(node)
        },
    )
    .unwrap();
    assert_eq!(transition_timeout, HitMatch::Unknown);
    assert!(
        !target_parent_called.get(),
        "Pass 2 must check deadline before calling parent_of(target)"
    );
}

#[test]
fn classify_hit_match_detects_all_cycles_including_long_rings_and_two_node_hit_target_cycle() {
    // 1. Self-loop on hit_root: parent(H) == H, parent(T) == H -> Unknown before Pass 2.
    let target_parent_called = std::cell::Cell::new(false);
    let self_loop_hit = classify_hit_match(
        &2usize,
        1usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        |node| match *node {
            1 => Ok(Some(1)),
            2 => {
                target_parent_called.set(true);
                Ok(Some(1))
            }
            _ => Ok(None),
        },
    )
    .unwrap();
    assert_eq!(self_loop_hit, HitMatch::Unknown);
    assert!(
        !target_parent_called.get(),
        "self-loop on hit_root must fail closed before entering Pass 2"
    );

    // 2. 2-node cycle in Pass 1: H(10) -> 11 -> 10 with parent(T=20) == H(10) -> Unknown.
    let two_cycle_hit = classify_hit_match(
        &20usize,
        10usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        |node| match *node {
            10 => Ok(Some(11)),
            11 => Ok(Some(10)),
            20 => Ok(Some(10)),
            _ => Ok(None),
        },
    )
    .unwrap();
    assert_eq!(two_cycle_hit, HitMatch::Unknown);

    // 3. 2-node cycle through target & hit: H(10) -> T(20) -> H(10) must NOT return Matched!
    let hit_target_cycle = classify_hit_match(
        &20usize,
        10usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        |node| match *node {
            10 => Ok(Some(20)),
            20 => Ok(Some(10)),
            _ => Ok(None),
        },
    )
    .unwrap();
    assert_eq!(hit_target_cycle, HitMatch::Unknown);

    // 4. 18-node ring (> HIT_DESCENDANT_MAX_STEPS=16) starting at H(100..=117 -> 100) with
    //    parent(T=200) == H(100) must NOT be accepted as AncestorContainer!
    let ring_18 = classify_hit_match(
        &200usize,
        100usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        |node| match *node {
            200 => Ok(Some(100)),
            117 => Ok(Some(100)),
            n if (100..117).contains(&n) => Ok(Some(n + 1)),
            _ => Ok(None),
        },
    )
    .unwrap();
    assert_eq!(ring_18, HitMatch::Unknown);

    // 5. Cross-pass ring: T(200) -> H(100) -> 101 -> ... -> 118 -> T(200) -> Unknown!
    let cross_pass_ring = classify_hit_match(
        &200usize,
        100usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        |node| match *node {
            200 => Ok(Some(100)),
            118 => Ok(Some(200)),
            n if (100..118).contains(&n) => Ok(Some(n + 1)),
            _ => Ok(None),
        },
    )
    .unwrap();
    assert_eq!(cross_pass_ring, HitMatch::Unknown);

    // 6. Self-loop & 2-node cycle on target in Pass 2 -> Unknown.
    let self_loop_target = classify_hit_match(
        &2usize,
        1usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        |node| match *node {
            0 => Ok(None),
            1 => Ok(Some(0)),
            2 => Ok(Some(2)),
            _ => Ok(None),
        },
    )
    .unwrap();
    assert_eq!(self_loop_target, HitMatch::Unknown);

    let two_cycle_target = classify_hit_match(
        &20usize,
        1usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| Ok(Some(a == b)),
        |node| match *node {
            0 => Ok(None),
            1 => Ok(Some(0)),
            20 => Ok(Some(21)),
            21 => Ok(Some(22)),
            22 => Ok(Some(21)),
            _ => Ok(None),
        },
    )
    .unwrap();
    assert_eq!(two_cycle_target, HitMatch::Unknown);
}

#[test]
fn classify_hit_match_enforces_exact_descendant_hop_bound_and_linear_comparison_budget() {
    let parent_fn = |node: &usize| -> Result<Option<usize>> {
        if *node == 0 {
            Ok(None)
        } else {
            Ok(Some(node - 1))
        }
    };

    // 15 & 16 hops -> Matched; 17 hops -> Unknown.
    assert_eq!(
        classify_hit_match(
            &5usize,
            20usize,
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || false,
            || Ok(()),
            id_key,
            |a, b| Ok(Some(a == b)),
            parent_fn,
        )
        .unwrap(),
        HitMatch::Matched
    );
    assert_eq!(
        classify_hit_match(
            &5usize,
            21usize,
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || false,
            || Ok(()),
            id_key,
            |a, b| Ok(Some(a == b)),
            parent_fn,
        )
        .unwrap(),
        HitMatch::Matched
    );
    assert_eq!(
        classify_hit_match(
            &5usize,
            22usize,
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || false,
            || Ok(()),
            id_key,
            |a, b| Ok(Some(a == b)),
            parent_fn,
        )
        .unwrap(),
        HitMatch::Unknown
    );
    assert_eq!(
        classify_hit_match(
            &0usize,
            16usize,
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || false,
            || Ok(()),
            id_key,
            |a, b| Ok(Some(a == b)),
            parent_fn,
        )
        .unwrap(),
        HitMatch::Matched
    );
    assert_eq!(
        classify_hit_match(
            &0usize,
            17usize,
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || false,
            || Ok(()),
            id_key,
            |a, b| Ok(Some(a == b)),
            parent_fn,
        )
        .unwrap(),
        HitMatch::Unknown
    );

    // 96-hop deep ancestor: same_element calls MUST stay strictly O(N) (<= 17 + 96 = 113).
    let deep_compares = std::cell::Cell::new(0usize);
    let deep_96 = classify_hit_match(
        &116usize,
        20usize,
        HIT_DESCENDANT_MAX_STEPS,
        HIT_ANCESTOR_MAX_STEPS,
        || false,
        || Ok(()),
        id_key,
        |a, b| {
            deep_compares.set(deep_compares.get() + 1);
            Ok(Some(a == b))
        },
        parent_fn,
    )
    .unwrap();
    assert_eq!(deep_96, HitMatch::AncestorContainer);
    assert!(
        deep_compares.get() <= HIT_DESCENDANT_MAX_STEPS + 1 + HIT_ANCESTOR_MAX_STEPS,
        "96-hop comparison count {} exceeded linear bound {}",
        deep_compares.get(),
        HIT_DESCENDANT_MAX_STEPS + 1 + HIT_ANCESTOR_MAX_STEPS
    );
}
