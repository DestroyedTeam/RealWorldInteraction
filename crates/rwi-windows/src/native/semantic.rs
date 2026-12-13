//! Background-first Windows UIA native actions, semantic focus and set_text.
use super::*;

impl NativeWindows {
    pub(super) fn semantic_mutation_available(&self) -> bool {
        self.selected.is_some()
            && self
                .input_grant
                .as_ref()
                .is_some_and(|g| g.validate(&self.identity, input::now_ms()).is_ok())
            && self.grant_deadline.is_some_and(|d| Instant::now() < d)
    }

    fn require_semantic_grant(&self, window: &WindowRecord) -> Result<Instant> {
        let grant = self.input_grant.as_ref().ok_or_else(|| {
            fault(
                "input_not_enabled",
                "Use a fresh allocated --windows-input-grant with --allow-input; default is read-only.",
            )
        })?;
        grant.validate(&self.identity, input::now_ms())?;
        let deadline = self.grant_deadline.ok_or_else(|| {
            fault(
                "input_grant_expired",
                "Monotonic input grant deadline is missing; obtain a fresh input grant.",
            )
        })?;
        if Instant::now() >= deadline {
            return Err(fault(
                "input_grant_expired",
                "Allocated monotonic deadline passed; obtain a fresh input grant.",
            ));
        }
        if !grant.allows(window) {
            return Err(fault(
                "input_window_not_allocated",
                "Only the granted root and native-owned dialogs may receive semantic mutations.",
            ));
        }
        Ok(deadline)
    }

    pub(super) fn dispatch_bound_native_action(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
        action: &str,
        value: Option<&str>,
    ) -> Result<Option<bool>> {
        let r = match (intent, action) {
            (Intent::Click, a) if a != crate::uia_semantics::UIA_ACTION_SCROLL => {
                self.dispatch_native_action(expected, target, a, None)
            }
            (Intent::Scroll, a) if a == crate::uia_semantics::UIA_ACTION_SCROLL => {
                self.dispatch_native_action(expected, target, a, value)
            }
            _ => Err(fault(
                "unsupported_action",
                "Native action does not match the requested intent; no SendInput fallback.",
            )),
        };
        crate::live::hud::tap_act(&self.diagnostics, target, intent, value, r)
    }

    pub(super) fn prepare_text_effect_for_intent(
        &self,
        window: &WindowRecord,
        target: &Resolved,
        intent: &Intent,
        value: Option<&str>,
    ) -> Result<Option<uia::text_effect::Attempt>> {
        if !matches!(intent, Intent::Text) {
            return Ok(None);
        }
        Ok(Some(uia::text_effect::prepare(
            hwnd(&window.window)?,
            window.pid,
            window.native_epoch.as_deref(),
            target,
            value.unwrap_or_default(),
        )?))
    }

    pub(super) fn record_text_effect(
        &mut self,
        attempt: Option<uia::text_effect::Attempt>,
        dispatch_complete: bool,
    ) {
        self.text_effect = attempt.map(|a| uia::text_effect::finish(a, dispatch_complete));
    }

