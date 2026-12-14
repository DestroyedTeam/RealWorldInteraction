//! AX continuation objects stay on the synchronous input worker's stack.
use super::*;
use continuation::{Facts, Kind};
#[path = "anchor_native/hit_evidence.rs"]
mod hit_evidence;
#[path = "anchor_native/system_window_hit.rs"]
mod system_window_hit;

fn application_hit_geometry(bounds: Rect, point: [f64; 2]) -> bool {
    bounds.valid() && bounds.contains(point)
}

fn window_local_offdisplay_point(displays: &[Display], window: Rect, point: [f64; 2]) -> bool {
    window_mapping_ready(displays, window)
        && application_hit_geometry(window, point)
        && !displays.iter().any(|display| display.rect.contains(point))
}

/// Physical system-cursor delivery cannot use background tree selection to
/// authorize another window or an application provider's incompatible hit.
fn foreground_hit_matches(
    owner_matches: bool,
    same_window: bool,
    bounds: Rect,
    point: [f64; 2],
) -> bool {
    owner_matches && same_window && application_hit_geometry(bounds, point)
}

pub(super) fn require_foreground_pointer_hit(
    native: &NativeMac,
    expected: &rwi_core::ForegroundState,
    point: [f64; 2],
) -> Result<()> {
    let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(native.pid as i32))? };
    unsafe {
        ffi::AXUIElementSetMessagingTimeout(application.0, 0.05);
    }
    let root = native.resolve_window_element(&application, native.window_record()?.rect)?;
    let hit = match hit_test(&application, point) {
        Ok(hit) => hit,
        Err(err) if foreground_hit::is_ax_hit_test_not_implemented(&err) => {
            return foreground_hit::verify_not_implemented_fallback(native, expected, &root, point);
        }
        Err(err) => return Err(err),
    };
    let bounds = ax_rect(&hit)?;
    let same_window = metadata::same_owning_window(&hit, &root, native.pid) == Some(true);
    if !foreground_hit_matches(
        hit.pid().ok() == Some(native.pid),
        same_window,
        bounds,
        point,
    ) {
        let mut error = fault(
            "foreground_hit_unproven",
            "Physical input requires a positive exact-window native hit at the actual point; no window-local or background substitution.",
        );
        error.diagnostic = Some(Box::new(serde_json::json!({
            "point":point,
            "hit_bounds":[bounds.x,bounds.y,bounds.w,bounds.h],
            "same_native_window":same_window,
            "current_batch_native_input_dispatched":false,
            "replay_allowed":false,
        })));
        return Err(error);
    }
    require_nonsecure_input(&element_description(&hit)?)
}

/// Grounding stays in the pinned application; otherwise walk the exact window.
/// Never set a timeout on AXUIElementCreateSystemWide: that changes the global
/// timeout for every AX object in this agent, including later action callbacks.
fn point_element(
    window: &Cf,
    pid: u32,
    point: [f64; 2],
    evidence: &mut hit_evidence::PointHitEvidence,
) -> Result<(Cf, bool)> {
    // Application hit testing consumes screen coordinates. A point in the
    // offdisplay part of a positively mapped partial window has no physical
    // screen receiver. Resolve its metadata from the exact window's native
    // children instead; do not clamp or borrow an application/menu-bar object.
    if window_local_offdisplay_point(&displays()?, ax_rect(window)?, point) {
        evidence.application_probe = "not_applicable_offdisplay";
        let hit = element_at_point(window, point)?.ok_or_else(|| {
            fault(
                "window_local_hit_unproven",
                "No native descendant contains this window-local point; no input dispatched.",
            )
        })?;
        if hit.pid().ok() != Some(pid) || !application_hit_geometry(ax_rect(&hit)?, point) {
            return Err(fault(
                "window_local_hit_unproven",
                "The exact-window descendant owner or geometry is unproven; no input dispatched.",
            ));
        }
        evidence.selection = "exact_window_tree_candidate";
        return Ok((hit, false));
    }
    let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(pid as i32))? };
    unsafe {
        ffi::AXUIElementSetMessagingTimeout(application.0, 0.05);
    }
    let probe = evidence.record_probe(hit_test(&application, point));
    if let Ok(hit) = probe
        && hit.pid().ok() == Some(pid)
    {
        evidence.application_probe = "same_pid_inexact_window_or_geometry";
        let bounds_result = ax_rect(&hit);
        let mut same_window = false;
        if let Ok(bounds) = bounds_result {
            same_window = unsafe { ffi::CFEqual(hit.0, window.0) != 0 }
                || metadata::owning_window(&hit, pid)
                    .ok()
                    .is_some_and(|owner| unsafe { ffi::CFEqual(owner.0, window.0) != 0 });
            if same_window && application_hit_geometry(bounds, point) {
                evidence.exact_application_hit();
                return Ok((hit, true));
            }
        }
        // Background events address the already selected native window, not the
        // application hit's frontmost panel (or a CEF leaf lacking AX bounds).
        if ax_rect(window)?.contains(point)
            && let Some(candidate) = element_at_point(window, point)?
            && candidate.pid().ok() == Some(pid)
            && application_hit_geometry(ax_rect(&candidate)?, point)
        {
            evidence.selection = "exact_window_tree_candidate";
            return Ok((candidate, false));
        }
        let bounds = bounds_result?;
        let mut error = fault(
            "input_boundary_changed",
            "Application hit is not a valid exact-window hit and no native window descendant contains the actual point. No input dispatched.",
        );
        error.diagnostic = Some(Box::new(serde_json::json!({
            "changed":["hit_rect"], "point":point,
            "hit_bounds":[bounds.x,bounds.y,bounds.w,bounds.h],
            "same_native_window":same_window,
            "current_batch_native_input_dispatched":false,
            "prior_batches_may_have_dispatched":true, "replay_allowed":false,
        })));
        return Err(error);
    }
    Ok(evidence.tree_candidate(element_at_point(window, point)?, window))
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
struct WindowCanvasProof {
    application_hit: bool,
    exact_window_object: bool,
    same_pid: bool,
    exact_window_number: bool,
    children_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    system_window_hit: Option<bool>,
}

