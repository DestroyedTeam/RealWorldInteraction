//! Single native-window Backend implementation; policy bodies unchanged.
use super::*;

impl NativeMac {
    /// Shared shape for pinned windows and desktop-owned exact selections. This
    /// advertises an attempted route, never bypassing native per-operation guards.
    pub(crate) fn pointer_click_capabilities(
        input_enabled: bool,
        semantic_only: bool,
    ) -> serde_json::Value {
        serde_json::json!({
            "implemented":true,
            "default_delivery":"background_window",
            "background_skylight_experimental":crate::background::skylight::click_capabilities(input_enabled, semantic_only),
            "background_skylight_appkit_experimental":crate::background::skylight::appkit_click_capabilities(input_enabled, semantic_only),
            "background_public_appkit_experimental":crate::background::skylight::public_appkit_click_capabilities(input_enabled, semantic_only),
            "background_public_appkit_zero_number_experimental":crate::background::skylight::public_appkit_zero_number_click_capabilities(input_enabled, semantic_only),
            "foreground_system":crate::native::input::foreground_click::capabilities(input_enabled, semantic_only),
        })
    }
}

impl Backend for NativeMac {
    fn take_keyboard_dispatch(&mut self) -> Option<rwi_core::post_evidence::KeyboardDispatch> {
        self.keyboard_dispatch.take()
    }
    fn take_pointer_dispatch(&mut self) -> Option<rwi_core::pointer_dispatch::PointerDispatch> {
        self.pointer_dispatch.take()
    }
    fn take_text_effect(&mut self) -> Option<rwi_core::text_effect::TextEffect> {
        self.text_effect.take()
    }
    fn drag_between(
        &mut self,
        pair: &rwi_core::drag_between::Pair,
        destination: &mut dyn Backend,
    ) -> Result<Option<bool>> {
        self.dispatch_drag_between(pair, destination)
    }
    fn drag_surface(
        &mut self,
        endpoint: &rwi_core::drag_between::Endpoint,
        initial: bool,
    ) -> Result<rwi_core::drag_between::Surface> {
        self.paired_drag_surface(endpoint, initial)
    }
    fn local_pixel_anchor(&self) -> bool {
        !self.semantic_only
    }
    fn input_dispatch_count(&self) -> Option<u64> {
        Some(self.dispatches.load(std::sync::atomic::Ordering::Acquire))
    }
    fn identity(&self) -> Identity {
        self.identity.clone()
    }
    fn capabilities(&self) -> serde_json::Value {
        let mut caps = crate::desktop::native_capabilities(
            self.allow_input,
            crate::session::permissions(),
            crate::session::current_facts()
                .ok()
                .and_then(|f| f.console_seat),
        );
        match activation::foreground_state() {
            Ok(f) => {
                caps["current_foreground"] =
                    serde_json::to_value(f).unwrap_or(serde_json::Value::Null);
            }
            Err(error) => {
                caps["current_foreground"] = serde_json::Value::Null;
                caps["foreground_diagnostics"] = occlusion::foreground_failure_diagnostics(&error);
            }
        }
        let last_obs = self
            .last_observation
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default();
        if let Some(modals) = last_obs
            .get("desktop_system_modals")
            .filter(|v| v.as_array().is_some_and(|rows| !rows.is_empty()))
        {
            caps["desktop_system_modals"] = modals.clone();
        }
        caps["observation_consistency"] = last_obs;
        caps["target_scope"] = serde_json::json!(
            "pinned PID + CGWindowID + process start; no implicit foreground requirement"
        );
        caps["pointer_click"] =
            Self::pointer_click_capabilities(self.allow_input, self.semantic_only);
        caps["window_selected"] = serde_json::json!(true);
        caps["set_text"]["available"] = serde_json::json!(
            self.allow_input && !self.semantic_only && unsafe { ffi::AXIsProcessTrusted() } != 0
        );
        caps["focus_element"]["available"] = serde_json::json!(
            self.allow_input && !self.semantic_only && unsafe { ffi::AXIsProcessTrusted() } != 0
        );

        caps["select_window_local"]["available"] = serde_json::json!(
            self.allow_input && !self.semantic_only && unsafe { ffi::AXIsProcessTrusted() } != 0
        );
        caps["window_geometry"]["available"] = serde_json::json!(
            self.allow_input && !self.semantic_only && unsafe { ffi::AXIsProcessTrusted() } != 0
        );
        // The legacy pinned constructor does not gain dynamic catalog operations.
        caps["window_discovery"]["implemented"] = serde_json::json!(false);
        caps["pointer_feedback"] = crate::overlay::status_json();
        caps["control_channels"] = serde_json::json!({
            "native_semantic": {
                "channel": "macos_accessibility_ax",
                "available": self.allow_input && !self.semantic_only && unsafe { ffi::AXIsProcessTrusted() } != 0,
                "foreground_required": false,
                "capabilities": ["ax_press", "ax_set_value", "ax_menu_pick", "ax_focus"]
            },
            "synthetic_input": {
                "channel": "macos_cgevent_post_to_pid_and_hid",
                "available": self.allow_input && !self.semantic_only && unsafe { ffi::CGPreflightPostEventAccess() },
                "background_window_scoped": true,
                "foreground_system_available": true
            }
        });
        caps["user_input_recent_seconds"] = match crate::activity::seconds_since_user_input() {
            Some(seconds) => serde_json::json!(seconds),
            None => serde_json::Value::Null,
        };
        caps
    }
    fn capture_visual(&mut self, options: VisualOptions) -> Result<VisualCapture> {
        self.visual_capture(options)
    }
    fn observe(&mut self) -> Result<Scene> {
        self.observe_scoped(None)
    }
    fn observe_root_element(&mut self, root_element: &str) -> Result<Scene> {
        self.observe_scoped(Some(root_element))
    }
    fn revalidate(&mut self, reference: &Resolved) -> Result<Scene> {
        if reference.source_region.is_some() {
            return Err(fault(
                "capability_unavailable",
                "Native source-region capture/revalidation is not implemented on macOS; no full-window substitution.",
            ));
        }
        if reference.scope.element.is_none() {
            return self.observe();
        }
        Ok(self.metadata_scene(
            self.metadata_for(Some(reference))?,
            [0, 0],
            Vec::new(),
            None,
        ))
    }