    pub(super) fn dispatch_native_action(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        action: &str,
        value: Option<&str>,
    ) -> Result<Option<bool>> {
        let grant = self.input_grant.clone().ok_or_else(|| {
            fault(
                "input_not_enabled",
                "Use a fresh allocated --windows-input-grant with --allow-input; default is read-only.",
            )
        })?;
        grant.validate(&self.identity, input::now_ms())?;
        let deadline = self.grant_deadline.ok_or_else(|| {
            fault(
                "input_grant_expired",
                "Monotonic input grant deadline is missing; obtain a fresh input grant.",
            )
        })?;
        if Instant::now() >= deadline {
            return Err(fault(
                "input_grant_expired",
                "Allocated monotonic deadline passed; obtain a fresh input grant.",
            ));
        }
        if self.agent_input.is_some() {
            self.fresh_agent_selected_proof(expected, target)?;
        }
        let _dpi = DpiScope::enter()?;
        let pre_window = self.current()?;
        if !grant.allows(&pre_window) {
            return Err(fault(
                "input_window_not_allocated",
                "Only the granted root and native-owned dialogs may receive actions.",
            ));
        }
        desktop::integrity::require_uipi_compatible(pre_window.pid)?;
        desktop::activity::ensure_window_responsive_within(
            hwnd(&pre_window.window)?,
            &pre_window.window,
            Some(deadline),
        )?;
        let now = self.revalidate(target)?;
        if !grounding_matches(expected, &now, target)
            || !now.mutation_ready
            || now.blocked != Some(false)
        {
            return Err(fault(
                "stale_reference",
                "Immediate native UIA action revalidation failed; no action dispatched.",
            ));
        }
        let window = self.current()?;
        crate::window_ready_policy::check_semantic_window_enabled(&window.window, window.enabled)?;
        if target.scope.window != window.window || target.scope.pid != window.pid {
            return Err(fault(
                "input_target_mismatch",
                "Reference belongs to another native window.",
            ));
        }
        if !grant.allows(&window) {
            return Err(fault(
                "input_window_not_allocated",
                "Only the granted root and native-owned dialogs may receive actions.",
            ));
        }
        let epoch = window.native_epoch.as_deref().ok_or_else(|| {
            fault(
                "window_epoch_unknown",
                "Selected window native epoch is unavailable.",
            )
        })?;
        uia::actions::perform_action(
            hwnd(&window.window)?,
            window.pid,
            epoch,
            target,
            action,
            value,
            &mut self.input_counters,
        )
    }

