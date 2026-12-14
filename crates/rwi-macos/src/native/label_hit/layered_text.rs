//! Same-window passive text/group overlay equivalence for layered web editors
//! (e.g. VS Code / Electron Monaco `<textarea class="inputarea">` covered by
//! sibling `.view-lines` `AXStaticText`/`AXGroup`; `RWI-TICKET-20261214-002` BUG-A2-5).
//!
//! Strictly fail-closed:
//! - Original target MUST be an ordinary plain `AXTextArea` (`TextClass::Plain`,
//!   never `AXSecureTextField` or password subrole), not disabled (`AXEnabled != Some(false)`),
//!   natively writable (`AXValue` settable == true), inside exact `window`, containing `point`.
//! - Hit element MUST belong to the EXACT SAME PID (unchanged `process_epoch`) and
//!   EXACT SAME `CFEqual` owning `window`, contain `point`, have passive non-interactive
//!   actions (`passive_actions`), and have role ONLY `AXStaticText` or `AXGroup`.
//! - Bounded `AXParent` chains (max 6 hops, same PID, same window) MUST meet at a common
//!   editor-local container ancestor (`AXGroup` / `AXScrollArea` / `AXLayoutArea` — NEVER
//!   page-wide `AXWebArea`), and EVERY intermediate ancestor on `hit`'s chain MUST be a
//!   passive non-interactive container (`passive_actions == true`), with ZERO interactive
//!   (`AXButton`/`AXLink`/other) or dialog/sheet/menu/popover ancestors.
use super::*;

const MAX_ANCESTOR_HOPS: usize = 6;