fn local_pixel_canvas(role: Option<&str>, proof: WindowCanvasProof) -> bool {
    // Preserve the existing scrolling-canvas path. A window-level canvas is a
    // separate, positively proven case, never a fallback for failed hit testing.
    role == Some("AXScrollArea")
        || (role == Some("AXWindow")
            && proof.exact_window_object
            && proof.same_pid
            && proof.exact_window_number
            && ((proof.application_hit && proof.children_count == Some(0))
                || proof.system_window_hit == Some(true)))
}
pub(super) struct AxObject(Cf);
impl AxObject {
    /// The exact native element, for actions that must not go through
    /// synthetic event routing (e.g. an accessibility press).
    pub(super) fn native(&self) -> &Cf {
        &self.0
    }
}
impl PartialEq for AxObject {
    fn eq(&self, other: &Self) -> bool {
        unsafe { ffi::CFEqual(self.0.0, other.0.0) != 0 }
    }
}

/// Selects which point-hit proof applies to an animated local pixel anchor.
/// `ExplicitForegroundHid` is valid only for the explicit `foreground_system`
/// click route whose `foreground_move::guard` proves exact-window point hit,
/// current foreground and idle HID immediately before `CGEventPost(HID)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CanvasProofMode {
    Background,
    ExplicitForegroundHid,
}

fn requires_local_canvas_proof(pixel_anchor_used: bool, mode: CanvasProofMode) -> bool {
    pixel_anchor_used && matches!(mode, CanvasProofMode::Background)
}

