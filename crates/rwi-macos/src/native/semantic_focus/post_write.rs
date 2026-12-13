//! Post-write readback compatibility for `computer.set_text` (`RWI-TICKET-20261214-002`
//! BUG-A2-7, tightened by `AUDIT-20261214-001` P1-4): writing `AXValue` can trigger a page
//! `MutationObserver` or app dirty-indicator that updates ONLY the window title.
//!
//! Strictly verifies:
//! 1. `identity`, `scope`, `focus_window`, `layout`, `rect`, `modal`, `blocked == Some(false)`,
//!    `document_state`, and recomputed `native_epoch` for both titles match identically.
//! 2. Document/title continuity: rejects changed `AXDocument`, empty title swaps, and unrelated
//!    title swaps when `AXDocument` is absent (allows only dirty/edited markers or non-empty
//!    prefix/suffix/containment continuity with base length `>= 3` chars).
//! 3. Foreground epoch verification: checks `after.native_epoch` against the exact expected
//!    `ForegroundState` digest for `(bound_pid, process_start, bound_window_id, guard_rect, title)`
//!    so geometry changes between `capture_guard_metadata()` and `read_foreground_custody()` fail closed.
use super::*;

fn strip_dirty_title_decorations(title: &str) -> &str {
    let mut s = title.trim();
    for prefix in ["● ", "• ", "* ", "✦ ", "Edited: ", "Modified: "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
        }
    }
    for suffix in [
        " — Edited",
        " - Edited",
        " — 已编辑",
        " - 已编辑",
        " (Edited)",
        " (Modified)",
        " [Modified]",
        " *",
        "*",
    ] {
        if let Some(rest) = s.strip_suffix(suffix) {
            s = rest.trim();
        }
    }
    s
}

/// Narrow continuity check for post-write window titles when `AXDocument` is absent
/// (`AUDIT-20261214-001` P1-4): rejects empty titles and unrelated document/tab switches.
pub(super) fn title_transition_continuous(before: &str, after: &str) -> bool {
    let b = before.trim();
    let a = after.trim();
    if b == a {
        return true;
    }
    if b.is_empty() || a.is_empty() {
        return false;
    }
    let b_norm = crate::catalog::normalize_volatile_title(b);
    let a_norm = crate::catalog::normalize_volatile_title(a);
    if !b_norm.is_empty() && b_norm == a_norm {
        return true;
    }
    let b_clean = strip_dirty_title_decorations(b);
    let a_clean = strip_dirty_title_decorations(a);
    if !b_clean.is_empty() && b_clean == a_clean {
        return true;
    }
    let (shorter, longer) = if b_clean.chars().count() <= a_clean.chars().count() {
        (b_clean, a_clean)
    } else {
        (a_clean, b_clean)
    };
    shorter.chars().count() >= 3 && longer.contains(shorter)
}

pub(super) fn post_write_binding_compatible(
    before: &Metadata,
    after: &Metadata,
    process: &str,
    semantic_only: bool,
    before_document: Option<&str>,
    after_document: Option<&str>,
) -> bool {
    if after.identity != before.identity || after.blocked != Some(false) {
        return false;
    }
    if before_document != after_document {
        return false;
    }
    if after.binding == before.binding {
        return true;
    }
    let before_doc = before
        .binding
        .mutation_context
        .as_ref()
        .and_then(|m| m.document_state.as_deref());
    let after_doc = after
        .binding
        .mutation_context
        .as_ref()
        .and_then(|m| m.document_state.as_deref());
    if after.binding.scope != before.binding.scope
        || after.binding.focus_window != before.binding.focus_window
        || after.binding.layout != before.binding.layout
        || after.rect != before.rect
        || after.modal != before.modal
        || after_doc != before_doc
    {
        return false;
    }
    let title_ok = match before_document {
        Some(_) => !after.title.trim().is_empty(),
        None => title_transition_continuous(&before.title, &after.title),
    };
    if !title_ok {
        return false;
    }
    let expected_epoch = |meta: &Metadata| {
        let stable_title = crate::catalog::normalize_volatile_title(&meta.title);
        digest(
            format!(
                "{}|{:?}|{}|{:?}|semantic:{}",
                process, meta.rect, stable_title, meta.modal, semantic_only
            )
            .as_bytes(),
        )
    };
    before.binding.native_epoch == expected_epoch(before)
        && after.binding.native_epoch == expected_epoch(after)
}