/// Outcome of one bounded `AXParent` read. A genuine tree top is distinct from
/// a failed read: collapsing IPC/timeout errors to `None` would silently stop the
/// ancestor guard and fail open on an enclosing `AXDialog`/interactive container.
#[derive(Debug)]
pub(super) enum ParentStep<K> {
    Parent(K),
    RootEnd,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OverlayRole {
    TextArea,
    StaticText,
    Group,
    Container,
    Dialog,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct LayeredTextFacts {
    pub role: OverlayRole,
    pub same_provider: bool,
    pub same_window: bool,
    pub contains_point: bool,
    pub plain_text_class: bool,
    pub not_disabled: bool,
    pub value_writable: bool,
    pub passive_overlay: bool,
}

impl LayeredTextFacts {
    fn scoped(&self) -> bool {
        self.same_provider && self.same_window && self.contains_point
    }
}

fn classify_overlay_role(role: &str, subrole: Option<&str>) -> OverlayRole {
    if matches!(
        role,
        "AXSheet" | "AXDialog" | "AXSystemDialog" | "AXPopover" | "AXMenu"
    ) || matches!(
        subrole,
        Some("AXSheet" | "AXDialog" | "AXSystemDialog" | "AXPopover" | "AXMenu")
    ) {
        return OverlayRole::Dialog;
    }
    match role {
        "AXTextArea" => OverlayRole::TextArea,
        "AXStaticText" => OverlayRole::StaticText,
        "AXGroup" => OverlayRole::Group,
        // Strictly editor-local containers only (`AUDIT-20261214-001` P1-2):
        // page-wide `AXWebArea` maps to `Other` so unrelated page siblings/toasts never match.
        "AXScrollArea" | "AXLayoutArea" => OverlayRole::Container,
        _ => OverlayRole::Other,
    }
}

fn is_allowed_common_container(role: OverlayRole) -> bool {
    matches!(role, OverlayRole::Group | OverlayRole::Container)
}

/// Pure, offline-testable layered text-overlay equivalence predicate.
pub(super) fn layered_text_overlay_allowed<K: Clone + PartialEq>(
    original: &K,
    hit: &K,
    mut inspect: impl FnMut(&K) -> Result<LayeredTextFacts>,
    mut parent: impl FnMut(&K) -> Result<ParentStep<K>>,
    mut is_window: impl FnMut(&K) -> bool,
    mut checkpoint: impl FnMut() -> Result<()>,
) -> Result<bool> {
    checkpoint()?;
    let target = inspect(original)?;
    if target.role != OverlayRole::TextArea
        || !target.scoped()
        || !target.plain_text_class
        || !target.not_disabled
        || !target.value_writable
    {
        return Ok(false);
    }
    let overlay = inspect(hit)?;
    if !matches!(overlay.role, OverlayRole::StaticText | OverlayRole::Group)
        || !overlay.scoped()
        || !overlay.passive_overlay
    {
        return Ok(false);
    }
    // Step 1: Collect bounded same-PID/same-window editor-local container ancestors of
    // `original` strictly below `window` (`AUDIT-20261214-003` P1-R1 & `AUDIT-20261214-011` P1-1).
    // Reject immediately if ANY ancestor within 6 hops is foreign, a Dialog/Sheet/Popover/Menu,
    // or non-passive (e.g., interactive `AXButton`/`AXLink` or clickable `AXGroup`).
    // Stop collecting (break) at passive non-container boundaries such as `AXWebArea` (`Other`).
    let mut original_ancestors: Vec<K> = Vec::with_capacity(MAX_ANCESTOR_HOPS);
    let mut cur = original.clone();
    for _ in 0..MAX_ANCESTOR_HOPS {
        checkpoint()?;
        let p = match parent(&cur)? {
            ParentStep::Parent(p) => p,
            ParentStep::RootEnd => break,
            // AUDIT-20261214-013 P1-1: an unreadable `AXParent` on `original`'s chain could
            // hide an enclosing `AXDialog`/interactive ancestor; never treat it as a tree top.
            ParentStep::Unavailable => return Ok(false),
        };
        if is_window(&p) || original_ancestors.contains(&p) {
            break;
        }
        let pf = inspect(&p)?;
        if !pf.same_provider
            || !pf.same_window
            || pf.role == OverlayRole::Dialog
            || !pf.passive_overlay
        {
            return Ok(false);
        }
        if !is_allowed_common_container(pf.role) {
            break;
        }
        original_ancestors.push(p.clone());
        cur = p;
    }
    // Step 2: Walk `hit`'s bounded `AXParent` chain (max 6 hops) looking for either:
    // - `original` itself (`p == *original`, Draft.js / contenteditable `AXTextArea`
    //   wrapping same-size passive child `AXGroup`/`AXStaticText`; `RWI-TICKET-20261214-008` C2-F01),
    //   even when `original_ancestors` is empty (e.g., `original` sits directly under `AXWebArea`), OR
    // - a shared editor-local container ancestor collected in Step 1 (`BUG-A2-5`).
    // EVERY intermediate ancestor on `hit`'s chain MUST be an allowed passive container
    // (`passive_overlay == true`), rejecting nested `AXButton`/`AXLink`, interactive `AXGroup`,
    // dialogs/sheets/popovers/menus, foreign PID/window, or page-wide `AXWebArea` boundaries.
    let mut seen_hit: Vec<K> = Vec::with_capacity(MAX_ANCESTOR_HOPS);
    let mut cur = hit.clone();
    for _ in 0..MAX_ANCESTOR_HOPS {
        checkpoint()?;
        let p = match parent(&cur)? {
            ParentStep::Parent(p) => p,
            ParentStep::RootEnd => break,
            // An unreadable `AXParent` on `hit`'s chain proves nothing about the shared
            // container; fail closed instead of returning `Ok(false)` only by accident.
            ParentStep::Unavailable => return Ok(false),
        };
        if is_window(&p) || seen_hit.contains(&p) {
            break;
        }
        if p == *original {
            return Ok(true);
        }
        let pf = inspect(&p)?;
        if !pf.same_provider
            || !pf.same_window
            || !is_allowed_common_container(pf.role)
            || !pf.passive_overlay
        {
            return Ok(false);
        }
        if original_ancestors.contains(&p) {
            return Ok(true);
        }
        seen_hit.push(p.clone());
        cur = p;
    }
    Ok(false)
}

/// Cancellation, deadline and provider-epoch failures must abort the whole
/// equivalence proof rather than degrade into a closed negative. Other
/// `AXParent` read failures degrade to `ParentStep::Unavailable` and fail closed.
fn parent_error_must_propagate(error: &rwi_core::Fault) -> bool {
    matches!(
        error.code.as_str(),
        "operation_cancelled"
            | "operation_deadline"
            | "operation_finishing"
            | "lease_expired_during_dispatch"
            | "label_ancestry_deadline"
            | "label_provider_changed"
    )
}

fn read_subrole_or_empty(node: &Cf) -> Result<String> {
    match node.attr("AXSubrole") {
        Ok(value) => value.string(),
        Err(err) if ffi::attribute_is_absent(&err, "AXSubrole") => Ok(String::new()),
        Err(err) => Err(err),
    }
}

fn read_not_disabled(node: &Cf) -> Result<bool> {
    match node.attr("AXEnabled") {
        Ok(value) => Ok(value.boolean() == Some(true)),
        Err(err) if ffi::attribute_is_absent(&err, "AXEnabled") => Ok(true),
        Err(_) => Ok(false),
    }
}

pub(super) fn equivalent_layered_text_overlay(
    original: &Cf,
    hit: &Cf,
    window: &Cf,
    point: [f64; 2],
    budget: Duration,
) -> Result<bool> {
    let started = Instant::now();
    let budget = budget.min(Duration::from_millis(40));
    let hit_role = bounded_read(hit, started, budget, |node| node.attr("AXRole")?.string())?;
    if !matches!(hit_role.as_str(), "AXStaticText" | "AXGroup") {
        return Ok(false);
    }
    let owner = bounded_read(original, started, budget, Cf::pid)?;
    let epoch = process_epoch(owner)?;
    let checkpoint = || {
        read_checkpoint(started, budget)?;
        if process_epoch(owner)? != epoch {
            return Err(fault(
                "label_provider_changed",
                "The original layered-text provider changed; no equivalence.",
            ));
        }
        Ok(())
    };
    layered_text_overlay_allowed(
        &Node(original.retained()),
        &Node(hit.retained()),
        |node| {
            checkpoint()?;
            let cf = &node.0;
            let same_provider = bounded_read(cf, started, budget, Cf::pid)? == owner;
            let same_window = bounded_read(cf, started, budget, |n| {
                Ok(metadata::same_owning_window(n, window, owner) == Some(true))
            })?;
            let role_str = bounded_read(cf, started, budget, |n| n.attr("AXRole")?.string())?;
            let subrole = bounded_read(cf, started, budget, read_subrole_or_empty)?;
            let role = classify_overlay_role(&role_str, Some(subrole.as_str()));
            let is_original = unsafe { ffi::CFEqual(cf.0, original.0) != 0 };
            let is_hit = unsafe { ffi::CFEqual(cf.0, hit.0) != 0 };
            let contains_point = if is_original || is_hit {
                let pos = bounded_read(cf, started, budget, |n| n.attr("AXPosition")?.point())?;
                let size = bounded_read(cf, started, budget, |n| n.attr("AXSize")?.size())?;
                let bounds = Rect {
                    x: pos.x,
                    y: pos.y,
                    w: size.width,
                    h: size.height,
                };
                bounds.valid() && bounds.contains(point)
            } else {
                true
            };
            let plain_text_class =
                TextClass::classify(&role_str, Some(subrole.as_str())) == TextClass::Plain;
            let not_disabled = if is_original {
                bounded_read(cf, started, budget, read_not_disabled)?
            } else {
                true
            };
            let value_writable = if is_original {
                bounded_read(cf, started, budget, |n| {
                    Ok(n.attribute_settable("AXValue").unwrap_or(false))
                })?
            } else {
                false
            };
            let passive_overlay = if !is_original {
                bounded_read(cf, started, budget, passive_actions)?
            } else {
                false
            };
            checkpoint()?;
            Ok(LayeredTextFacts {
                role,
                same_provider,
                same_window,
                contains_point,
                plain_text_class,
                not_disabled,
                value_writable,
                passive_overlay,
            })
        },
        |node| match bounded_read(&node.0, started, budget, |n| n.attr("AXParent")) {
            Ok(parent) => Ok(ParentStep::Parent(Node(parent))),
            Err(err) if ffi::attribute_is_absent(&err, "AXParent") => Ok(ParentStep::RootEnd),
            Err(err) if parent_error_must_propagate(&err) => Err(err),
            Err(_) => Ok(ParentStep::Unavailable),
        },
        |node| unsafe { ffi::CFEqual(node.0.0, window.0) != 0 },
        checkpoint,
    )
}

#[cfg(test)]
#[path = "layered_text_tests.rs"]
mod tests;