impl NativeMac {
    pub(super) fn input_anchor_facts(
        &self,
        target: &Resolved,
        kind: Kind,
    ) -> Result<Facts<AxObject>> {
        self.input_anchor_facts_in_sequence(target, kind, None, CanvasProofMode::Background)
    }
    pub(super) fn precheck_pixel_anchor(
        &self,
        target: &Resolved,
        kind: Kind,
        expected: &Binding,
        foreground_hid: bool,
    ) -> Result<()> {
        if !target.pixel_anchor_used {
            return Ok(());
        }
        let mode = if foreground_hid {
            CanvasProofMode::ExplicitForegroundHid
        } else {
            CanvasProofMode::Background
        };
        self.input_anchor_facts_in_sequence(target, kind, None, mode)?
            .validate(expected, target, kind)
    }
    pub(super) fn input_anchor_facts_in_sequence(
        &self,
        target: &Resolved,
        kind: Kind,
        continuing_text_hit: Option<&AxObject>,
        canvas_mode: CanvasProofMode,
    ) -> Result<Facts<AxObject>> {
        let _call = operation::native_call("macos_input_anchor_read")?;
        let permitted =
            || unsafe { ffi::AXIsProcessTrusted() != 0 && ffi::CGPreflightPostEventAccess() };
        if !permitted() {
            return Err(fault(
                "input_permission_missing",
                "Native AX or posting permission changed; no prompt or input.",
            ));
        }
        let identity = console_identity()?;
        let process = process_epoch(self.pid)?;
        if identity != self.identity || process != self.process {
            return Err(fault(
                "session_or_process_changed",
                "No more input in a replaced native context or process.",
            ));
        }
        let window = self.window_record()?;
        let rect = window.rect;
        // Background operation: resolve the exact AX window from the target
        // application; no focused-application or focused-window requirement.
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 0.05);
        }
        let window_element = self.resolve_window_element(&application, rect)?;
        if !ax_rect(&window_element)?.same(rect) {
            return Err(fault(
                "window_binding_changed",
                "The exact AX window no longer matches the pinned native bounds.",
            ));
        }
        let mut point_hit_evidence = hit_evidence::PointHitEvidence::default();
        let mut exact_target_node: Option<Cf> = None;
        let mut hosted_label_window: Option<Cf> = None;
        let continuing_text = continuing_text_hit.is_some() && matches!(kind, Kind::Text);
        // For continuing `Kind::Text` batches (`AUDIT-20261214-008` P1-R4-NEW-1),
        // revalidate the retained `Sequence` anchor handle directly (full timeout,
        // Apple-signed hosted descendant, non-hidden, window/ancestry, and epoch
        // checks) instead of re-checking the initial geometry-derived public ID via
        // `objects::exact`, so in-place resizing editors (`text_resized_in_place`)
        // remain reachable while preserving XPC panel and layered-overlay safety.
        let resolve_original = |id: &str| -> Result<Cf> {
            if let Some(anchor_hit) = continuing_text_hit.filter(|_| matches!(kind, Kind::Text)) {
                super::super::objects::revalidate_retained_element(
                    &window_element,
                    self.pid,
                    anchor_hit.native(),
                )
            } else {
                super::super::objects::exact(&window_element, self.pid, id, &self.objects)
            }
        };
        let (mut hit, application_hit) = if target.native_action.is_some() {
            point_hit_evidence.selection = "exact_advertised_native_action";
            (
                super::super::objects::exact(
                    &window_element,
                    self.pid,
                    target.scope.element.as_deref().ok_or_else(|| {
                        fault("native_action_target_missing", "Exact element required.")
                    })?,
                    &self.objects,
                )?,
                false,
            )
        } else {
            // For an exact element hosted inside an Apple-signed `openAndSavePanelService`
            // XPC panel (`node.pid() != self.pid`), probe via `delegation::hosted_panel_hit_test`
            // so default `click` / `type_text` do not stall on the outer `NSRemoteView`
            // (`AUDIT-20261214-004` P1-R3-NEW-2).
            let mut hosted_hit: Option<(Cf, bool)> = None;
            if let Some(id) = target.scope.element.as_deref() {
                let original = resolve_original(id)?;
                if original.pid().ok().is_some_and(|p| p != self.pid)
                    && let Some(result) = delegation::hosted_panel_hit_test(
                        &application,
                        &window_element,
                        &original,
                        target.point,
                        Instant::now() + Duration::from_millis(40),
                    )
                {
                    let hosted = result?;
                    if hosted.hosted_panel_verified {
                        point_hit_evidence.exact_application_hit();
                        hosted_label_window = hosted.verified_label_window;
                        hosted_hit = Some((hosted.hit, true));
                    }
                }
                exact_target_node = Some(original);
            }
            match hosted_hit {
                Some(found) => found,
                None => point_element(
                    &window_element,
                    self.pid,
                    target.point,
                    &mut point_hit_evidence,
                )?,
            }
        };
        // Preserve an already referenced button when its passive text label is
        // the actual native hit, OR an already referenced plain AXTextArea when
        // a same-window passive overlay (e.g. Monaco `.view-lines`) receives the hit.
        // Never search by attributes or apply this to a pixel target, drag, another
        // control, or another window.
        if target.native_action.is_none()
            && (kind.allows_button_label_equivalence()
                || kind.allows_layered_text_overlay_equivalence())
            && let Some(id) = target.scope.element.as_deref()
        {
            let original = match exact_target_node {
                Some(node) => node,
                None => resolve_original(id)?,
            };
            if unsafe { ffi::CFEqual(original.0, hit.0) == 0 } {
                let label_window =
                    delegation::label_window_for_hit(&window_element, hosted_label_window.as_ref());
                let button_match = kind.allows_button_label_equivalence()
                    && label_hit::equivalent(
                        &original,
                        &hit,
                        label_window,
                        target.point,
                        Some("AXButton"),
                        Duration::from_millis(40),
                    )?;
                let layered_text_match = !button_match
                    && kind.allows_layered_text_overlay_equivalence()
                    && label_hit::equivalent(
                        &original,
                        &hit,
                        label_window,
                        target.point,
                        Some("AXTextArea"),
                        Duration::from_millis(40),
                    )?;
                if button_match || layered_text_match {
                    if let Ok(mut rows) = self.hit_diagnostics.lock()
                        && rows.len() < 8
                    {
                        rows.push(serde_json::json!({
                            "stage": if button_match {
                                "macos_original_button_label_hit"
                            } else {
                                "macos_original_layered_text_overlay_hit"
                            },
                            "original_element":id,
                            "hit_pid":hit.pid().ok(),"hit_role":hit.attr("AXRole").ok().and_then(|role|role.string().ok()),
                            "hit_window":hit.attr("AXWindow").ok().as_ref().and_then(ffi::window_number_for_ax_element),
                            "label_equivalent":true,"original_retained":true,"native_input_dispatched":false
                        }));
                    }
                    hit = original;
                }
            }
        }
        let hit_description =
            super::super::objects::describe(&hit, &window_element, &self.objects)?;
        if requires_local_canvas_proof(target.pixel_anchor_used, canvas_mode) {
            let role = hit_description.element.role.as_deref();
            let exact_window_number = ffi::window_number_for_ax_element(&hit) == Some(self.window)
                && ffi::window_number_for_ax_element(&window_element) == Some(self.window);
            let mut system_hit_evidence = None;
            let proof = if role == Some("AXWindow") {
                let children_count = window_element
                    .attr("AXChildren")
                    .ok()
                    .and_then(|value| unsafe { ffi::array(value.0, 64).ok() })
                    .map(|children| children.len());
                WindowCanvasProof {
                    application_hit,
                    // A real, independently owned system-wide hit is a different
                    // proof, not geometry fallback or an empty-AX inference.
                    system_window_hit: if application_hit && children_count == Some(0) {
                        None // Preserve the existing positive fast path, no extra RPC/read.
                    } else {
                        let evidence = system_window_hit::read(
                            &window_element,
                            self.pid,
                            self.window,
                            target.point,
                        );
                        let matched = evidence.matched;
                        system_hit_evidence = Some(evidence);
                        matched
                    },
                    exact_window_object: unsafe { ffi::CFEqual(hit.0, window_element.0) } != 0,
                    same_pid: hit.pid().ok() == Some(self.pid)
                        && window_element.pid().ok() == Some(self.pid),
                    exact_window_number,
                    // Unsupported/malformed/timeout is unknown, never an empty tree.
                    children_count,
                }
            } else {
                WindowCanvasProof::default()
            };
            hit_evidence::require_canvas(
                role,
                proof,
                target.point,
                point_hit_evidence,
                system_hit_evidence,
                matches!(kind, Kind::Drag),
                exact_window_number,
            )?;
        }
        require_nonsecure_input(&hit_description)?;
        if matches!(kind, Kind::Text | Kind::Keyboard) {
            // Later text batches are grounded by Sequence's retained CFEqual
            // object and focus, not the geometry-derived public element ID.
            let requested = if continuing_text && matches!(kind, Kind::Text) {
                Some(hit_description.element.id.as_str())
            } else {
                target.scope.element.as_deref()
            };
            require_keyboard_target(&hit_description, requested)?;
            if matches!(kind, Kind::Text) {
                require_text_target(&hit_description, requested)?;
            }
        }
        let focused = if kind.needs_focus() {
            let element = application.attr("AXFocusedUIElement")?;
            let focused_pid = element.pid()?;
            if focused_pid != self.pid
                && delegation::validate_hosted_descendant(self.pid, focused_pid).is_err()
            {
                return Err(fault(
                    "focus_changed",
                    "The focused native element belongs to another process.",
                ));
            }
            Some(AxObject(element))
        } else {
            None
        };
        let (layout, mapping_ready) = display_layout(rect)?;
        let facts = Facts {
            identity,
            process,
            scope: target.scope.clone(),
            window_rect: rect,
            hit_rect: ax_rect(&hit)?,
            hit_id: hit_description.element.id,
            focused,
            point: target.point,
            layout,
            mapping_ready,
            permissions: true,
            modal: self.modal_state(&application, &window_element),
            // Cross-window coverage does not block background delivery; input is
            // addressed to the pinned window/PID directly.
            occluded: false,
            enabled: hit.attr("AXEnabled").ok().and_then(|v| v.boolean()),
            writable: if matches!(kind, Kind::Text) {
                Some(hit.attribute_settable("AXValue")?)
            } else {
                None
            },
            class: hit_description.text_class,
            window: AxObject(window_element),
            hit: AxObject(hit),
        };
        if console_identity()? != facts.identity
            || process_epoch(self.pid)? != facts.process
            || !permitted()
        {
            return Err(fault(
                "input_boundary_changed",
                "Native context/process or TCC changed during continuation readback.",
            ));
        }
        Ok(facts)
    }
    pub(super) fn pointer_anchor_facts(&self, target: &Resolved) -> Result<Facts<AxObject>> {
        self.input_anchor_facts(target, Kind::Pointer)
    }
    pub(super) fn drag_anchor_facts(&self, target: &Resolved) -> Result<Facts<AxObject>> {
        self.input_anchor_facts(target, Kind::Drag)
    }
}

#[cfg(test)]
#[path = "anchor_native/tests.rs"]
mod canvas_tests;

#[cfg(test)]
#[path = "anchor_native/canvas_flow_tests.rs"]
mod canvas_flow_tests;
