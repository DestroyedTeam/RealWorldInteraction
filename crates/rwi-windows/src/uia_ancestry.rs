//! One fresh pointer ancestry proof, with the existing root/target depth bounds.
use crate::uia_semantics::{HitMatch, UIA_TREE_RAW_MAX_DEPTH};
use rwi_core::{Result, fault};
use std::collections::HashSet;
use std::hash::Hash;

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
    /// Returns `true` when a wanted element was never observed along the 32-hop
    /// direct pointer ancestry chain, allowing a deep (`33..=UIA_TREE_RAW_MAX_DEPTH`)
    /// layered-text sibling overlay (e.g. VS Code Monaco `.view-line`) to be verified
    /// via `equivalent_layered_text_overlay` without loosening ordinary pointer bounds.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn should_try_layered_text_on_incomplete(&self) -> bool {
        self.wanted && !self.target_seen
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

fn parent_step_abort_or_unknown<N>(res: Result<Option<N>>) -> Result<Option<Option<N>>> {
    match res {
        Ok(next) => Ok(Some(next)),
        Err(err)
            if crate::uia_walk::is_abort_fault(&err)
                || err.code == "lease_expired_during_dispatch" =>
        {
            Err(err)
        }
        Err(_) => Ok(None),
    }
}

/// Walk upward from `start` until reaching a root (`parent_of == Ok(None)`),
/// proving the remaining tail is acyclic within `max_steps` hops in O(N) time
/// via `visited` (and optional `forbidden` set from the companion pass).
#[allow(clippy::too_many_arguments)]
fn prove_acyclic_to_root<N, K: Eq + Hash>(
    mut cur: N,
    max_steps: usize,
    visited: &mut HashSet<K>,
    forbidden: Option<&HashSet<K>>,
    deadline_exceeded: &mut impl FnMut() -> bool,
    checkpoint_step: &mut impl FnMut() -> Result<()>,
    node_key: &mut impl FnMut(&N) -> Result<Option<K>>,
    parent_of: &mut impl FnMut(&N) -> Result<Option<N>>,
) -> Result<bool> {
    for _ in 0..=max_steps {
        checkpoint_step()?;
        if deadline_exceeded() {
            return Ok(false);
        }
        let Some(next) = parent_step_abort_or_unknown(parent_of(&cur))? else {
            return Ok(false);
        };
        match next {
            None => return Ok(true),
            Some(p) => {
                checkpoint_step()?;
                if deadline_exceeded() {
                    return Ok(false);
                }
                let Some(key) = node_key(&p)? else {
                    return Ok(false);
                };
                if forbidden.is_some_and(|f| f.contains(&key)) || !visited.insert(key) {
                    return Ok(false);
                }
                cur = p;
            }
        }
    }
    Ok(false)
}

