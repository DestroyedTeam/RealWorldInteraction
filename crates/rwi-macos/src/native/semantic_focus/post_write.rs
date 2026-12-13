//! Post-write readback compatibility for `computer.set_text` (`RWI-TICKET-20261214-002`
//! BUG-A2-7, tightened by `AUDIT-20261214-001` P1-4 & `AUDIT-20261214-003` P1-R2):
//! writing `AXValue` can trigger a page `MutationObserver` or app dirty-indicator
//! that updates ONLY the window title.
//!
//! Strictly verifies:
//! 1. `identity`, `scope`, `focus_window`, `layout`, `rect`, `modal`, `blocked == Some(false)`,
//!    `document_state`, and recomputed `native_epoch` for both titles match identically.
//! 2. `AXDocument` identity distinguishes explicit absence (`attribute_is_absent`) from AX
//!    errors (`Unknown` -> fail closed) and treats empty `""` as `Absent`.
//! 3. Title continuity rejects empty titles and arbitrary substring matches (e.g. `"Log"` vs
//!    `"Logout"`, `"Form"` vs `"Old Form Backup"`), allowing ONLY normalized volatile equality,
//!    stripped dirty/edited markers, or explicit delimiter prefix/suffix transitions.
//! 4. Foreground epoch verifies `after.native_epoch` against `(bound_pid, process_start,
//!    bound_window_id, guard_rect, verified_title)` where any fresh CG title must itself
//!    pass continuity against `before_title`.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DocumentIdentity {
    Present(String),
    Absent,
    Unknown,
}

pub(super) fn classify_ax_document_read(
    read: std::result::Result<String, rwi_core::Fault>,
) -> DocumentIdentity {
    match read {
        Ok(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                DocumentIdentity::Absent
            } else {
                DocumentIdentity::Present(trimmed.to_owned())
            }
        }
        Err(err) if ffi::attribute_is_absent(&err, "AXDocument") => DocumentIdentity::Absent,
        Err(_) => DocumentIdentity::Unknown,
    }
}

pub(super) fn read_ax_document(window: &Cf) -> DocumentIdentity {
    classify_ax_document_read(window.attr("AXDocument").and_then(|v| v.string()))
}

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

fn is_delimited_extension(base: &str, extended: &str) -> bool {
    if base.is_empty() {
        return false;
    }
    if let Some(rest) = extended.strip_prefix(base) {
        return [" — ", " - ", " (", " [", "*"]
            .iter()
            .any(|sep| rest.starts_with(sep));
    }
    if let Some(rest) = extended.strip_suffix(base) {
        return [" — ", " - ", ": ", "● ", "• ", "* ", "*"]
            .iter()
            .any(|sep| rest.ends_with(sep));
    }
    false
}

/// Narrow continuity check for post-write window titles (`AUDIT-20261214-003` P1-R2):
/// rejects empty titles and arbitrary substring overlaps (`"Log"`/`"Logout"`,
/// `"Form"`/`"Old Form Backup"`), admitting only dirty/edited markers or explicit
/// delimiter-bounded prefix/suffix transitions.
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
    is_delimited_extension(b_clean, a_clean) || is_delimited_extension(a_clean, b_clean)
}

fn document_and_title_continuous(
    before_title: &str,
    after_title: &str,
    before_document: &DocumentIdentity,
    after_document: &DocumentIdentity,
) -> bool {
    if *before_document == DocumentIdentity::Unknown
        || *after_document == DocumentIdentity::Unknown
        || before_document != after_document
    {
        return false;
    }
    match before_document {
        DocumentIdentity::Present(_) => !after_title.trim().is_empty(),
        DocumentIdentity::Absent => title_transition_continuous(before_title, after_title),
        DocumentIdentity::Unknown => false,
    }
}

pub(super) fn post_write_binding_compatible(
    before: &Metadata,
    after: &Metadata,
    process: &str,
    semantic_only: bool,
    before_document: &DocumentIdentity,
    after_document: &DocumentIdentity,
) -> bool {
    if after.identity != before.identity || after.blocked != Some(false) {
        return false;
    }
    if *before_document == DocumentIdentity::Unknown
        || *after_document == DocumentIdentity::Unknown
        || before_document != after_document
    {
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
    if !document_and_title_continuous(&before.title, &after.title, before_document, after_document)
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

pub(super) struct ForegroundPostWriteContext<'a> {
    pub(super) bound_pid: u32,
    pub(super) bound_window_id: u32,
    pub(super) guard_rect: Rect,
    pub(super) before_title: &'a str,
    pub(super) cg_title: &'a str,
    pub(super) guard_title: &'a str,
    pub(super) before_document: &'a DocumentIdentity,
    pub(super) after_document: &'a DocumentIdentity,
}

/// Post-write foreground compatibility for `computer.set_text` (`BUG-A2-7`,
/// `AUDIT-20261214-001` P1-4, `AUDIT-20261214-003` P1-R2): preserves `None/None`
/// when another app is frontmost; for full foreground custody, cryptographically
/// verifies `after.native_epoch` against `(bound_pid, process_start, bound_window_id,
/// guard_rect)` and a title that ITSELF passes continuity against `before_title`.
pub(super) fn post_write_foreground_compatible(
    before: Option<&rwi_core::ForegroundState>,
    after: Option<&rwi_core::ForegroundState>,
    ctx: &ForegroundPostWriteContext<'_>,
) -> bool {
    if before.is_none() && after.is_none() {
        return true;
    }
    let bound_window = format!("cgwindow:{}", ctx.bound_window_id);
    match (before, after) {
        (Some(b), Some(a)) => {
            if a.pid != ctx.bound_pid
                || b.pid != ctx.bound_pid
                || a.window != bound_window
                || b.window != bound_window
                || a.process_start != b.process_start
                || *ctx.before_document == DocumentIdentity::Unknown
                || *ctx.after_document == DocumentIdentity::Unknown
                || ctx.before_document != ctx.after_document
            {
                return false;
            }
            let epoch_for = |title: &str| {
                expected_foreground_epoch(
                    ctx.bound_pid,
                    &b.process_start,
                    ctx.bound_window_id,
                    ctx.guard_rect,
                    title,
                )
            };
            // Always verify `a.native_epoch` cryptographically binds `ctx.guard_rect`
            // even when `a == b` (`AUDIT-20261214-004` P2-R3-1).
            if a == b {
                let cg_ok = (ctx.cg_title.is_empty()
                    || document_and_title_continuous(
                        ctx.before_title,
                        ctx.cg_title,
                        ctx.before_document,
                        ctx.after_document,
                    ))
                    && a.native_epoch == epoch_for(ctx.cg_title);
                let before_ok = a.native_epoch == epoch_for(ctx.before_title);
                let empty_cg_ok = ctx.cg_title.is_empty() && a.native_epoch == epoch_for("");
                return cg_ok || before_ok || empty_cg_ok;
            }
            let guard_continuous = document_and_title_continuous(
                ctx.before_title,
                ctx.guard_title,
                ctx.before_document,
                ctx.after_document,
            );
            let cg_continuous = document_and_title_continuous(
                ctx.before_title,
                ctx.cg_title,
                ctx.before_document,
                ctx.after_document,
            );
            let matches_cg = cg_continuous && a.native_epoch == epoch_for(ctx.cg_title);
            let matches_ax = guard_continuous && a.native_epoch == epoch_for(ctx.guard_title);
            matches_cg || matches_ax
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "post_write_tests.rs"]
mod tests;
