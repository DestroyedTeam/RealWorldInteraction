use super::*;

fn meta_fixture(title: &str, rect: Rect, modal: Option<bool>, process: &str) -> Metadata {
    let stable_title = crate::catalog::normalize_volatile_title(title);
    let native_epoch =
        digest(format!("{process}|{rect:?}|{stable_title}|{modal:?}|semantic:false").as_bytes());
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
fn post_write_title_continuity_rejects_substrings_empty_and_ax_document_errors() {
    let rect = Rect {
        x: 10.0,
        y: 20.0,
        w: 800.0,
        h: 600.0,
    };
    let process = "42:100:1";
    let before = meta_fixture("Demo Form", rect, Some(false), process);

    // Positive continuous transitions: dirty markers or explicit delimiter prefix/suffix.
    for next_title in [
        "Demo Form — Edited",
        "● Demo Form",
        "Edited: Demo Form",
        "Demo Form (Modified)",
        "Demo Form [Draft]",
        "Demo Form - saved",
        "Demo Form*",
    ] {
        let after = meta_fixture(next_title, rect, Some(false), process);
        assert!(
            post_write_binding_compatible(
                &before,
                &after,
                process,
                false,
                &DocumentIdentity::Absent,
                &DocumentIdentity::Absent,
            ),
            "expected continuous transition for {next_title:?}"
        );
    }

    // Negative P1-R2: empty title, unrelated switch, AND loose substring false positives MUST fail closed.
    for (orig, next) in [
        ("Demo Form", ""),
        ("Demo Form", "   "),
        ("Demo Form", "Account Settings"),
        ("Log", "Logout"),
        ("Form", "Old Form Backup"),
        ("Form", "Form2"),
        ("Note", "Notebook"),
    ] {
        let b = meta_fixture(orig, rect, Some(false), process);
        let a = meta_fixture(next, rect, Some(false), process);
        assert!(
            !post_write_binding_compatible(
                &b,
                &a,
                process,
                false,
                &DocumentIdentity::Absent,
                &DocumentIdentity::Absent,
            ),
            "transition {orig:?} -> {next:?} must fail closed"
        );
    }

    // AXDocument classification: absent (-25205/-25212) and empty "" -> Absent; timeout (-25204) -> Unknown (fail closed).
    assert_eq!(
        classify_ax_document_read(Err(ffi::attribute_read_fault("AXDocument", -25205))),
        DocumentIdentity::Absent
    );
    assert_eq!(
        classify_ax_document_read(Err(ffi::attribute_read_fault("AXDocument", -25212))),
        DocumentIdentity::Absent
    );
    assert_eq!(
        classify_ax_document_read(Ok("   ".into())),
        DocumentIdentity::Absent
    );
    assert_eq!(
        classify_ax_document_read(Ok("file:///tmp/a.txt".into())),
        DocumentIdentity::Present("file:///tmp/a.txt".into())
    );
    assert_eq!(
        classify_ax_document_read(Err(ffi::attribute_read_fault("AXDocument", -25204))),
        DocumentIdentity::Unknown
    );

    // Unknown AXDocument error or changed Present AXDocument MUST fail closed.
    let edited = meta_fixture("Demo Form — Edited", rect, Some(false), process);
    assert!(!post_write_binding_compatible(
        &before,
        &edited,
        process,
        false,
        &DocumentIdentity::Unknown,
        &DocumentIdentity::Unknown,
    ));
    assert!(!post_write_binding_compatible(
        &before,
        &edited,
        process,
        false,
        &DocumentIdentity::Present("file:///tmp/a.txt".into()),
        &DocumentIdentity::Present("file:///tmp/b.txt".into()),
    ));
    assert!(post_write_binding_compatible(
        &before,
        &edited,
        process,
        false,
        &DocumentIdentity::Present("file:///tmp/a.txt".into()),
        &DocumentIdentity::Present("file:///tmp/a.txt".into()),
    ));

    // Structural changes (rect, modal, blocked, forged epoch) MUST fail closed.
    let moved = meta_fixture(
        "Demo Form — Edited",
        Rect { x: 11.0, ..rect },
        Some(false),
        process,
    );
    assert!(!post_write_binding_compatible(
        &before,
        &moved,
        process,
        false,
        &DocumentIdentity::Absent,
        &DocumentIdentity::Absent,
    ));
    let modal_changed = meta_fixture("Demo Form — Edited", rect, Some(true), process);
    assert!(!post_write_binding_compatible(
        &before,
        &modal_changed,
        process,
        false,
        &DocumentIdentity::Absent,
        &DocumentIdentity::Absent,
    ));
    let mut blocked = meta_fixture("Demo Form — Edited", rect, Some(false), process);
    blocked.blocked = Some(true);
    assert!(!post_write_binding_compatible(
        &before,
        &blocked,
        process,
        false,
        &DocumentIdentity::Absent,
        &DocumentIdentity::Absent,
    ));
    let mut forged = meta_fixture("Demo Form — Edited", rect, Some(false), process);
    forged.binding.native_epoch = "f".repeat(64);
    assert!(!post_write_binding_compatible(
        &before,
        &forged,
        process,
        false,
        &DocumentIdentity::Absent,
        &DocumentIdentity::Absent,
    ));
}

#[test]
fn post_write_foreground_epoch_verifies_geometry_and_rejects_unchecked_cg_title_drift() {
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
    let ctx_ok = ForegroundPostWriteContext {
        bound_pid: 42,
        bound_window_id: 7,
        guard_rect: rect,
        before_title: "Demo Form",
        cg_title: "Demo Form — Edited",
        guard_title: "Demo Form — Edited",
        before_document: &DocumentIdentity::Absent,
        after_document: &DocumentIdentity::Absent,
    };
    assert!(post_write_foreground_compatible(
        Some(&fg_before),
        Some(&fg_title_rotated),
        &ctx_ok,
    ));
    // Legitimate other-app frontmost (`None`/`None`) stays allowed.
    assert!(post_write_foreground_compatible(None, None, &ctx_ok));

    // P1-R2(a): Cross-sample CG title drift to an unrelated document ("Billing Portal")
    // after `guard` MUST FAIL CLOSED even when `fg_after.native_epoch` matches that CG title!
    let fg_unrelated_cg = rwi_core::ForegroundState {
        native_epoch: expected_foreground_epoch(42, process, 7, rect, "Billing Portal"),
        ..fg_before.clone()
    };
    let ctx_drift = ForegroundPostWriteContext {
        cg_title: "Billing Portal",
        ..ctx_ok
    };
    assert!(!post_write_foreground_compatible(
        Some(&fg_before),
        Some(&fg_unrelated_cg),
        &ctx_drift,
    ));

    // P1-4 TOCTOU: 1px window move between guard and foreground read fails closed.
    let moved_rect = Rect { x: 11.0, ..rect };
    let fg_moved = rwi_core::ForegroundState {
        native_epoch: expected_foreground_epoch(42, process, 7, moved_rect, "Demo Form — Edited"),
        ..fg_before.clone()
    };
    assert!(!post_write_foreground_compatible(
        Some(&fg_before),
        Some(&fg_moved),
        &ctx_ok,
    ));

    // Forged epoch, different window, or None mismatch fails closed.
    let fg_forged = rwi_core::ForegroundState {
        native_epoch: "b".repeat(64),
        ..fg_before.clone()
    };
    assert!(!post_write_foreground_compatible(
        Some(&fg_before),
        Some(&fg_forged),
        &ctx_ok,
    ));
    let fg_other_win = rwi_core::ForegroundState {
        window: "cgwindow:8".into(),
        ..fg_title_rotated
    };
    assert!(!post_write_foreground_compatible(
        Some(&fg_before),
        Some(&fg_other_win),
        &ctx_ok,
    ));
    assert!(!post_write_foreground_compatible(
        Some(&fg_before),
        None,
        &ctx_ok,
    ));

    // P2-R3-1: Even when `a == b`, forged epochs, moved geometry, or Unknown AXDocument MUST fail closed!
    assert!(!post_write_foreground_compatible(
        Some(&fg_forged),
        Some(&fg_forged),
        &ctx_ok,
    ));
    assert!(!post_write_foreground_compatible(
        Some(&fg_moved),
        Some(&fg_moved),
        &ctx_ok,
    ));
    let ctx_unknown_doc = ForegroundPostWriteContext {
        before_document: &DocumentIdentity::Unknown,
        after_document: &DocumentIdentity::Unknown,
        ..ctx_ok
    };
    assert!(!post_write_foreground_compatible(
        Some(&fg_before),
        Some(&fg_before),
        &ctx_unknown_doc,
    ));
    // Legitimate unchanged foreground with empty CG kCGWindowName (AX-only mode) still binds guard_rect.
    let fg_empty_cg = rwi_core::ForegroundState {
        native_epoch: expected_foreground_epoch(42, process, 7, rect, ""),
        ..fg_before.clone()
    };
    let ctx_empty_cg = ForegroundPostWriteContext {
        cg_title: "",
        ..ctx_ok
    };
    assert!(post_write_foreground_compatible(
        Some(&fg_empty_cg),
        Some(&fg_empty_cg),
        &ctx_empty_cg,
    ));
    let fg_empty_cg_moved = rwi_core::ForegroundState {
        native_epoch: expected_foreground_epoch(42, process, 7, moved_rect, ""),
        ..fg_before
    };
    assert!(!post_write_foreground_compatible(
        Some(&fg_empty_cg_moved),
        Some(&fg_empty_cg_moved),
        &ctx_empty_cg,
    ));
}
