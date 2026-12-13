//! Exact-object AX focus. This route never posts HID, activates, clicks or types.
//! Core owns the real lease/durable reservation; a plan is only a write ceiling.
use super::*;
use core_foundation::{base::TCFType, boolean::CFBoolean, string::CFString};
use rwi_core::semantic_focus::{
    ApplicationFocusCustody, EditableClass, ExactEvidence, FocusBooleanRead, FocusNativeFacts,
    FocusPlatform, FocusProbeUnknownCause, FocusPublicApplicationReadback, FocusReadback,
    FocusReadbackAxisPair, FocusReadbackDiagnostics, FocusReadbackProbe, FocusSetterAttempt,
    FocusWritePlan, ProbeOrigin,
};

struct Sample {
    meta: Metadata,
    application: Cf,
    window: Cf,
    element: Cf,
    owner: u32,
    provider_epoch: String,
    before_document: Option<String>,
    facts: FocusNativeFacts,
    foreground: ForegroundCustodySample,
}

mod custody;
pub(super) use custody::{ForegroundCustodySample, read_foreground_custody};
#[cfg(test)]
use custody::{
    PublicApplicationIdentity, read_full_foreground_if_same_application,
    require_public_application_pair,
};

mod post_write;
use post_write::{post_write_binding_compatible, post_write_foreground_compatible};

mod probes;
use probes::*;

/// AppKit `NSTextView` (`AXTextArea` in TextEdit) inherits `NSView`, not `NSControl`,
/// so `AXEnabled` is absent (`None`) while `AXValue`/`AXFocused` remain writable.
/// Match `continuation.rs:84` (`computer.type_text`): reject explicit `Some(false)`,
/// allow `None`, and keep visible/occluded/point/revision strictly exact.
pub(super) fn semantic_focus_element_facts_match(element: &Element, target: &Resolved) -> bool {
    element.enabled != Some(false)
        && element.visible == Some(true)
        && element.occluded == Some(false)
        && element.point == target.point
        && target.element_revision.as_ref() == Some(&element.revision())
}

