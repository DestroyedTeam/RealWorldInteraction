//! Post-write readback compatibility for `computer.set_text` (`RWI-TICKET-20261214-002`
//! BUG-A2-7): writing `AXValue` can trigger a page `MutationObserver` or app dirty-indicator
//! that updates ONLY the window title (rotating `native_epoch` and `mutation_context.window_title`).
//! Strictly verifies that `identity`, `scope`, `focus_window`, `layout`, `rect`, `modal`,
//! `blocked == Some(false)`, `document_state`, and recomputed `native_epoch` for both titles
//! match identically; ANY other change fails closed. NEVER used pre-write or for `focus_element`.
use super::*;

pub(super) fn post_write_binding_compatible(
    before: &Metadata,
    after: &Metadata,
    process: &str,
    semantic_only: bool,
) -> bool {
    if after.identity != before.identity || after.blocked != Some(false) {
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

/// Post-write foreground compatibility for `computer.set_text` (`BUG-A2-7`): allows ONLY
/// the bound window's own `ForegroundState.native_epoch` to rotate when its title changed
/// after `AXValue` write, while requiring identical `pid`, `window`, and `process_start`.
pub(super) fn post_write_foreground_compatible(
    before: Option<&rwi_core::ForegroundState>,
    after: Option<&rwi_core::ForegroundState>,
    bound_pid: u32,
    bound_window: &str,
) -> bool {
    if before == after {
        return true;
    }
    match (before, after) {
        (Some(b), Some(a)) => {
            a.pid == bound_pid
                && b.pid == bound_pid
                && a.window == bound_window
                && b.window == bound_window
                && a.process_start == b.process_start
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
    fn post_write_title_only_change_is_compatible_while_structural_changes_fail_closed() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            w: 800.0,
            h: 600.0,
        };
        let process = "42:100:1";
        let before = meta_fixture("Form", rect, Some(false), process);
        let title_changed = meta_fixture("Form — Edited", rect, Some(false), process);
        assert!(post_write_binding_compatible(
            &before,
            &title_changed,
            process,
            false
        ));

        // Any geometry, modal, occlusion, scope, or layout change MUST fail closed.
        let moved = meta_fixture(
            "Form — Edited",
            Rect { x: 11.0, ..rect },
            Some(false),
            process,
        );
        assert!(!post_write_binding_compatible(
            &before, &moved, process, false
        ));

        let modal_changed = meta_fixture("Form — Edited", rect, Some(true), process);
        assert!(!post_write_binding_compatible(
            &before,
            &modal_changed,
            process,
            false
        ));

        let mut blocked = meta_fixture("Form — Edited", rect, Some(false), process);
        blocked.blocked = Some(true);
        assert!(!post_write_binding_compatible(
            &before, &blocked, process, false
        ));

        let mut forged_epoch = meta_fixture("Form — Edited", rect, Some(false), process);
        forged_epoch.binding.native_epoch = "f".repeat(64);
        assert!(!post_write_binding_compatible(
            &before,
            &forged_epoch,
            process,
            false
        ));

        // Foreground title-only epoch rotation allowed ONLY for the exact bound window & PID.
        let fg_before = rwi_core::ForegroundState {
            pid: 42,
            window: "cgwindow:7".into(),
            process_start: process.into(),
            native_epoch: "a".repeat(64),
        };
        let fg_title = rwi_core::ForegroundState {
            native_epoch: "b".repeat(64),
            ..fg_before.clone()
        };
        assert!(post_write_foreground_compatible(
            Some(&fg_before),
            Some(&fg_title),
            42,
            "cgwindow:7"
        ));
        let fg_other_win = rwi_core::ForegroundState {
            window: "cgwindow:8".into(),
            ..fg_title.clone()
        };
        assert!(!post_write_foreground_compatible(
            Some(&fg_before),
            Some(&fg_other_win),
            42,
            "cgwindow:7"
        ));
        assert!(!post_write_foreground_compatible(
            Some(&fg_before),
            None,
            42,
            "cgwindow:7"
        ));
    }
}