    fn feedback(&mut self, visible: bool, point: Option<[f64; 2]>) -> Result<serde_json::Value> {
        if visible {
            let point = match point {
                Some(point) => point,
                None => crate::overlay::last_point().ok_or_else(|| {
                    fault(
                        "invalid_arguments",
                        "Provide point on the first visible request.",
                    )
                })?,
            };
            if point.iter().any(|v| !v.is_finite()) {
                return Err(fault("invalid_arguments", "Point must be finite."));
            }
            crate::overlay::show_persistent(point);
        } else {
            crate::overlay::hide();
        }
        Ok(crate::overlay::status_json())
    }
    fn popups(&mut self, _scope: &rwi_core::Scope) -> Result<Vec<rwi_core::Popup>> {
        Ok(crate::native::popups_for_pid(self.pid))
    }
    fn set_text_preflight(
        &mut self,
        r: &Resolved,
    ) -> Result<rwi_core::set_text::SetTextNativeFacts> {
        self.set_text_preflight_native(r)
    }
    fn set_text(
        &mut self,
        expected: &Binding,
        r: &Resolved,
        text: &str,
    ) -> Result<rwi_core::set_text::SetTextReadback> {
        let result = self.dispatch_set_text(expected, r, text);
        if result.is_ok() {
            rwi_pointer::live_hud::record_pointer(
                &self.window_name(),
                self.pid,
                rwi_pointer::live_hud::PointerKind::Semantic,
                r.point,
            );
            let hint = r
                .scope
                .element
                .as_deref()
                .and_then(|id| self.objects.lock().ok().and_then(|o| o.attributes_for(id)));
            rwi_pointer::live_hud::record_keyboard(
                &self.window_name(),
                self.pid,
                vec!["SET".into()],
                Some(text),
                hint.as_deref().or(r.scope.element.as_deref()),
            );
        }
        result
    }
    fn focus_element_preflight(
        &mut self,
        r: &Resolved,
    ) -> Result<rwi_core::semantic_focus::FocusNativeFacts> {
        self.semantic_focus_preflight(r)
    }
    fn focus_element(
        &mut self,
        expected: &Binding,
        r: &Resolved,
        plan: rwi_core::semantic_focus::FocusWritePlan,
    ) -> Result<rwi_core::semantic_focus::FocusReadback> {
        self.dispatch_semantic_focus(expected, r, plan)
    }
    fn window_local_revalidate(&mut self, r: &Resolved) -> Result<Scene> {
        self.window_local_revalidate_scene(r)
    }
    fn select_window_local_preflight(
        &mut self,
        r: &Resolved,
        kind: rwi_core::window_local::WindowLocalKind,
    ) -> Result<rwi_core::window_local::WindowLocalNativeFacts> {
        self.window_local_preflight(r, kind)
    }
    fn select_window_local(
        &mut self,
        expected: &Binding,
        r: &Resolved,
        kind: rwi_core::window_local::WindowLocalKind,
        plan: rwi_core::window_local::WindowLocalWritePlan,
    ) -> Result<rwi_core::window_local::WindowLocalReadback> {
        self.dispatch_window_local(expected, r, kind, plan)
    }
    fn focus_window(
        &mut self,
        r: &Resolved,
        f: &rwi_core::ForegroundState,
    ) -> Result<serde_json::Value> {
        self.focus_exact_window(r, f)
    }
    fn move_window(
        &mut self,
        reference: &Resolved,
        display: &rwi_core::DisplayTarget,
    ) -> Result<serde_json::Value> {
        if reference.scope.pid != self.pid || reference.scope.window != self.window_name() {
            return Err(fault(
                "target_mismatch",
                "Reference belongs to another native window; observe this exact one.",
            ));
        }
        let target = crate::native::displays()?
            .into_iter()
            .find(|candidate| {
                display.matches(candidate.built_in, candidate.id, candidate.uuid.as_deref())
            })
            .ok_or_else(|| {
                fault(
                    "display_not_found",
                    "No active display matches the requested target; nothing was moved.",
                )
            })?;
        let requested_origin = self.place_window_on(&target)?;
        Ok(serde_json::json!({
            "window": self.window_name(),
            "display": {"id": target.id, "uuid": target.uuid, "built_in": target.built_in},
            "requested_origin": requested_origin,
            "input_sent": false,
            "activated": false,
        }))
    }
    fn resize_window(&mut self, size: rwi_core::WindowSize) -> Result<serde_json::Value> {
        self.resize_window_to(size)
    }
    fn set_window_state(
        &mut self,
        state: rwi_core::WindowStateAction,
    ) -> Result<serde_json::Value> {
        self.apply_window_state(state)
    }
    fn act(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
        value: Option<&str>,
    ) -> Result<Option<bool>> {
        let result = self.dispatch_input(expected, target, intent, value);
        if result.is_ok() {
            // Purely visual feedback for the user; never input and never the
            // real cursor. Failure to draw is not an input failure.
            crate::overlay::show_at(target.point);
            let hint = target
                .scope
                .element
                .as_deref()
                .and_then(|id| self.objects.lock().ok().and_then(|o| o.attributes_for(id)));
            crate::live::hud_render::record_intent(
                &self.window_name(),
                self.pid,
                target,
                intent,
                value,
                hint.as_deref(),
            );
        }
        result
    }
    fn inspect(&mut self, scope: &Scope, predicate: &Predicate, expected: &str) -> Result<Oracle> {
        if scope.pid != self.pid || scope.window != self.window_name() {
            return Err(fault(
                "verification_scope_mismatch",
                "Oracle is pinned to another window/PID.",
            ));
        }
        let meta = self.metadata()?;
        let matched = match predicate {
            Predicate::WindowTitle => meta.title == expected,
            Predicate::FocusedWindow => focused_window::matched(self, &meta, expected)?,
            Predicate::ElementValue => {
                let id = scope
                    .element
                    .as_ref()
                    .ok_or_else(|| fault("element_required", "Select an observed element."))?;
                let el = meta
                    .elements
                    .iter()
                    .find(|e| &e.element.id == id)
                    .ok_or_else(|| {
                        fault(
                            "element_changed",
                            "Exact element is absent; same value elsewhere is not success.",
                        )
                    })?;
                verify_value(el, expected)?
            }
            Predicate::Modal => match meta.modal {
                Some(true) => meta.title == expected,
                Some(false) => expected == "none",
                None => {
                    return Err(fault(
                        "modal_state_unknown",
                        "Native AXModal is unavailable; do not infer success from absence.",
                    ));
                }
            },
        };
        Ok(Oracle {
            identity: meta.identity,
            scope: scope.clone(),
            assurance: "native-attested".into(),
            matched,
            source: if matches!(predicate, Predicate::FocusedWindow) {
                "application AXFocusedWindow; exact selected AX object/context; not OS global foreground"
            } else {
                "independent-AX-readback; no screenshot/input receipt inference"
            }
            .into(),
        })
    }
}

