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
    mut parent: impl FnMut(&K) -> Result<Option<K>>,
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
    // Collect bounded same-PID/same-window editor-local container ancestors of `original`
    // strictly below `window` (stop at any non-container boundary such as `AXWebArea`).
    let mut original_ancestors: Vec<K> = Vec::with_capacity(MAX_ANCESTOR_HOPS);
    let mut cur = original.clone();
    for _ in 0..MAX_ANCESTOR_HOPS {
        checkpoint()?;
        let Some(p) = parent(&cur)? else {
            break;
        };
        if is_window(&p) || original_ancestors.contains(&p) {
            break;
        }
        let pf = inspect(&p)?;
        if !pf.same_provider || !pf.same_window || pf.role == OverlayRole::Dialog {
            return Ok(false);
        }
        if !is_allowed_common_container(pf.role) {
            break;
        }
        // Symmetric passive-container guard (`AUDIT-20261214-003` P1-R1):
        // reject when `original` sits inside a non-passive interactive container.
        if !pf.passive_overlay {
            return Ok(false);
        }
        original_ancestors.push(p.clone());
        cur = p;
    }
    if original_ancestors.is_empty() {
        return Ok(false);
    }
    // Walk `hit`'s parent chain up to MAX_ANCESTOR_HOPS looking for a shared editor-local
    // container ancestor. EVERY intermediate ancestor on `hit`'s chain MUST be an allowed
    // passive container (`passive_overlay == true`), rejecting nested `AXButton`/`AXLink`,
    // interactive `AXGroup`, dialogs/sheets, or page-wide `AXWebArea` boundaries.
    let mut seen_hit: Vec<K> = Vec::with_capacity(MAX_ANCESTOR_HOPS);
    let mut cur = hit.clone();
    for _ in 0..MAX_ANCESTOR_HOPS {
        checkpoint()?;
        let Some(p) = parent(&cur)? else {
            break;
        };
        if is_window(&p) || seen_hit.contains(&p) {
            break;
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
            Ok(parent) => Ok(Some(Node(parent))),
            Err(_) => Ok(None),
        },
        |node| unsafe { ffi::CFEqual(node.0.0, window.0) != 0 },
        checkpoint,
    )
}

#[cfg(test)]
mod tests {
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
        // Tree: Window(99) -> WebArea(10) -> MonacoGroup(20) -> { TextArea(1), LinesGroup(2) -> StaticText(3) }
        let parents = [(1, 20), (2, 20), (3, 2), (20, 10), (10, 99)];
        let facts = [
            (1, base(OverlayRole::TextArea)),
            (2, base(OverlayRole::Group)),
            (3, base(OverlayRole::StaticText)),
            (20, base(OverlayRole::Group)),
            (10, base(OverlayRole::Container)),
        ];
        assert!(eval(&facts, &parents, 99, 1, 3));
        assert!(eval(&facts, &parents, 99, 1, 2));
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

        // 7. AUDIT-20261214-001 P1-2: Page-wide AXWebArea is NOT an allowed common container.
        assert_eq!(classify_overlay_role("AXWebArea", None), OverlayRole::Other);
        assert_eq!(
            classify_overlay_role("AXScrollArea", None),
            OverlayRole::Container
        );
        assert!(!eval(
            &[
                (1, base(OverlayRole::TextArea)),
                (3, base(OverlayRole::StaticText)),
                (10, base(OverlayRole::Other)), // AXWebArea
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
    }
}