    pub(super) fn focus_element_preflight_impl(
        &mut self,
        reference: &Resolved,
    ) -> Result<rwi_core::semantic_focus::FocusNativeFacts> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let window = self.current()?;
        if reference.scope.window != window.window || reference.scope.pid != window.pid {
            return Err(fault(
                "input_target_mismatch",
                "Reference belongs to another native window.",
            ));
        }
        let epoch = window.native_epoch.as_deref().ok_or_else(|| {
            fault(
                "window_epoch_unknown",
                "Selected window native epoch is unavailable.",
            )
        })?;
        uia::actions::focus_element_preflight(
            hwnd(&window.window)?,
            window.pid,
            epoch,
            reference,
            self.semantic_mutation_available(),
        )
    }

    pub(super) fn focus_element_impl(
        &mut self,
        expected: &Binding,
        reference: &Resolved,
        plan: rwi_core::semantic_focus::FocusWritePlan,
    ) -> Result<rwi_core::semantic_focus::FocusReadback> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let pre_window = self.current()?;
        let deadline = self.require_semantic_grant(&pre_window)?;
        desktop::integrity::require_uipi_compatible(pre_window.pid)?;
        desktop::activity::ensure_window_responsive_within(
            hwnd(&pre_window.window)?,
            &pre_window.window,
            Some(deadline),
        )?;
        let now = self.revalidate(reference)?;
        if !grounding_matches(expected, &now, reference)
            || !now.mutation_ready
            || now.blocked != Some(false)
        {
            return Err(fault(
                "stale_reference",
                "Fresh native UIA focus revalidation failed; no SetFocus called.",
            ));
        }
        let window = self.current()?;
        crate::window_ready_policy::check_semantic_window_enabled(&window.window, window.enabled)?;
        let epoch = window.native_epoch.as_deref().ok_or_else(|| {
            fault(
                "window_epoch_unknown",
                "Selected window native epoch is unavailable.",
            )
        })?;
        uia::actions::focus_element_execute(
            hwnd(&window.window)?,
            window.pid,
            epoch,
            reference,
            plan,
            &mut self.input_counters,
        )
    }

    pub(super) fn set_text_preflight_impl(
        &mut self,
        reference: &Resolved,
    ) -> Result<rwi_core::set_text::SetTextNativeFacts> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let window = self.current()?;
        if reference.scope.window != window.window || reference.scope.pid != window.pid {
            return Err(fault(
                "input_target_mismatch",
                "Reference belongs to another native window.",
            ));
        }
        let epoch = window.native_epoch.as_deref().ok_or_else(|| {
            fault(
                "window_epoch_unknown",
                "Selected window native epoch is unavailable.",
            )
        })?;
        uia::actions::set_text_preflight(
            hwnd(&window.window)?,
            window.pid,
            epoch,
            reference,
            self.semantic_mutation_available(),
        )
    }

    pub(super) fn set_text_impl(
        &mut self,
        expected: &Binding,
        reference: &Resolved,
        text: &str,
    ) -> Result<rwi_core::set_text::SetTextReadback> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let pre_window = self.current()?;
        let deadline = self.require_semantic_grant(&pre_window)?;
        desktop::integrity::require_uipi_compatible(pre_window.pid)?;
        desktop::activity::ensure_window_responsive_within(
            hwnd(&pre_window.window)?,
            &pre_window.window,
            Some(deadline),
        )?;
        let now = self.revalidate(reference)?;
        if !grounding_matches(expected, &now, reference)
            || !now.mutation_ready
            || now.blocked != Some(false)
        {
            return Err(fault(
                "stale_reference",
                "Fresh native UIA set_text revalidation failed; no SetValue called.",
            ));
        }
        let window = self.current()?;
        crate::window_ready_policy::check_semantic_window_enabled(&window.window, window.enabled)?;
        let epoch = window.native_epoch.as_deref().ok_or_else(|| {
            fault(
                "window_epoch_unknown",
                "Selected window native epoch is unavailable.",
            )
        })?;
        uia::actions::set_text_execute(
            hwnd(&window.window)?,
            window.pid,
            epoch,
            reference,
            text,
            &mut self.input_counters,
        )
    }

    pub(super) fn window_local_revalidate_impl(&mut self, reference: &Resolved) -> Result<Scene> {
        if !reference.placement_only || reference.scope.element.is_some() {
            return Err(fault(
                "exact_window_reference_required",
                "Window-local revalidation requires an exact window-only reference.",
            ));
        }
        let started = Instant::now();
        let scope = crate::revalidation::Scope::RootIdentity;
        let result = self.scene(false, None, scope.clone(), Some(reference));
        self.revalidation_timings
            .record(scope, started.elapsed(), result.is_ok());
        result
    }

    pub(super) fn select_window_local_preflight_impl(
        &mut self,
        reference: &Resolved,
        kind: rwi_core::window_local::WindowLocalKind,
    ) -> Result<rwi_core::window_local::WindowLocalNativeFacts> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let window = self.current()?;
        if reference.scope.window != window.window || reference.scope.pid != window.pid {
            return Err(fault(
                "input_target_mismatch",
                "Reference belongs to another native window.",
            ));
        }
        uia::actions::select_window_local_preflight(
            hwnd(&window.window)?,
            window.pid,
            &window,
            reference,
            kind,
            self.semantic_mutation_available(),
        )
    }

    pub(super) fn select_window_local_impl(
        &mut self,
        expected: &Binding,
        reference: &Resolved,
        kind: rwi_core::window_local::WindowLocalKind,
        plan: rwi_core::window_local::WindowLocalWritePlan,
    ) -> Result<rwi_core::window_local::WindowLocalReadback> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let pre_window = self.current()?;
        let deadline = self.require_semantic_grant(&pre_window)?;
        desktop::integrity::require_uipi_compatible(pre_window.pid)?;
        desktop::activity::ensure_window_responsive_within(
            hwnd(&pre_window.window)?,
            &pre_window.window,
            Some(deadline),
        )?;
        let now = self.window_local_revalidate_impl(reference)?;
        let same_window_context = now.binding.as_ref().is_some_and(|b| {
            b.scope == expected.scope
                && b.focus_window == expected.focus_window
                && b.layout == expected.layout
                && b.native_epoch == expected.native_epoch
                && b.mutation_context == expected.mutation_context
        });
        if !same_window_context || !now.mutation_ready || now.blocked != Some(false) {
            return Err(fault(
                "stale_reference",
                "Fresh native window-local revalidation failed; no SetFocus called.",
            ));
        }
        let window = self.current()?;
        crate::window_ready_policy::check_semantic_window_enabled(&window.window, window.enabled)?;
        let auth = self.semantic_mutation_available();
        uia::actions::select_window_local_execute(
            hwnd(&window.window)?,
            window.pid,
            &window,
            reference,
            kind,
            plan,
            auth,
            &mut self.input_counters,
        )
    }
}
