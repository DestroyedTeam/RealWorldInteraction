//! One fresh pointer ancestry proof, with the existing root/target depth bounds.
use crate::uia_semantics::{HitMatch, UIA_TREE_RAW_MAX_DEPTH};
use rwi_core::{Result, fault};

/// Maximum upward hops from `ElementFromPoint` to prove `hit_root` is `target`
/// itself or a descendant of `target`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const HIT_DESCENDANT_MAX_STEPS: usize = 16;

/// Maximum upward hops from `target` to prove `hit_root` is a non-desktop
/// ancestor container of `target` (e.g. Chromium/Edge outer `UIADocument`,
/// Shadow DOM wrapper, unfocused `<iframe>` container, or JavaFX/Avalonia host).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const HIT_ANCESTOR_MAX_STEPS: usize = UIA_TREE_RAW_MAX_DEPTH;

pub(crate) struct PointerAncestry {
    visited: usize,
    target_seen: bool,
    wanted: bool,
}
impl PointerAncestry {
    pub fn new(wanted: bool) -> Self {
        Self {
            visited: 0,
            target_seen: false,
            wanted,
        }
    }
    pub fn needs_target(&self) -> bool {
        self.wanted && !self.target_seen && self.visited < 8
    }
    pub fn visit(&mut self, root: bool, target: bool) -> Result<bool> {
        if self.visited >= 32 {
            return Err(fault(
                "uia_ancestry_incomplete",
                "Pointer root ancestry exceeded 32 levels; no input.",
            ));
        }
        self.target_seen |= self.needs_target() && target;
        self.visited += 1;
        if root {
            if self.wanted && !self.target_seen {
                return Err(fault(
                    "pointer_target_changed",
                    "Fresh hit ancestry does not identify the grounded element within eight levels; no input.",
                ));
            }
            return Ok(true);
        }
        Ok(false)
    }
}

/// Bounded ancestor walk proving `current` reaches `root` within `max_depth`
/// parent hops and before `deadline_exceeded()` triggers
/// (`RWI-TICKET-20261209-015`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn walk_under_root_until<N>(
    mut current: N,
    max_depth: usize,
    mut deadline_exceeded: impl FnMut() -> bool,
    mut checkpoint_step: impl FnMut() -> Result<()>,
    mut is_root: impl FnMut(&N) -> Result<bool>,
    mut parent_of: impl FnMut(&N) -> Result<Option<N>>,
) -> Result<()> {
    for _ in 0..=max_depth {
        checkpoint_step()?;
        if deadline_exceeded() {
            return Err(fault(
                "uia_ancestry_budget_expired",
                "Element ancestry check exceeded its bounded deadline; no input.",
            ));
        }
        if is_root(&current)? {
            return Ok(());
        }
        match parent_of(&current)? {
            Some(parent) => current = parent,
            None => {
                return Err(fault(
                    "uia_wrong_root",
                    "Focused/value element is not a descendant of the allocated native window.",
                ));
            }
        }
    }
    Err(fault(
        "uia_ancestry_incomplete",
        &format!("Could not attest element ancestry within {max_depth} levels; no input."),
    ))
}

