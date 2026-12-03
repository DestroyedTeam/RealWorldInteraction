mod attachment;
mod capabilities;
mod drag_between;
mod foreground_ops;
mod observation;
mod selection;
mod semantic;
mod service_policy;
mod visual;
use crate::{
    InputGrant, WindowRecord, capture, check_relation,
    desktop::{self, DpiScope, hwnd},
    input, input_plan, uia,
};
use rwi_core::{
    Backend, Binding, Identity, Intent, MutationContext, Oracle, Predicate, Resolved, Result,
    Scene, Scope, WindowSelection, digest, fault, grounding_matches, operation::checkpoint,
};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct NativeWindows {
    desktop_policy: Option<service_policy::DesktopPolicy>,
    fixed_attachment: bool,
    identity: Identity,
    selected: Option<WindowRecord>,
    catalog: Vec<WindowRecord>,
    catalog_at: Option<Instant>,
    catalog_id: String,
    catalog_header: Value,
    catalog_complete: bool,
    root_runtime: Option<Vec<i32>>,
    foreground_anchor: Option<crate::foreground::Anchor>,
    diagnostics: Value,
    input_grant: Option<InputGrant>,
    grant_deadline: Option<Instant>,
    input_counters: input::Counters,
    lifecycle_grant: Option<rwi_core::lifecycle::LifecycleGrant>,
    lifecycle_deadline: Option<Instant>,
    allocated_root: Option<WindowRecord>,
    agent_input: Option<Arc<crate::agent_binding::AgentInputAuthority>>,
    selected_catalog_id: String,
    revalidation_timings: crate::revalidation::Timings,
    live: Option<crate::live::Session>,
}
impl NativeWindows {
    /// Caller MUST allocate this execution desktop. No focus/input/capture here.
    pub fn new() -> Result<Self> {
        Self::new_with_grant(None)
    }
    pub fn new_with_grant(input_grant: Option<InputGrant>) -> Result<Self> {
        Self::new_with_grants(input_grant, None)
    }
    pub fn new_with_grants(
        input_grant: Option<InputGrant>,
        lifecycle_grant: Option<rwi_core::lifecycle::LifecycleGrant>,
    ) -> Result<Self> {
        let identity = desktop::identity()?;
        let grant_deadline = input_grant.as_ref().map(|g| {
            Instant::now()
                + Duration::from_millis(
                    g.expires_unix_ms
                        .saturating_sub(input::now_ms())
                        .min(3_600_000),
                )
        });
        let allocated_root = if let Some(grant) = &input_grant {
            grant.validate(&identity, input::now_ms())?;
            let root = desktop::record(hwnd(&grant.root.window)?, 0)?;
            if root.key().as_ref() != Some(&grant.root) {
                return Err(fault(
                    "input_grant_window_mismatch",
                    "Allocated root HWND/PID/process creation no longer exists; do not select a replacement by title.",
                ));
            }
            Some(root)
        } else {
            None
        };
        if let Some(g) = &lifecycle_grant {
            g.validate(&identity, input::now_ms())?;
        }
        let lifecycle_deadline = lifecycle_grant.as_ref().map(|g| {
            Instant::now()
                + Duration::from_millis(
                    g.expires_unix_ms
                        .saturating_sub(input::now_ms())
                        .min(3_600_000),
                )
        });
        Ok(Self {
            desktop_policy: None,
            fixed_attachment: false,
            identity,
            selected: None,
            catalog: vec![],
            catalog_at: None,
            catalog_id: String::new(),
            catalog_header: Value::Null,
            catalog_complete: false,
            root_runtime: None,
            foreground_anchor: None,
            diagnostics: Value::Null,
            input_grant,
            grant_deadline,
            input_counters: input::Counters::default(),
            lifecycle_grant,
            lifecycle_deadline,
            allocated_root,
            agent_input: None,
            selected_catalog_id: String::new(),
            revalidation_timings: crate::revalidation::Timings::default(),
            live: None,
        })
    }
    /// Private native-agent route configuration; it cannot replace InputGrant.root.
    /// Initial UIA root pinning waits for an explicit guarded initial root bind.
    pub fn configure_agent_input_scope(
        &mut self,
        session: crate::agent_contract::SessionBinding,
        root_native_epoch: Option<String>,
        dispatch_check: Arc<dyn Fn() -> Result<()> + Send + Sync>,
    ) -> Result<()> {
        if self.agent_input.is_some() || session.native != self.identity {
            return Err(fault(
                "agent_input_configuration_mismatch",
                "Agent native input authority is immutable and must match this backend's native session.",
            ));
        }
        let root = self.allocated_root.clone().ok_or_else(|| {
            fault(
                "agent_input_root_missing",
                "No original native input grant/root was constructed.",
            )
        })?;
        if root_native_epoch
            .as_ref()
            .is_none_or(|epoch| root.native_epoch.as_ref() != Some(epoch))
        {
            return Err(fault(
                "agent_input_root_epoch_changed",
                "Allocated root native epoch differs from the committed activation proof.",
            ));
        }
        self.agent_input = Some(Arc::new(crate::agent_binding::AgentInputAuthority::new(
            session,
            root,
            dispatch_check,
        )?));
        Ok(())
    }
    /// Read-only native/UIA facts for the exact selected window. A title/document
    /// precondition is not a filesystem path proof and is not returned as one.
    pub fn fresh_agent_selected_proof(
        &mut self,
        expected: &Binding,
        target: &Resolved,
    ) -> Result<crate::agent_contract::SelectedInputProof> {
        let authority = self.agent_input.clone().ok_or_else(|| {
            fault(
                "agent_input_scope_unconfigured",
                "Native agent input requires its configured immutable scope.",
            )
        })?;
        authority.verify_root_runtime()?;
        let scene = self.revalidate(target)?;
        if !grounding_matches(expected, &scene, target)
            || !scene.mutation_ready
            || scene.blocked != Some(false)
        {
            return Err(fault(
                "agent_selected_input_stale",
                "Fresh native/UIA scene no longer matches this exact grounded input target.",
            ));
        }
        let selected = self.current()?;
        let selection = authority.retain_selection(&selected)?;
        let native = selection.proof(
            self.root_runtime.clone().ok_or_else(|| {
                fault(
                    "agent_selected_uia_unknown",
                    "No fresh selected UIA root identity.",
                )
            })?,
            self.selected_catalog_id.clone(),
        )?;
        let proof = crate::agent_contract::SelectedInputProof {
            native,
            binding: scene.binding.ok_or_else(|| {
                fault(
                    "agent_selected_binding_unknown",
                    "No fresh native scene binding.",
                )
            })?,
            target: target.scope.clone(),
            observed_unix_ms: input::now_ms(),
        };
        proof.require_target(expected, target)?;
        Ok(proof)
    }
    fn check_identity(&self) -> Result<()> {
        if desktop::identity()? != self.identity {
            return Err(fault(
                "session_mismatch",
                "Native logon/desktop identity changed; open a new explicitly allocated connection.",
            ));
        }
        if let Some(grant) = &self.input_grant {
            grant.validate(&self.identity, input::now_ms())?;
        }
        if self.grant_deadline.is_some_and(|d| Instant::now() >= d) {
            return Err(fault(
                "input_grant_expired",
                "Allocated monotonic deadline passed; a clock rollback never extends the input slot.",
            ));
        }
        Ok(())
    }
    fn lifecycle_active(&self) -> bool {
        self.lifecycle_grant
            .as_ref()
            .is_some_and(|g| g.validate(&self.identity, input::now_ms()).is_ok())
            && self.lifecycle_deadline.is_some_and(|d| Instant::now() < d)
    }
    fn check_discovery_identity(&self) -> Result<()> {
        if desktop::identity()? != self.identity {
            return Err(fault(
                "session_mismatch",
                "Native discovery crossed sessions.",
            ));
        }
        // A service principal's desktop observation authority is independent
        // of the last selected window's narrower/expiring input grant.
        if self.desktop_policy.is_some() || self.lifecycle_active() {
            Ok(())
        } else {
            self.check_identity()
        }
    }
    fn discovery_allows(&self, w: &WindowRecord) -> bool {
        if self.desktop_policy.is_some() {
            return true;
        }
        let matches = |key: &rwi_core::lifecycle::WindowIdentity| {
            w.window == key.window
                && w.pid == key.pid
                && w.process_created == Some(key.process_created)
                && w.native_epoch.as_ref() == Some(&key.native_epoch)
        };
        self.input_grant.as_ref().is_none_or(|g| {
            (g.validate(&self.identity, input::now_ms()).is_ok()
                && self.grant_deadline.is_some_and(|d| Instant::now() < d)
                && g.allows(w))
                || (self.lifecycle_active()
                    && self.lifecycle_grant.as_ref().is_some_and(|l| {
                        l.activations.iter().any(|p| matches(&p.window))
                            || l.launches
                                .iter()
                                .any(|p| p.allowed_existing_windows.iter().any(matches))
                    }))
        })
    }
    fn selected(&self) -> Result<WindowRecord> {
        self.selected.clone().ok_or_else(||fault("window_selection_required","Discover windows, then bind one exact native_epoch/PID/HWND. No default foreground window is chosen."))
    }
    fn current(&self) -> Result<WindowRecord> {
        let old = self.selected()?;
        let now = desktop::record(hwnd(&old.window)?, 0)?;
        if old.native_epoch.is_none() || old.native_epoch != now.native_epoch || old.pid != now.pid
        {
            return Err(fault(
                "window_epoch_changed",
                "Selected process/window no longer matches. Do not bind by title.",
            ));
        }
        Ok(now)
    }
}
impl Backend for NativeWindows {
    fn capture_visual(
        &mut self,
        options: rwi_core::VisualOptions,
    ) -> Result<rwi_core::VisualCapture> {
        self.visual_capture(options)
    }
    fn runtime_status(&self) -> Value {
        json!({"source":"device_native_runtime","sampled_unix_ms":input::now_ms(),"pointer_feedback":crate::pointer_feedback::status()})
    }
    fn input_dispatch_count(&self) -> Option<u64> {
        Some(self.input_counters.total_dispatches())
    }
    fn identity(&self) -> Identity {
        self.identity.clone()
    }
    fn capabilities(&self) -> Value {
        self.capabilities_impl()
    }
    fn feedback(&mut self, visible: bool, point: Option<[f64; 2]>) -> Result<Value> {
        self.check_discovery_identity()?;
        crate::pointer_feedback::set_feedback(visible, point)
    }
    fn popups(&mut self, scope: &Scope) -> Result<Vec<rwi_core::Popup>> {
        self.check_discovery_identity()?;
        let _dpi = DpiScope::enter()?;
        desktop::activity::popups_for_scope(scope)
    }
    fn lifecycle_grant(&self) -> Result<rwi_core::lifecycle::LifecycleGrant> {
        if desktop::identity()? != self.identity {
            return Err(fault(
                "session_mismatch",
                "Lifecycle receipt/operation belongs to another native session.",
            ));
        }
        self.lifecycle_grant.clone().ok_or_else(||fault("capability_unavailable", "Provide --windows-lifecycle-grant for exact launch/activation scope; input grant is separate."))
    }
    fn lifecycle_deadline(&self) -> Result<Instant> {
        let g = self.lifecycle_grant()?;
        g.validate(&self.identity, input::now_ms())?;
        self.lifecycle_deadline
            .filter(|d| Instant::now() < *d)
            .ok_or_else(|| {
                fault(
                    "lifecycle_grant_expired",
                    "Monotonic owner deadline passed; obtain new authorization.",
                )
            })
    }
    fn lifecycle_driver(&mut self) -> Result<Box<dyn rwi_core::lifecycle::LifecycleDriver>> {
        self.lifecycle_deadline()?;
        Ok(Box::new(crate::WindowsLifecycleDriver::new()?))
    }
    fn validate_activation(&self, window: &rwi_core::lifecycle::WindowIdentity) -> Result<()> {
        self.lifecycle_deadline()?;
        if self
            .catalog_at
            .is_none_or(|t| t.elapsed() > Duration::from_secs(30))
            || !self.catalog.iter().any(|w| {
                w.window == window.window
                    && w.pid == window.pid
                    && w.process_created == Some(window.process_created)
                    && w.native_epoch.as_ref() == Some(&window.native_epoch)
            })
        {
            return Err(fault(
                "stale_activation_window",
                "Discover the exact native HWND/PID/birth/epoch within 10 seconds; read-only binding does not activate it.",
            ));
        }
        Ok(())
    }
    fn discover(&mut self) -> Result<Value> {
        self.discover_with(&rwi_core::DiscoveryQuery::default())
    }
    fn discover_with(&mut self, query: &rwi_core::DiscoveryQuery) -> Result<Value> {
        query.validate()?;
        self.check_discovery_identity()?;
        if let Some(cursor) = &query.cursor {
            let (id, offset) = cursor.split_once('/').ok_or_else(|| {
                fault(
                    "invalid_catalog_cursor",
                    "Use the returned opaque next_cursor.",
                )
            })?;
            if id != self.catalog_id
                || self
                    .catalog_at
                    .is_none_or(|t| t.elapsed() > Duration::from_secs(30))
            {
                return Err(fault(
                    "catalog_expired",
                    "Repeat discovery with an exact pid/title filter; do not manually traverse unrelated windows.",
                ));
            }
            let offset = offset
                .parse()
                .map_err(|_| fault("invalid_catalog_cursor", "Use the returned cursor."))?;
            return crate::catalog_page(
                self.catalog_header.clone(),
                &self.catalog,
                &self.catalog_id,
                offset,
                self.catalog_complete,
            );
        }
        let _dpi = DpiScope::enter()?;
        let (windows, complete) = desktop::windows()?;
        let native_count = windows.len();
        let displays = desktop::displays()?;
        self.check_discovery_identity()?;
        let foreground = if self.desktop_policy.is_some() {
            match desktop::foreground_identity() {
                Ok(identity) => json!({"status":"known","identity":identity}),
                Err(error) => json!({"status":"unavailable","identity":null,"error":error}),
            }
        } else {
            json!({"status":"outside_legacy_discovery_scope"})
        };
        let title = query.title_contains.as_ref().map(|s| s.to_lowercase());
        self.catalog = windows
            .into_iter()
            .filter(|w| {
                query.pid.is_none_or(|p| p == w.pid)
                    && title
                        .as_ref()
                        .is_none_or(|s| w.title.to_lowercase().contains(s))
                    && self.discovery_allows(w)
            })
            .collect();
        self.catalog_at = Some(Instant::now());
        self.catalog_complete = complete;
        self.catalog_id = digest(
            format!(
                "{:?}:{}:{}",
                SystemTime::now(),
                self.identity.key(),
                self.catalog.len()
            )
            .as_bytes(),
        );
        self.catalog_header = json!({"identity":self.identity,"foreground":foreground,"captured_unix_ms":input::now_ms(),"activated":false,"input_sent":false,"enumeration_complete":complete,"native_windows_enumerated":native_count,"catalog_ttl_ms":30000,"displays":displays,"selected":self.selected,"filter":query,"input_grant_scoped":self.desktop_policy.is_none() && self.input_grant.is_some(),"native_api":"EnumWindows, GetWindow(GW_OWNER), process creation FILETIME, DWM, PMv2","coverage_note":"complete is true only if this response includes every matching native window and enumeration completed; pagination/partial is not absence. Prefer pid/title filtering."});
        crate::catalog_page(
            self.catalog_header.clone(),
            &self.catalog,
            &self.catalog_id,
            0,
            complete,
        )
    }
    fn bind_window(&mut self, selection: &WindowSelection) -> Result<Value> {
        self.bind_selected(selection)
    }
    fn attach_window(&mut self, selection: &WindowSelection) -> Result<rwi_core::WindowAttachment> {
        self.attach_window_impl(selection)
    }
    fn live(
        &mut self,
        action: rwi_core::LiveAction,
        options: Option<rwi_core::LiveOptions>,
    ) -> Result<Value> {
        self.live_impl(action, options)
    }
    fn live_view(&mut self, update: rwi_core::LiveViewUpdate) -> Result<Value> {
        self.live_view_impl(update)
    }
    fn live_controller(&self) -> Result<Arc<dyn rwi_core::LiveController>> {
        self.live_controller_impl()
    }
    fn observe(&mut self) -> Result<Scene> {
        self.scene(true, None, crate::revalidation::Scope::FullTree, None)
    }
    fn local_pixel_anchor(&self) -> bool {
        true
    }
    fn observe_region(&mut self, region: [u32; 4]) -> Result<Scene> {
        self.scene(
            true,
            Some(region),
            crate::revalidation::Scope::FullTree,
            None,
        )
    }
    fn revalidate(&mut self, r: &Resolved) -> Result<Scene> {
        let scope = crate::revalidation::Scope::for_reference(
            self.desktop_policy.is_some(),
            r.scope.element.is_some(),
        );
        let started = Instant::now();
        let result = self.scene(
            !r.placement_only && r.scope.element.is_none(),
            r.source_region,
            scope,
            Some(r),
        );
        self.revalidation_timings
            .record(scope, started.elapsed(), result.is_ok());
        result
    }
    fn focus_window(
        &mut self,
        reference: &Resolved,
        expected: &rwi_core::ForegroundState,
    ) -> Result<Value> {
        self.focus_window_impl(reference, expected)
    }
    fn hotkey(&mut self, key: &str, expected: &rwi_core::ForegroundState) -> Result<Value> {
        let r = self.hotkey_impl(key, expected);
        crate::live::hud::tap_hotkey(&expected.window, expected.pid, key, r)
    }
    fn move_window(
        &mut self,
        reference: &Resolved,
        display: &rwi_core::DisplayTarget,
    ) -> Result<Value> {
        self.move_window_impl(reference, display)
    }
    fn focus_element_preflight(
        &mut self,
        reference: &Resolved,
    ) -> Result<rwi_core::semantic_focus::FocusNativeFacts> {
        self.focus_element_preflight_impl(reference)
    }
    fn focus_element(
        &mut self,
        expected: &Binding,
        reference: &Resolved,
        plan: rwi_core::semantic_focus::FocusWritePlan,
    ) -> Result<rwi_core::semantic_focus::FocusReadback> {
        self.focus_element_impl(expected, reference, plan)
    }
    fn set_text_preflight(
        &mut self,
        reference: &Resolved,
    ) -> Result<rwi_core::set_text::SetTextNativeFacts> {
        self.set_text_preflight_impl(reference)
    }
    fn set_text(
        &mut self,
        expected: &Binding,
        reference: &Resolved,
        text: &str,
    ) -> Result<rwi_core::set_text::SetTextReadback> {
        let r = self.set_text_impl(expected, reference, text);
        crate::live::hud::tap_set_text(reference, text, r)
    }
    fn window_local_revalidate(&mut self, reference: &Resolved) -> Result<Scene> {
        self.window_local_revalidate_impl(reference)
    }
    fn select_window_local_preflight(
        &mut self,
        reference: &Resolved,
        kind: rwi_core::window_local::WindowLocalKind,
    ) -> Result<rwi_core::window_local::WindowLocalNativeFacts> {
        self.select_window_local_preflight_impl(reference, kind)
    }
    fn select_window_local(
        &mut self,
        expected: &Binding,
        reference: &Resolved,
        kind: rwi_core::window_local::WindowLocalKind,
        plan: rwi_core::window_local::WindowLocalWritePlan,
    ) -> Result<rwi_core::window_local::WindowLocalReadback> {
        self.select_window_local_impl(expected, reference, kind, plan)
    }
    fn drag_surface(
        &mut self,
        endpoint: &rwi_core::drag_between::Endpoint,
        initial: bool,
    ) -> Result<rwi_core::drag_between::Surface> {
        self.drag_surface_impl(endpoint, initial)
    }
    fn drag_between(
        &mut self,
        pair: &rwi_core::drag_between::Pair,
        destination: &mut dyn Backend,
    ) -> Result<Option<bool>> {
        self.drag_between_impl(pair, destination)
    }
    fn act(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
        value: Option<&str>,
    ) -> Result<Option<bool>> {
        if let Some(action) = target.native_action.as_deref()
            && matches!(intent, Intent::Click)
        {
            let r = self.dispatch_native_action(expected, target, action);
            return crate::live::hud::tap_act(
                &target.scope.window,
                target.scope.pid,
                target,
                intent,
                value,
                r,
            );
        }
        if self.agent_input.is_some() {
            self.fresh_agent_selected_proof(expected, target)?;
        }
        let grant = self.input_grant.clone().ok_or_else(|| fault("input_not_enabled", "Use a fresh allocated --windows-input-grant with --allow-input; default is read-only."))?;
        let plan = input_plan::plan_with_policy(intent, value, self.desktop_policy.is_some())?;
        let _dpi = DpiScope::enter()?;
        let now = self.revalidate(target)?;
        if !grounding_matches(expected, &now, target)
            || !now.mutation_ready
            || now.blocked != Some(false)
        {
            return Err(fault(
                "stale_reference",
                "Immediate native input binding/visibility recheck failed; no input.",
            ));
        }
        if self.desktop_policy.is_some()
            && matches!(intent, Intent::Text)
            && !self.diagnostics["uia"]["walk"]["details"]
                .as_array()
                .is_some_and(|rows| {
                    rows.iter().any(|r| {
                        r["element_id"].as_str() == target.scope.element.as_deref()
                            && r["value_revision"].is_string()
                    })
                })
        {
            return Err(fault(
                "text_value_precondition_unavailable",
                "The exact editable element needs a bounded native value revision; unrelated document trees are not required.",
            ));
        }
        let window = self.current()?;
        if target.scope.window != window.window || target.scope.pid != window.pid {
            return Err(fault(
                "input_target_mismatch",
                "Reference belongs to another native window.",
            ));
        }
        let deadline = self.grant_deadline.ok_or_else(|| {
            fault(
                "input_grant_expired",
                "Monotonic input grant deadline is missing; obtain a fresh input grant.",
            )
        })?;
        let res = input::dispatch(
            &grant,
            deadline,
            &self.identity,
            &window,
            self.foreground_anchor.as_ref(),
            target,
            expected.mutation_context.as_ref(),
            &plan,
            &mut self.input_counters,
            self.agent_input.as_deref(),
        );
        crate::live::hud::tap_act(&window.window, window.pid, target, intent, value, res)
    }
    fn inspect(&mut self, scope: &Scope, predicate: &Predicate, expected: &str) -> Result<Oracle> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let current = self.current()?;
        if current.window != scope.window || current.pid != scope.pid {
            return Err(fault(
                "verification_scope_mismatch",
                "Native oracle must match selected HWND/PID.",
            ));
        }
        let w = hwnd(&current.window)?;
        let epoch = current.native_epoch.as_deref().ok_or_else(|| {
            fault(
                "window_epoch_unknown",
                "Selected window native epoch is unavailable.",
            )
        })?;
        let matched = match predicate {
            Predicate::WindowTitle => {
                if current.title_truncated {
                    return Err(fault(
                        "native_title_truncated",
                        "Window title exceeds the metadata bound; do not verify a truncated prefix.",
                    ));
                }
                current.title == expected
            }
            Predicate::FocusedWindow => current.foreground && expected == current.window,
            Predicate::Modal => {
                let walk = uia::walk(w, current.pid, epoch)?;
                walk.modal
                    .map(|m| m.to_string() == expected)
                    .ok_or_else(|| {
                        fault(
                            "modal_state_unknown",
                            "UIA WindowPattern did not attest modality.",
                        )
                    })?
            }
            Predicate::ElementValue => uia::value_matches(
                w,
                current.pid,
                epoch,
                scope.element.as_deref().ok_or_else(|| {
                    fault("element_required", "Use exact observed UIA runtime ID.")
                })?,
                expected,
            )?,
        };
        self.check_identity()?;
        Ok(Oracle {
            identity: self.identity.clone(),
            scope: scope.clone(),
            assurance: "native-attested".into(),
            matched,
            source: "independent Win32/UIA read; no input acknowledgement or screenshot echo"
                .into(),
        })
    }
}