impl NativeMac {
    fn semantic_focus_sample(
        &self,
        target: &Resolved,
        expected: Option<&Binding>,
        expected_custody: Option<&ForegroundCustodySample>,
    ) -> Result<Sample> {
        let _call = operation::native_call("macos_semantic_focus_exact_preflight")?;
        if !self.allow_input || unsafe { ffi::AXIsProcessTrusted() } == 0 {
            return Err(fault(
                "focus_input_not_enabled",
                "Existing exact input principal and AX permission required; no permission request.",
            ));
        }
        if self.semantic_only
            || target.placement_only
            || target.native_action.is_some()
            || target.scope.pid != self.pid
            || target.scope.window != self.window_name()
            || target.scope.element.is_none()
            || target.source_region.is_some()
            || target.pixel_anchor.is_some()
            || target.red_marker_anchor.is_some()
            || target.pixel_anchor_used
        {
            return Err(fault(
                "exact_semantic_element_required",
                "Ordinary exact retained visual window/element only; no pixel, AXAction or logical-surface substitution.",
            ));
        }
        // The ordinary native-element policy retains its real observed visibility
        // and revision checks. No forged native_action to bypass settled AX reads.
        let meta = self.metadata_for(Some(target))?;
        if meta.identity != self.identity
            || meta.blocked != Some(false)
            || !meta.mapping_ready
            || expected.is_some_and(|binding| !same_native_binding(binding, &meta.binding))
        {
            return Err(fault(
                "focus_context_changed",
                "Native session/window/context/modal grounding changed; no setter.",
            ));
        }
        let description = meta
            .elements
            .iter()
            .find(|e| Some(&e.element.id) == target.scope.element.as_ref())
            .ok_or_else(|| {
                fault(
                    "semantic_object_expired",
                    "Exact returned Native element is absent; no search substitute.",
                )
            })?;
        if !semantic_focus_element_facts_match(&description.element, target) {
            return Err(fault(
                "focus_element_changed",
                "Exact enabled/visible/revision facts changed or unknown; no setter.",
            ));
        }
        if description.text_class != TextClass::Plain {
            return Err(fault(
                "plain_editable_element_required",
                "Secure/unclassified/nontext targets do not receive focus probes or setters.",
            ));
        }
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        ax_type(&application)?;
        timeout(&application, 0.05)?;
        let row = self.window_record()?;
        let window = self.resolve_window_element(&application, row.rect)?;
        ax_type(&window)?;
        if !row.rect.same(meta.rect)
            || !ax_rect(&window)?.same(row.rect)
            || ffi::window_number_for_ax_element(&window) != Some(self.window)
        {
            return Err(fault(
                "focus_window_identity_changed",
                "Selected AX/CG object and bounds must match exactly; no geometry-only match.",
            ));
        }
        let element = objects::exact(
            &window,
            self.pid,
            target.scope.element.as_deref().expect("checked element"),
            &self.objects,
        )?;
        ax_type(&element)?;
        if description.element.enabled.is_none() {
            classify_enabled_attr_read(element.attr("AXEnabled").map(|v| v.boolean()))?;
        }
        let owner = element.pid()?;
        let provider_epoch = delegation::validate_hosted_descendant(self.pid, owner)?;
        let foreground = read_foreground_custody(self.pid, expected_custody)?;
        let app_focus = cf_focus_match(&application, "AXFocusedWindow", &window, self.pid);
        let value_writable = writable(&element, "AXValue");
        let focused_writable = writable(&element, "AXFocused");
        let focused = boolean(&element, "AXFocused");
        let facts = FocusNativeFacts {
            platform: FocusPlatform::Macos,
            application_focus_custody: application_custody(
                self.pid,
                foreground.identity.pid,
                foreground
                    .full_window
                    .as_ref()
                    .map(|full| full.window == self.window_name()),
                app_focus,
            ),
            input_principal: ExactEvidence::Verified, // Backend's actual authenticated allow_input, never caller facts.
            accessibility_permission: ExactEvidence::Verified,
            retained_element: ExactEvidence::Verified,
            element_window_cf: ExactEvidence::Verified,
            process_lifetime: ExactEvidence::Verified,
            cg_window_binding: ExactEvidence::Verified,
            native_context: ExactEvidence::Verified,
            editable_class: match (value_writable.native_status, value_writable.value) {
                (0, Some(true)) => EditableClass::PlainEditable,
                (0, Some(false)) => EditableClass::PlainReadOnly,
                _ => EditableClass::Unknown,
            },
            probe_origin: ProbeOrigin::FreshExactObject,
            value_writable,
            focused_writable,
            focused,
        };
        let after = self.capture_guard_metadata()?;
        let after_window = self.resolve_window_element(&application, self.window_record()?.rect)?;
        if after.identity != meta.identity
            || after.binding != meta.binding
            || after.blocked != meta.blocked
            || unsafe { ffi::CFEqual(window.0, after_window.0) } == 0
            || process_epoch(owner)? != provider_epoch
        {
            return Err(fault(
                "focus_context_changed",
                "Exact provider/window/context changed during focus probe; no setter.",
            ));
        }
        let foreground_after = read_foreground_custody(self.pid, Some(&foreground))?;
        let after_app_focus = cf_focus_match(&application, "AXFocusedWindow", &window, self.pid);
        let custody_after = application_custody(
            self.pid,
            foreground_after.identity.pid,
            foreground_after
                .full_window
                .as_ref()
                .map(|full| full.window == self.window_name()),
            after_app_focus,
        );
        if custody_after != facts.application_focus_custody
            || custody_after != ApplicationFocusCustody::NoActiveForeignSibling
        {
            return Err(fault(
                "focus_application_custody_unknown",
                "Active sibling/unknown application-focus resource refuses semantic focus; no automatic foreground switch.",
            ));
        }
        let before_document = window.attr("AXDocument").ok().and_then(|v| v.string().ok());
        Ok(Sample {
            meta,
            application,
            window,
            element,
            owner,
            provider_epoch,
            before_document,
            facts,
            foreground: foreground_after,
        })
    }