/// Classify the relationship between an observed element `target` and
/// `ElementFromPoint(center)` (`hit_root`) within the same top-level window.
///
/// 1. Pass 1 walks up from `hit_root` (up to `max_descendant_steps`) to check
///    whether `hit_root` is `target` itself or a descendant (`HitMatch::Matched`).
/// 2. Pass 2 checks whether a non-desktop `hit_root` (`hit_has_parent == true`)
///    is a strict ancestor container of `target` (up to `max_ancestor_steps`),
///    even when `hit_root` itself is deeper than `max_descendant_steps` below
///    the Desktop root (common for Chromium/Edge outer `UIADocument` / Shadow
///    DOM wrappers above an unfocused `<iframe>` control).
/// 3. Same-window sibling overlays/modals are never ancestors of `target` and
///    therefore resolve to `HitMatch::OtherElement` (occluded) when both walks
///    reach root, or `HitMatch::Unknown` (fail-closed) if depth/deadline/COM
///    errors prevent proof. Desktop root (`!hit_has_parent`) is never accepted
///    as `AncestorContainer`.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn classify_hit_match<N: Clone>(
    target: &N,
    hit_root: N,
    max_descendant_steps: usize,
    max_ancestor_steps: usize,
    mut deadline_exceeded: impl FnMut() -> bool,
    mut checkpoint_step: impl FnMut() -> Result<()>,
    mut same_element: impl FnMut(&N, &N) -> Result<Option<bool>>,
    mut parent_of: impl FnMut(&N) -> Result<Option<N>>,
) -> Result<HitMatch> {
    let mut cur = hit_root.clone();
    let mut hit_has_parent = false;
    let mut hit_reached_root = false;
    for step in 0..max_descendant_steps {
        checkpoint_step()?;
        if deadline_exceeded() {
            return Ok(HitMatch::Unknown);
        }
        match same_element(target, &cur)? {
            Some(true) => {
                checkpoint_step()?;
                if deadline_exceeded() {
                    return Ok(HitMatch::Unknown);
                }
                return Ok(HitMatch::Matched);
            }
            Some(false) => {}
            None => return Ok(HitMatch::Unknown),
        }
        match parent_of(&cur) {
            Ok(Some(p)) => {
                if step == 0 {
                    hit_has_parent = true;
                }
                cur = p;
            }
            Ok(None) => {
                hit_reached_root = true;
                break;
            }
            Err(err)
                if crate::uia_walk::is_abort_fault(&err)
                    || err.code == "lease_expired_during_dispatch" =>
            {
                return Err(err);
            }
            Err(_) => return Ok(HitMatch::Unknown),
        }
    }
    if hit_has_parent {
        checkpoint_step()?;
        if deadline_exceeded() {
            return Ok(HitMatch::Unknown);
        }
        let mut anc = match parent_of(target) {
            Ok(Some(p)) => p,
            Ok(None) => {
                return Ok(if hit_reached_root {
                    HitMatch::OtherElement
                } else {
                    HitMatch::Unknown
                });
            }
            Err(err)
                if crate::uia_walk::is_abort_fault(&err)
                    || err.code == "lease_expired_during_dispatch" =>
            {
                return Err(err);
            }
            Err(_) => return Ok(HitMatch::Unknown),
        };
        let mut anc_reached_root = false;
        for _ in 0..max_ancestor_steps {
            checkpoint_step()?;
            if deadline_exceeded() {
                return Ok(HitMatch::Unknown);
            }
            match same_element(&anc, &hit_root)? {
                Some(true) => {
                    checkpoint_step()?;
                    if deadline_exceeded() {
                        return Ok(HitMatch::Unknown);
                    }
                    return Ok(HitMatch::AncestorContainer);
                }
                Some(false) => {}
                None => return Ok(HitMatch::Unknown),
            }
            match parent_of(&anc) {
                Ok(Some(p)) => anc = p,
                Ok(None) => {
                    anc_reached_root = true;
                    break;
                }
                Err(err)
                    if crate::uia_walk::is_abort_fault(&err)
                        || err.code == "lease_expired_during_dispatch" =>
                {
                    return Err(err);
                }
                Err(_) => return Ok(HitMatch::Unknown),
            }
        }
        return Ok(if hit_reached_root && anc_reached_root {
            HitMatch::OtherElement
        } else {
            HitMatch::Unknown
        });
    }
    Ok(if hit_reached_root {
        HitMatch::OtherElement
    } else {
        HitMatch::Unknown
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn target_alone_never_proves_root_and_a_new_sample_has_no_cached_authority() {
        let mut p = PointerAncestry::new(true);
        assert!(!p.visit(false, true).unwrap());
        assert!(p.visit(true, false).unwrap());
        assert_eq!(
            PointerAncestry::new(true)
                .visit(true, false)
                .unwrap_err()
                .code,
            "pointer_target_changed"
        );
        assert!(PointerAncestry::new(false).visit(true, false).unwrap());
    }
    #[test]
    fn target_depth_eight_is_allowed_but_nine_is_not() {
        for depth in [7, 8] {
            let mut p = PointerAncestry::new(true);
            for _ in 0..depth {
                assert!(!p.visit(false, false).unwrap());
            }
            let result = p.visit(true, true);
            assert_eq!(result.is_ok(), depth == 7);
        }
    }
    #[test]
    fn root_budget_is_thirty_two_and_foreign_trees_fail_closed() {
        let mut p = PointerAncestry::new(false);
        for _ in 0..31 {
            assert!(!p.visit(false, false).unwrap());
        }
        assert!(p.visit(true, false).unwrap());
        let mut p = PointerAncestry::new(true);
        for _ in 0..32 {
            assert!(!p.visit(false, true).unwrap());
        }
        assert_eq!(
            p.visit(true, true).unwrap_err().code,
            "uia_ancestry_incomplete"
        );
    }

    #[test]
    fn walk_under_root_until_stops_immediately_on_budget_expiry() {
        let hops = std::cell::Cell::new(0usize);
        let err = walk_under_root_until(
            0usize,
            96,
            || hops.get() >= 3,
            || Ok(()),
            |_| Ok(false),
            |n| {
                hops.set(hops.get() + 1);
                Ok(Some(n + 1))
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "uia_ancestry_budget_expired");
        assert_eq!(
            hops.get(),
            3,
            "must stop immediately when caller deadline expires"
        );
    }

    #[test]
    fn walk_under_root_until_fails_immediately_when_deadline_already_expired_on_first_hop() {
        let is_root_calls = std::cell::Cell::new(0usize);
        let parent_calls = std::cell::Cell::new(0usize);
        let err = walk_under_root_until(
            0usize,
            96,
            || true,
            || Ok(()),
            |_| {
                is_root_calls.set(is_root_calls.get() + 1);
                Ok(true)
            },
            |n| {
                parent_calls.set(parent_calls.get() + 1);
                Ok(Some(n + 1))
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "uia_ancestry_budget_expired");
        assert_eq!(
            (is_root_calls.get(), parent_calls.get()),
            (0, 0),
            "already-expired deadline must fail on first hop without touching UIA tree"
        );
    }

    #[test]
    fn walk_under_root_until_handles_root_cancel_wrong_root_and_depth_limit() {
        // Reaches root at hop 2.
        assert!(
            walk_under_root_until(
                2usize,
                8,
                || false,
                || Ok(()),
                |n| Ok(*n == 0),
                |n| Ok(n.checked_sub(1)),
            )
            .is_ok()
        );
        // Orphan element fails closed with uia_wrong_root.
        let orphan =
            walk_under_root_until(1usize, 8, || false, || Ok(()), |_| Ok(false), |_| Ok(None))
                .unwrap_err();
        assert_eq!(orphan.code, "uia_wrong_root");
        // Exceeding max_depth fails closed with uia_ancestry_incomplete.
        let too_deep = walk_under_root_until(
            0usize,
            2,
            || false,
            || Ok(()),
            |_| Ok(false),
            |n| Ok(Some(n + 1)),
        )
        .unwrap_err();
        assert_eq!(too_deep.code, "uia_ancestry_incomplete");
        // Checkpoint cancellation propagates immediately.
        let cancelled = walk_under_root_until(
            0usize,
            8,
            || false,
            || Err(fault("operation_cancelled", "cancelled")),
            |_| Ok(true),
            |_| Ok(None),
        )
        .unwrap_err();
        assert_eq!(cancelled.code, "operation_cancelled");
    }

    #[test]
    fn classify_hit_match_recognizes_deep_unfocused_iframe_ancestor_and_blocks_overlays() {
        use crate::uia_semantics::resolve_same_window_occlusion;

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
        let iframe_ancestor = classify_hit_match(
            &35usize,
            20usize,
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || false,
            || Ok(()),
            |a, b| Ok(Some(a == b)),
            parent_fn,
        )
        .unwrap();
        assert_eq!(iframe_ancestor, HitMatch::AncestorContainer);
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
            |a, b| Ok(Some(a == b)),
            parent_fn,
        )
        .unwrap();
        assert_eq!(deep_sibling, HitMatch::Unknown);
        assert_eq!(
            resolve_same_window_occlusion(deep_sibling, false, false, Some(false), true),
            None
        );

        // 6. COM comparison error and cancellation propagate cleanly / fail closed.
        let com_err = classify_hit_match(
            &35usize,
            20usize,
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || false,
            || Ok(()),
            |_, _| Ok(None),
            parent_fn,
        )
        .unwrap();
        assert_eq!(com_err, HitMatch::Unknown);

        let aborted = classify_hit_match(
            &35usize,
            20usize,
            HIT_DESCENDANT_MAX_STEPS,
            HIT_ANCESTOR_MAX_STEPS,
            || false,
            || Ok(()),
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
}