impl NativeMac {
    fn observe_scoped(&mut self, root_element: Option<&str>) -> Result<Scene> {
        // Never reuse a previous snapshot's coverage/timings for a failed or
        // visual-only read. Exact input revalidation does not touch this report.
        if let Ok(mut saved) = self.last_observation.lock() {
            *saved = serde_json::Value::Null;
        }
        if self.semantic_only {
            let before = self.capture_guard_metadata()?;
            let after = match root_element {
                Some(root_id) => self.metadata_root_element(root_id)?,
                None => self.metadata()?,
            };
            if before.binding != after.binding || before.blocked != after.blocked {
                return Err(fault(
                    "semantic_binding_changed",
                    "The exact focused dialog changed during observation.",
                ));
            }
            if let Ok(mut saved) = self.last_observation.lock() {
                *saved = serde_json::json!({"scope":"last_observe","semantic_only":true,
                    "window_context_stable":true,"pixel_semantic_atomic":false,
                    "controls_source":"post_native_metadata","input_revalidation_required":true,
                    "ax_coverage_before":before.coverage,"ax_coverage_after":after.coverage});
            }
            let mut scene = self.metadata_scene(after, [0, 0], Vec::new(), None);
            scene.pixel_to_desktop = None;
            scene.image_normalization="semantic-only AX dialog; no pixels, visual mapping, or inferred rendering-window identity".into();
            return Ok(scene);
        }
        if !unsafe { ffi::CGPreflightScreenCaptureAccess() } {
            return Err(fault(
                "screen_capture_permission_missing",
                "Screen capture must already be permitted; no permission request is triggered.",
            ));
        }
        let mut settled = None;
        for attempt in 0..3 {
            let result = (|| -> Result<Scene> {
                let phase = Instant::now();
                let before = self.capture_guard_metadata()?;
                let before_ms = phase.elapsed().as_millis() as u64;
                let phase = Instant::now();
                let on_screen_inventory_match = self.visual_window()?.on_screen_inventory_match;
                let (ax_surface, _) = match self.cached_or_probe_ax_surface(before.rect) {
                    Ok(value) => value,
                    Err(_) if !on_screen_inventory_match => (
                        crate::capture::offscreen_policy::AxWindowSurface::Unknown,
                        true,
                    ),
                    Err(error) => return Err(error),
                };
                let policy = crate::capture::offscreen_policy::CaptureTargetPolicy {
                    on_screen_inventory_match,
                    ax_surface,
                };
                crate::capture::offscreen_policy::require_capture_safe(
                    crate::capture::offscreen_policy::CaptureTargetFacts {
                        window: self.window,
                        pid: self.pid,
                        on_screen_inventory_match,
                        sck_is_on_screen: None,
                        ax_surface,
                    },
                )?;
                let capture = self.capturer.capture_for_window(
                    self.pid,
                    self.window,
                    before.rect,
                    before.is_sheet,
                    policy,
                )?;
                let capture_ms = phase.elapsed().as_millis() as u64;
                let phase = Instant::now();
                let after = match root_element {
                    Some(root_id) => self.metadata_root_element(root_id)?,
                    None => self.metadata()?,
                };
                let after_ms = phase.elapsed().as_millis() as u64;
                let semantic_content_changed: Option<bool> = None;
                if let Some(error) = capture_consistency_failure(
                    before.binding != after.binding,
                    before.blocked != after.blocked,
                    semantic_content_changed,
                    [before.elements.len(), after.elements.len()],
                    attempt + 1,
                ) {
                    return Err(error);
                }
                let occlusion = occlusion::inspect_window(self.window, self.pid, after.rect);
                if let Ok(mut saved) = self.last_observation.lock() {
                    let mut consistency = serde_json::json!({"scope":"last_observe","window_context_stable":true,
                        "pixel_semantic_atomic":false,"semantic_content_changed":semantic_content_changed,
                        "controls_source":"post_capture_native_metadata","input_revalidation_required":true,
                        "attempts":attempt+1,"before_elements":null,"after_elements":after.elements.len(),"control_tree_walks":1,
                        "metadata_before_ms":before_ms,"capture_ms":capture_ms,"metadata_after_ms":after_ms,
                        "capture_phases":capture.timings.brief(),
                        "ax_coverage_before":before.coverage,"ax_coverage_after":after.coverage});
                    if let Some(summary) = &occlusion {
                        summary.apply_to(&mut consistency);
                    }
                    *saved = consistency;
                }
                let mut scene = self.metadata_scene(
                    after,
                    capture.size,
                    capture.png,
                    Some(&capture.content_sha),
                );
                scene.atomicity = "native window/context pre/post guarded; pixels precede controls; one post-capture tree, semantic comparison not collected; non-atomic, every input revalidates its original target".into();
                Ok(scene)
            })();
            match result {
                Ok(scene) => return Ok(scene),
                Err(error)
                    if attempt < 2
                        && (error.code == "capture_binding_changed"
                            || ffi::observation_read_can_settle(&error)) =>
                {
                    settled = Some(error);
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                Err(error)
                    if root_element.is_none() && visual::ax_unavailable_for_visual(&error) =>
                {
                    return self.observe_visual_only(&error, attempt + 1);
                }
                Err(error) => return Err(error),
            }
        }
        Err(settled.expect("capture settle attempts exhausted"))
    }
}