    pub(crate) fn semantic_focus_preflight(&self, target: &Resolved) -> Result<FocusNativeFacts> {
        Ok(self.semantic_focus_sample(target, None, None)?.facts)
    }

    fn semantic_focus_readback(
        &self,
        sample: &Sample,
        plan: FocusWritePlan,
        status: Option<i32>,
    ) -> Result<FocusReadback> {
        self.semantic_focus_readback_with_title_policy(sample, plan, status, false)
    }

    fn semantic_focus_readback_with_title_policy(
        &self,
        sample: &Sample,
        plan: FocusWritePlan,
        status: Option<i32>,
        allow_post_write_title_change: bool,
    ) -> Result<FocusReadback> {
        let binding_ok = |candidate: &Metadata, candidate_window: &Cf| {
            if allow_post_write_title_change {
                let after_document = candidate_window
                    .attr("AXDocument")
                    .ok()
                    .and_then(|v| v.string().ok());
                post_write_binding_compatible(
                    &sample.meta,
                    candidate,
                    &self.process,
                    self.semantic_only,
                    sample.before_document.as_deref(),
                    after_document.as_deref(),
                )
            } else {
                candidate.identity == sample.meta.identity
                    && candidate.binding == sample.meta.binding
                    && candidate.blocked == sample.meta.blocked
            }
        };
        timeout(&sample.element, 0.05)?;
        let element_focused = boolean_readback_probe(&sample.element, "AXFocused");
        let focused_ui_element_cf_match = cf_focus_readback_probe(
            &sample.application,
            "AXFocusedUIElement",
            &sample.element,
            self.pid,
        );
        let application_focused_window_cf_match = cf_focus_readback_probe(
            &sample.application,
            "AXFocusedWindow",
            &sample.window,
            self.pid,
        );
        let after = self.capture_guard_metadata()?;
        let after_window =
            self.resolve_window_element(&sample.application, self.window_record()?.rect)?;
        if !binding_ok(&after, &after_window)
            || unsafe { ffi::CFEqual(sample.window.0, after_window.0) } == 0
            || process_epoch(sample.owner)? != sample.provider_epoch
        {
            return Err(fault(
                "focus_context_changed_after_call",
                "Focus readback crossed an exact provider/window/context change; no goal conclusion.",
            ));
        }
        // A second independent set of focus reads rejects non-atomic disagreement,
        // but never resends a setter or pretends it continuously observed focus.
        let e2 = boolean_readback_probe(&sample.element, "AXFocused");
        let u2 = cf_focus_readback_probe(
            &sample.application,
            "AXFocusedUIElement",
            &sample.element,
            self.pid,
        );
        let w2 = cf_focus_readback_probe(
            &sample.application,
            "AXFocusedWindow",
            &sample.window,
            self.pid,
        );
        let consistent = |a: FocusBooleanRead, b: FocusBooleanRead| {
            if a.native_status == b.native_status && a.value == b.value {
                a
            } else {
                FocusBooleanRead {
                    native_status: b.native_status,
                    value: None,
                }
            }
        };
        let final_guard = self.capture_guard_metadata()?;
        let final_window =
            self.resolve_window_element(&sample.application, self.window_record()?.rect)?;
        if !binding_ok(&final_guard, &final_window)
            || unsafe { ffi::CFEqual(sample.window.0, final_window.0) } == 0
            || process_epoch(sample.owner)? != sample.provider_epoch
        {
            return Err(fault(
                "focus_context_changed_after_call",
                "Final independent readback context changed; no goal conclusion or replay.",
            ));
        }
        let foreground_after = read_foreground_custody(self.pid, Some(&sample.foreground))?;
        // Capture Copy-valued axis summaries before diagnostics owns the probes.
        let element_focused_raw = consistent(element_focused.raw, e2.raw);
        let focused_ui_element_cf_match_raw = consistent(focused_ui_element_cf_match.raw, u2.raw);
        let application_focused_window_cf_match_raw =
            consistent(application_focused_window_cf_match.raw, w2.raw);
        let mut diagnostics = FocusReadbackDiagnostics::new(
            FocusReadbackAxisPair::new(element_focused, e2),
            FocusReadbackAxisPair::new(focused_ui_element_cf_match, u2),
            FocusReadbackAxisPair::new(application_focused_window_cf_match, w2),
        );
        if sample.foreground.full_window.is_none() {
            diagnostics.public_application_custody = Some(FocusPublicApplicationReadback {
                scope: "public_frontmost_application_identity_only",
                before_pid: sample.foreground.identity.pid,
                before_process_start: sample.foreground.identity.process_start.clone(),
                after_pid: foreground_after.identity.pid,
                after_process_start: foreground_after.identity.process_start.clone(),
                retained_application_equal: foreground_after.application.same_previous(),
                process_lifetime_equal: Some(
                    sample.foreground.identity.process_start
                        == foreground_after.identity.process_start,
                ),
                full_foreground_window_known: false,
            });
        }
        Ok(FocusReadback {
            write_plan: plan,
            setter_attempt: if status.is_some() {
                FocusSetterAttempt::Attempted
            } else {
                FocusSetterAttempt::NotAttempted
            },
            setter_status: status,
            element_focused: element_focused_raw,
            focused_ui_element_cf_match: focused_ui_element_cf_match_raw,
            application_focused_window_cf_match: application_focused_window_cf_match_raw,
            os_foreground_before: sample.foreground.full_window.clone(),
            os_foreground_after: foreground_after.full_window,
            readback_diagnostics: Some(diagnostics),
        })
    }