/// Classify the relationship between an observed element `target` and
/// `ElementFromPoint(center)` (`hit_root`) within the same top-level window.
///
/// 1. Pass 1 walks up from `hit_root` (`0..=max_descendant_steps` inclusive
///    parent hops) to check whether `hit_root` is `target` itself or a
///    descendant (`HitMatch::Matched`). Any non-zero descendant match proves
///    the remaining tail reaches root acyclicly before returning `Matched`.
/// 2. Pass 2 checks whether a non-desktop `hit_root` (`hit_has_parent == true`)
///    is a strict ancestor container of `target` (up to `max_ancestor_steps`),
///    even when `hit_root` itself is deeper than `max_descendant_steps` below
///    the Desktop root (common for Chromium/Edge outer `UIADocument` / Shadow
///    DOM wrappers above an unfocused `<iframe>` control). Before returning
///    `AncestorContainer`, if Pass 1 did not already reach root, the remaining
///    `hit_root` tail is proven acyclic to root so no ring of any length can be
///    accepted as an ancestor.
/// 3. Both passes use O(1) `HashSet<K>` identity tracking (`node_key`) so cycle
///    detection adds zero `same_element` COM comparisons, and immediately fail
///    closed (`HitMatch::Unknown`) on any cycle, unreadable key, depth cap, or
///    deadline/COM failure. Desktop root (`!hit_has_parent`) is never accepted
///    as `AncestorContainer`.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn classify_hit_match<N: Clone, K: Eq + Hash>(
    target: &N,
    hit_root: N,
    max_descendant_steps: usize,
    max_ancestor_steps: usize,
    mut deadline_exceeded: impl FnMut() -> bool,
    mut checkpoint_step: impl FnMut() -> Result<()>,
    mut node_key: impl FnMut(&N) -> Result<Option<K>>,
    mut same_element: impl FnMut(&N, &N) -> Result<Option<bool>>,
    mut parent_of: impl FnMut(&N) -> Result<Option<N>>,
) -> Result<HitMatch> {
    checkpoint_step()?;
    if deadline_exceeded() {
        return Ok(HitMatch::Unknown);
    }
    let Some(hit_key) = node_key(&hit_root)? else {
        return Ok(HitMatch::Unknown);
    };
    let mut visited_hit = HashSet::from([hit_key]);
    let mut cur = hit_root.clone();
    let mut hit_has_parent = false;
    let mut hit_reached_root = false;
    for step in 0..=max_descendant_steps {
        checkpoint_step()?;
        if deadline_exceeded() {
            return Ok(HitMatch::Unknown);
        }
        match same_element(target, &cur)? {
            Some(true) => {
                if step > 0
                    && !prove_acyclic_to_root(
                        cur,
                        max_ancestor_steps,
                        &mut visited_hit,
                        None,
                        &mut deadline_exceeded,
                        &mut checkpoint_step,
                        &mut node_key,
                        &mut parent_of,
                    )?
                {
                    return Ok(HitMatch::Unknown);
                }
                checkpoint_step()?;
                if deadline_exceeded() {
                    return Ok(HitMatch::Unknown);
                }
                return Ok(HitMatch::Matched);
            }
            Some(false) => {}
            None => return Ok(HitMatch::Unknown),
        }
        let Some(next) = parent_step_abort_or_unknown(parent_of(&cur))? else {
            return Ok(HitMatch::Unknown);
        };
        match next {
            Some(p) => {
                checkpoint_step()?;
                if deadline_exceeded() {
                    return Ok(HitMatch::Unknown);
                }
                let Some(key) = node_key(&p)? else {
                    return Ok(HitMatch::Unknown);
                };
                if !visited_hit.insert(key) {
                    return Ok(HitMatch::Unknown);
                }
                if step == 0 {
                    hit_has_parent = true;
                }
                cur = p;
            }
            None => {
                hit_reached_root = true;
                break;
            }
        }
    }
    if hit_has_parent {
        checkpoint_step()?;
        if deadline_exceeded() {
            return Ok(HitMatch::Unknown);
        }
        let Some(target_key) = node_key(target)? else {
            return Ok(HitMatch::Unknown);
        };
        let mut visited_anc = HashSet::from([target_key]);
        let Some(first_parent) = parent_step_abort_or_unknown(parent_of(target))? else {
            return Ok(HitMatch::Unknown);
        };
        let mut anc = match first_parent {
            Some(p) => {
                checkpoint_step()?;
                if deadline_exceeded() {
                    return Ok(HitMatch::Unknown);
                }
                let Some(key) = node_key(&p)? else {
                    return Ok(HitMatch::Unknown);
                };
                if !visited_anc.insert(key) {
                    return Ok(HitMatch::Unknown);
                }
                p
            }
            None => {
                return Ok(if hit_reached_root {
                    HitMatch::OtherElement
                } else {
                    HitMatch::Unknown
                });
            }
        };
        let mut anc_reached_root = false;
        for _ in 0..max_ancestor_steps {
            checkpoint_step()?;
            if deadline_exceeded() {
                return Ok(HitMatch::Unknown);
            }
            match same_element(&anc, &hit_root)? {
                Some(true) => {
                    if !hit_reached_root
                        && !prove_acyclic_to_root(
                            cur,
                            max_ancestor_steps,
                            &mut visited_hit,
                            Some(&visited_anc),
                            &mut deadline_exceeded,
                            &mut checkpoint_step,
                            &mut node_key,
                            &mut parent_of,
                        )?
                    {
                        return Ok(HitMatch::Unknown);
                    }
                    checkpoint_step()?;
                    if deadline_exceeded() {
                        return Ok(HitMatch::Unknown);
                    }
                    return Ok(HitMatch::AncestorContainer);
                }
                Some(false) => {}
                None => return Ok(HitMatch::Unknown),
            }
            let Some(next) = parent_step_abort_or_unknown(parent_of(&anc))? else {
                return Ok(HitMatch::Unknown);
            };
            match next {
                Some(p) => {
                    checkpoint_step()?;
                    if deadline_exceeded() {
                        return Ok(HitMatch::Unknown);
                    }
                    let Some(key) = node_key(&p)? else {
                        return Ok(HitMatch::Unknown);
                    };
                    if !visited_anc.insert(key) {
                        return Ok(HitMatch::Unknown);
                    }
                    anc = p;
                }
                None => {
                    anc_reached_root = true;
                    break;
                }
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
mod hit_match_tests;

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
}