/// Exact `ForegroundState.native_epoch` digest matching `activation/readback.rs:109-116`.
pub(super) fn expected_foreground_epoch(
    pid: u32,
    process_start: &str,
    window_id: u32,
    rect: Rect,
    title: &str,
) -> String {
    digest(
        format!(
            "{pid}:{process_start}:{window_id}:{rect:?}:{}",
            digest(title.as_bytes())
        )
        .as_bytes(),
    )
}

/// Post-write foreground compatibility for `computer.set_text` (`BUG-A2-7`,
/// `AUDIT-20261214-001` P1-4): allows ONLY the bound window's own `ForegroundState.native_epoch`
/// to rotate when its title changed after `AXValue` write, while cryptographically verifying
/// `after.native_epoch` matches the exact bound `(pid, process_start, window_id, guard_rect)`
/// and either the fresh CG window title or `guard_title` (blocking any geometry TOCTOU).
#[allow(clippy::too_many_arguments)]
pub(super) fn post_write_foreground_compatible(
    before: Option<&rwi_core::ForegroundState>,
    after: Option<&rwi_core::ForegroundState>,
    bound_pid: u32,
    bound_window_id: u32,
    guard_rect: Rect,
    cg_title: &str,
    guard_title: &str,
) -> bool {
    if before == after {
        return true;
    }
    let bound_window = format!("cgwindow:{bound_window_id}");
    match (before, after) {
        (Some(b), Some(a)) => {
            if a.pid != bound_pid
                || b.pid != bound_pid
                || a.window != bound_window
                || b.window != bound_window
                || a.process_start != b.process_start
            {
                return false;
            }
            let matches_cg = a.native_epoch
                == expected_foreground_epoch(
                    bound_pid,
                    &b.process_start,
                    bound_window_id,
                    guard_rect,
                    cg_title,
                );
            let matches_ax = a.native_epoch
                == expected_foreground_epoch(
                    bound_pid,
                    &b.process_start,
                    bound_window_id,
                    guard_rect,
                    guard_title,
                );
            matches_cg || matches_ax
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta_fixture(title: &str, rect: Rect, modal: Option<bool>, process: &str) -> Metadata {
        let stable_title = crate::catalog::normalize_volatile_title(title);
        let native_epoch = digest(
            format!("{process}|{rect:?}|{stable_title}|{modal:?}|semantic:false").as_bytes(),
        );
        Metadata {
            identity: rwi_core::Identity {
                host: "h".into(),
                guest: None,
                session: "s".into(),
                seat: "seat".into(),
                desktop: "d".into(),
            },
            rect,
            binding: Binding {
                scope: rwi_core::Scope {
                    window: "cgwindow:7".into(),
                    pid: 42,
                    element: None,
                },
                focus_window: "cgwindow:7".into(),
                layout: "layout".into(),
                content: native_epoch.clone(),
                native_epoch,
                mutation_context: Some(rwi_core::MutationContext {
                    window_title: title.into(),
                    document_state: None,
                }),
            },
            elements: vec![],
            title: title.into(),
            modal,
            blocked: Some(false),
            mapping_ready: true,
            is_sheet: false,
            coverage: serde_json::Value::Null,
        }
    }

    #[test]
    fn post_write_title_continuity_and_structural_guards_fail_closed_on_unrelated_swaps() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            w: 800.0,
            h: 600.0,
        };
        let process = "42:100:1";
        let before = meta_fixture("Demo Form", rect, Some(false), process);

        // Positive continuous transitions: dirty marker, prefix/suffix, or unchanged AXDocument.
        for next_title in [
            "Demo Form — Edited",
            "● Demo Form",
            "Edited: Demo Form",
            "Demo Form (Modified)",
        ] {
            let after = meta_fixture(next_title, rect, Some(false), process);
            assert!(
                post_write_binding_compatible(&before, &after, process, false, None, None),
                "expected continuous transition for {next_title:?}"
            );
        }

        // Negative P1-4: empty title or unrelated document/tab switch MUST fail closed.
        for bad_title in ["", "   ", "Account Settings", "Billing Portal"] {
            let after = meta_fixture(bad_title, rect, Some(false), process);
            assert!(
                !post_write_binding_compatible(&before, &after, process, false, None, None),
                "unrelated/empty title {bad_title:?} must fail closed"
            );
        }

        // Negative P1-4: changed AXDocument MUST fail closed even with a continuous title.
        let edited = meta_fixture("Demo Form — Edited", rect, Some(false), process);
        assert!(post_write_binding_compatible(
            &before,
            &edited,
            process,
            false,
            Some("file:///tmp/a.txt"),
            Some("file:///tmp/a.txt"),
        ));
        assert!(!post_write_binding_compatible(
            &before,
            &edited,
            process,
            false,
            Some("file:///tmp/a.txt"),
            Some("file:///tmp/b.txt"),
        ));

        // Structural changes (rect, modal, blocked, forged epoch) MUST fail closed.
        let moved = meta_fixture(
            "Demo Form — Edited",
            Rect { x: 11.0, ..rect },
            Some(false),
            process,
        );
        assert!(!post_write_binding_compatible(
            &before, &moved, process, false, None, None
        ));
        let modal_changed = meta_fixture("Demo Form — Edited", rect, Some(true), process);
        assert!(!post_write_binding_compatible(
            &before,
            &modal_changed,
            process,
            false,
            None,
            None
        ));
        let mut blocked = meta_fixture("Demo Form — Edited", rect, Some(false), process);
        blocked.blocked = Some(true);
        assert!(!post_write_binding_compatible(
            &before, &blocked, process, false, None, None
        ));
        let mut forged = meta_fixture("Demo Form — Edited", rect, Some(false), process);
        forged.binding.native_epoch = "f".repeat(64);
        assert!(!post_write_binding_compatible(
            &before, &forged, process, false, None, None
        ));
    }

    #[test]
    fn post_write_foreground_epoch_verifies_geometry_and_rejects_toctou_drift() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            w: 800.0,
            h: 600.0,
        };
        let process = "42:100:1";
        let fg_before = rwi_core::ForegroundState {
            pid: 42,
            window: "cgwindow:7".into(),
            process_start: process.into(),
            native_epoch: expected_foreground_epoch(42, process, 7, rect, "Demo Form"),
        };
        let fg_title_rotated = rwi_core::ForegroundState {
            native_epoch: expected_foreground_epoch(42, process, 7, rect, "Demo Form — Edited"),
            ..fg_before.clone()
        };
        assert!(post_write_foreground_compatible(
            Some(&fg_before),
            Some(&fg_title_rotated),
            42,
            7,
            rect,
            "Demo Form — Edited",
            "Demo Form — Edited",
        ));

        // P1-4 TOCTOU: if window moved 1px between capture_guard_metadata and read_foreground_custody,
        // `after.native_epoch` hashes the moved rect and MUST fail closed!
        let moved_rect = Rect { x: 11.0, ..rect };
        let fg_moved = rwi_core::ForegroundState {
            native_epoch: expected_foreground_epoch(
                42,
                process,
                7,
                moved_rect,
                "Demo Form — Edited",
            ),
            ..fg_before.clone()
        };
        assert!(!post_write_foreground_compatible(
            Some(&fg_before),
            Some(&fg_moved),
            42,
            7,
            rect,
            "Demo Form — Edited",
            "Demo Form — Edited",
        ));

        // Arbitrary/forged epoch or different window MUST fail closed.
        let fg_forged = rwi_core::ForegroundState {
            native_epoch: "b".repeat(64),
            ..fg_before.clone()
        };
        assert!(!post_write_foreground_compatible(
            Some(&fg_before),
            Some(&fg_forged),
            42,
            7,
            rect,
            "Demo Form — Edited",
            "Demo Form — Edited",
        ));
        let fg_other_win = rwi_core::ForegroundState {
            window: "cgwindow:8".into(),
            ..fg_title_rotated
        };
        assert!(!post_write_foreground_compatible(
            Some(&fg_before),
            Some(&fg_other_win),
            42,
            7,
            rect,
            "Demo Form — Edited",
            "Demo Form — Edited",
        ));
        assert!(!post_write_foreground_compatible(
            Some(&fg_before),
            None,
            42,
            7,
            rect,
            "Demo Form — Edited",
            "Demo Form — Edited",
        ));
    }
}