    pub(crate) fn dispatch_semantic_focus(
        &self,
        expected: &Binding,
        target: &Resolved,
        ceiling: FocusWritePlan,
    ) -> Result<FocusReadback> {
        // Wait for cold-activated Chromium/Electron action bridge before sampling & writing AXFocused (P2-1).
        crate::native::metadata::wait_for_cold_action_readiness(self.pid, &self.process)?;
        let (plan, sample, attempted) = once(
            || {
                let fresh = self.semantic_focus_sample(target, Some(expected), None)?;
                let plan = refine_plan(ceiling, &fresh.facts)?;
                if plan == FocusWritePlan::SetAXFocusedTrueOnce
                    && fresh.foreground.identity.pid == self.pid
                {
                    crate::activity::require_settled(
                        crate::activity::ActivitySource::SessionStrict,
                        "macos_semantic_focus_user_active_debounce",
                        "Foreground app focus yields to sustained or unknown input.",
                    )?;
                }
                Ok((plan, fresh))
            },
            |approved, sample| {
                // Re-read the actual exact object at the Native write boundary; the
                // earlier Core preflight/sidecar cannot stand in for this guard.
                let fresh =
                    self.semantic_focus_sample(target, Some(expected), Some(&sample.foreground))?;
                if unsafe { ffi::CFEqual(sample.window.0, fresh.window.0) } == 0
                    || unsafe { ffi::CFEqual(sample.element.0, fresh.element.0) } == 0
                    || sample.owner != fresh.owner
                    || sample.provider_epoch != fresh.provider_epoch
                {
                    return Err(fault(
                        "focus_native_object_changed",
                        "Exact retained window/element/provider changed at boundary; no setter.",
                    ));
                }
                let mut fresh = fresh;
                fresh.facts.focused = boolean(&fresh.element, "AXFocused");
                fresh.facts.focused_writable = writable(&fresh.element, "AXFocused");
                fresh.facts.value_writable = writable(&fresh.element, "AXValue");
                let plan = refine_plan(approved, &fresh.facts)?;
                let foreground = read_foreground_custody(self.pid, Some(&fresh.foreground))?;
                let custody = application_custody(
                    self.pid,
                    foreground.identity.pid,
                    foreground
                        .full_window
                        .as_ref()
                        .map(|full| full.window == self.window_name()),
                    cf_focus_match(
                        &fresh.application,
                        "AXFocusedWindow",
                        &fresh.window,
                        self.pid,
                    ),
                );
                if custody != ApplicationFocusCustody::NoActiveForeignSibling {
                    return Err(fault(
                        "focus_application_custody_unknown",
                        "Final exact global/app-focus samples conflict or show an active sibling; no setter.",
                    ));
                }
                if plan == FocusWritePlan::SetAXFocusedTrueOnce
                    && foreground.identity.pid == self.pid
                    && crate::activity::seconds_since_user_input()
                        .is_none_or(|seconds| seconds < 1.2)
                {
                    return Err(crate::activity::user_active_fault(
                        "Recent/unknown activity conflicts with this foreground app-focus resource.",
                        None,
                    ));
                }
                fresh.foreground = foreground;
                Ok((plan, fresh))
            },
            |sample| {
                let _call = operation::native_call("macos_semantic_focus_setter_once")?;
                with_focus_setter_budget(
                    |seconds| timeout(&sample.element, seconds),
                    || {
                        let name = CFString::new("AXFocused");
                        let yes = CFBoolean::true_value();
                        operation::checkpoint("before_exact_semantic_focus_setter")?;
                        // This actual pair is retained even when saturated/concurrent. The
                        // Agent exemption accepts only known non-saturated before + 1.
                        let before = self
                            .dispatches
                            .fetch_update(
                                std::sync::atomic::Ordering::AcqRel,
                                std::sync::atomic::Ordering::Acquire,
                                |n| Some(n.saturating_add(1)),
                            )
                            .expect("saturating update always returns Some");
                        let native_status = unsafe {
                            ffi::AXUIElementSetAttributeValue(
                                sample.element.0,
                                name.as_concrete_TypeRef().cast(),
                                yes.as_concrete_TypeRef().cast(),
                            )
                        };
                        let after = self.dispatches.load(std::sync::atomic::Ordering::Acquire);
                        Ok((native_status, before, after))
                    },
                )
            },
        )?;
        let status = attempted.map(|(native_status, _, _)| native_status);
        let readback = self
            .semantic_focus_readback(&sample, plan, status)
            .map(|initial| {
                rwi_core::semantic_focus::settle_focus_readback(initial, || {
                    let _call = operation::native_call("macos_semantic_focus_settle_readonly")?;
                    self.semantic_focus_readback(&sample, plan, status)
                })
            });
        if let Some(native_status) = status
            && (native_status != 0 || readback.is_err())
        {
            let mut error = fault(
                "semantic_focus_unconfirmed",
                "Exact AXFocused setter returned or readback failed; effect unknown. Read existing operation, never replay or fall back.",
            );
            error.diagnostic = Some(Box::new(serde_json::json!({
                "version":1,"api":"AXUIElementSetAttributeValue","attribute":"AXFocused",
                "operation_kind":"semantic_focus","native_setter_attempted":true,"native_setter_attempts":1,
                "native_setter_timeout_ms":250,
                "native_status":native_status,"native_dispatch_counter_known":true,
                "native_dispatch_count_before":attempted.map(|(_, before, _)| before),
                "native_dispatch_count_after":attempted.map(|(_, _, after)| after),
                "native_call_pending":false,"native_resources_released":true,
                "held_input_resources":false,"replay_allowed":false,
                "scope":target.scope,"readback_error":readback.as_ref().err(),
                "focus_readback":readback.as_ref().ok().map(|r| rwi_core::semantic_focus::summarize_focus_readback(r.clone()))
            })));
            return Err(error);
        }
        readback
    }
}

mod set_text;

#[cfg(test)]
mod tests;
