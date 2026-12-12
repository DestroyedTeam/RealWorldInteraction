//! One fresh pointer ancestry proof, with the existing root/target depth bounds.
use rwi_core::{Result, fault};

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
