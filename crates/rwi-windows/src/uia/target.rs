//! Fresh exact-element revalidation without enumerating unrelated controls.
//! Locators never change: a focused/hit/BFS element must equal the original ID.
use super::{actions, *};

pub(crate) fn read(w: HWND, pid: u32, epoch: &str, target: &rwi_core::Resolved) -> Result<Walk> {
    let wanted = target.scope.element.as_deref().ok_or_else(|| {
        fault(
            "exact_element_required",
            "Targeted revalidation requires the original semantic ID.",
        )
    })?;
    let start = Instant::now();
    let client = Client::new()?;
    let root = client.root(w)?;
    let root_runtime_id = runtime_id(&root)?;
    let (modal, interaction_state, blocked_by_modal) = root_window_state(&root);
    let (e, focused_runtime, focus_unavailable) =
        actions::locate_exact_element(&client, &root, w, pid, epoch, wanted, target.point, start)?;
    // Ancestry/BFS can block/pump provider work. Never read stale cached properties
    // from before that proof, or use a plain ElementFromPoint as a full cache.
    let e = {
        let _call = native_call("uia_target_refresh_cache")?;
        api("uia_target_refresh_failed", unsafe {
            e.BuildUpdatedCache(&client.cache)
        })?
    };
    if actions::element_id(w, pid, epoch, &runtime_id(&e)?) != wanted {
        return Err(fault(
            "uia_target_changed",
            "Refreshed element no longer has the original runtime identity.",
        ));
    }
    client.under_root(&root, &e)?;
    let (window_bounds, window_blocked) = root_window_context(w, blocked_by_modal);
    let mut reader = observation::Reader::new(
        &client,
        &root,
        w,
        pid,
        epoch,
        start,
        focused_runtime,
        window_bounds,
        window_blocked,
    );
    reader.append(&e, None)?;
    checkpoint("uia_target_read_returned")?;
    Ok(Walk {
        root_runtime_id,
        root_element: None,
        elements: reader.elements,
        details: reader.details,
        modal,
        interaction_state,
        blocked_by_modal,
        complete: false,
        truncation: Some(
            "one exact target revalidated; unrelated descendants not requested".into(),
        ),
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.,
        focus_unavailable,
        document_state: None,
        document_context_unavailable: Some(
            "native-element policy; not a whole-document proof".into(),
        ),
        chromium_uia_wake_attempted: false,
        skipped_transparent_wrappers: 0,
        offscreen_rows_omitted: 0,
        passive_text_nodes_omitted: 0,
    })
}
