//! Native scene acquisition and pre/post identity checks.
use super::*;

impl NativeWindows {
    pub(super) fn scene(
        &mut self,
        with_capture: bool,
        region: Option<[u32; 4]>,
        semantic_scope: crate::revalidation::Scope,
        target: Option<&Resolved>,
    ) -> Result<Scene> {
        self.check_identity()?;
        let _dpi = DpiScope::enter()?;
        let before = self.current()?;
        let foreground = desktop::input_foreground(&before, self.desktop_policy.is_some())?;
        let displays = desktop::displays()?;
        let raw_rectangle = before
            .dwm_visible_frame
            .or(before.rectangle)
            .ok_or_else(|| {
                fault(
                    "window_geometry_unavailable",
                    "Window bounds unavailable or exceed image budget.",
                )
            })?;
        let target_hwnd = hwnd(&before.window)?;
        let before_maximized = desktop::is_window_maximized(target_hwnd);
        let display_rects: Vec<_> = displays.iter().map(|d| d.physical_rect).collect();
        let (_, rectangle) = crate::capture_policy::resolve_single_monitor_capture_rect(
            raw_rectangle,
            before_maximized,
            &display_rects,
        )
        .ok_or_else(|| {
            fault(
                "capture_spanning_or_offscreen_unavailable",
                "M1 requires the entire window on one physical monitor. No silent clipping or resolution changes.",
            )
        })?;
        let maximized_overhang_clamped = rectangle != raw_rectangle;
        if !before.visible || before.minimized || before.cloaked != Some(false) {
            return Err(fault(
                "window_not_visible",
                "Window hidden, minimized, or cloak state unknown. No restore/focus side effect.",
            ));
        }
        let full_window_rect = rectangle;
        let rectangle = match region {
            Some(r) => crate::scoped_region(full_window_rect, r)?,
            None => full_window_rect,
        };
        let epoch = before.native_epoch.as_deref().ok_or_else(|| {
            fault(
                "window_epoch_unknown",
                "Selected window native epoch is unavailable; discover and bind again.",
            )
        })?;
        let semantic_read = match &semantic_scope {
            crate::revalidation::Scope::FullTree => uia::walk(target_hwnd, before.pid, epoch),
            crate::revalidation::Scope::RootIdentity => uia::root_identity(target_hwnd),
            crate::revalidation::Scope::TargetElement => uia::revalidate_target(
                target_hwnd,
                before.pid,
                epoch,
                target.ok_or_else(|| {
                    fault(
                        "exact_element_required",
                        "Targeted scene requires the original reference.",
                    )
                })?,
            ),
            crate::revalidation::Scope::RootElement(root_id) => {
                uia::walk_scoped(target_hwnd, before.pid, epoch, Some(root_id))
            }
        };
        let (mut elements, modal, uia_details) = match semantic_read {
            Ok(walk) => {
                if self
                    .root_runtime
                    .as_ref()
                    .is_some_and(|r| r != &walk.root_runtime_id)
                {
                    return Err(fault(
                        "uia_root_epoch_changed",
                        "Native UIA root changed; old references are invalid.",
                    ));
                }
                self.root_runtime = Some(walk.root_runtime_id.clone());
                (
                    walk.elements.clone(),
                    walk.modal,
                    json!({"status":"available","read_scope":semantic_scope,"walk":walk}),
                )
            }
            Err(e) if semantic_scope.propagates_semantic_fault(&e.code) => {
                return Err(e);
            }
            Err(e) => (vec![], None, json!({"status":"unavailable","error":e})),
        };
        elements.retain(|e| {
            e.point[0] >= f64::from(rectangle.x)
                && e.point[1] >= f64::from(rectangle.y)
                && e.point[0] < f64::from(rectangle.x) + f64::from(rectangle.width)
                && e.point[1] < f64::from(rectangle.y) + f64::from(rectangle.height)
        });
        let modal_displays = if self.desktop_policy.is_some() {
            displays.as_slice()
        } else {
            &[]
        };
        let (occluding_windows, desktop_system_modals) =
            desktop::modals::collect_occlusion_and_modals(target_hwnd, rectangle, modal_displays)?;
        let window_occluded = !occluding_windows.is_empty();
        let (png, timing, capture_backend, print_window_fallback) = if with_capture {
            let (p, t, backend, fallback) = capture::capture_window(
                target_hwnd,
                before.rectangle,
                before.dwm_visible_frame,
                Some(full_window_rect),
                rectangle,
                window_occluded,
            )?;
            (p, Some(t), backend, fallback)
        } else {
            (vec![], None, "not_requested", None)
        };
        checkpoint("windows_post_capture_validation")?;
        self.check_identity()?;
        let after = self.current()?;
        let after_displays = desktop::displays()?;
        if foreground != desktop::input_foreground(&after, self.desktop_policy.is_some())?
            || before.visible != after.visible
            || before.minimized != after.minimized
            || before_maximized != desktop::is_window_maximized(target_hwnd)
            || before.cloaked != after.cloaked
            || before.window_dpi != after.window_dpi
            || before.rectangle != after.rectangle
            || before.dwm_visible_frame != after.dwm_visible_frame
            || before.foreground != after.foreground
            || before.owner_chain != after.owner_chain
            || before.owner_chain_complete != after.owner_chain_complete
            || before.enabled != after.enabled
            || before.title != after.title
            || before.title_truncated != after.title_truncated
            || serde_json::to_value(&displays).ok() != serde_json::to_value(&after_displays).ok()
        {
            return Err(fault(
                "native_scene_changed",
                "Focus, geometry, display or owner relation changed during observation; discard and reobserve.",
            ));
        }
        let binding = Binding {
            mutation_context: if self.desktop_policy.is_some() && !before.title_truncated {
                Some(MutationContext {
                    window_title: before.title.clone(),
                    document_state: None,
                })
            } else if !before.title_truncated {
                uia_details["walk"]["document_state"]
                    .as_str()
                    .map(|state| MutationContext {
                        window_title: before.title.clone(),
                        document_state: Some(state.into()),
                    })
            } else {
                None
            },
            scope: Scope {
                window: before.window.clone(),
                pid: before.pid,
                element: None,
            },
            focus_window: foreground.window.clone(),
            layout: crate::revalidation::layout_fingerprint(&displays, rectangle, &before)?,
            content: digest(&png),
            native_epoch: digest(
                serde_json::to_string(&(
                    epoch,
                    &self.root_runtime,
                    &before.owner_chain,
                    &foreground,
                    before.enabled,
                ))
                .map_err(|_| {
                    fault(
                        "native_epoch_encoding_failed",
                        "Native binding epoch serialization failed.",
                    )
                })?
                .as_bytes(),
            ),
        };
        let focused_element_ids = uia_details["walk"]["details"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|x| x["keyboard_focus"] == true)
                    .filter_map(|x| x["element_id"].as_str())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        self.foreground_anchor = foreground.anchor.clone();
        let target_security = desktop::integrity::inspect_target_process(before.pid);
        let target_affinity = capture::window_display_affinity(target_hwnd);
        let target_capture_protected = crate::popup_policy::is_capture_protected(target_affinity);
        let target_display_affinity = crate::popup_policy::display_affinity_label(target_affinity);
        let window_hierarchy = desktop::activity::window_hierarchy_facts(target_hwnd, &before);
        let uia_blocked_by_modal = uia_details["walk"]["blocked_by_modal"].as_bool() == Some(true);
        let foreground_ok_or_desktop_policy =
            self.desktop_policy.is_some() || foreground.anchor.is_some();
        let mutation_ready = self.input_grant.as_ref().is_some_and(|g| g.allows(&before))
            && foreground_ok_or_desktop_policy
            && before.enabled
            && !uia_blocked_by_modal
            && target_security.uipi_blocked != Some(true)
            && uia_details["status"] == "available";
        let blocked = !before.enabled
            || uia_blocked_by_modal
            || (self.desktop_policy.is_none() && foreground.anchor.is_none());
        let capture_scope = match capture_backend {
            "win32_print_window_render_full_content" => {
                "background window surface via PrintWindow(PW_RENDERFULLCONTENT) cropped to DWM/ROI bounds"
            }
            "windows_graphics_capture_d3d11" | "windows_graphics_capture_warp" => {
                "background window surface via Windows.Graphics.Capture D3D11 frame pool cropped to DWM/ROI bounds"
            }
            _ => {
                "visible desktop pixels; other occlusion remains visible; RWI feedback is quiesced during grounding capture"
            }
        };
        let content_fidelity = if target_capture_protected {
            "window sets WDA_EXCLUDEFROMCAPTURE/WDA_MONITOR; Windows DWM excludes or blanks its pixels from OS screen capture"
        } else {
            "8-bit SDR; HDR/protected-content/cursor fidelity unavailable"
        };
        let mut diagnostics = json!({"window":before,"target_security":target_security,"display_affinity":target_display_affinity,"capture_protected":target_capture_protected,"window_hierarchy":window_hierarchy,"occluding_windows":occluding_windows,"input_foreground":foreground,"displays":displays,"focused_element_ids":focused_element_ids,"uia":uia_details,"capture_timing":timing,"window_occluded":window_occluded,"capture_backend":capture_backend,"print_window_fallback_reason":print_window_fallback,"capture_scope":capture_scope,"capture_bounds_source":if before.dwm_visible_frame.is_some(){"DWM_EXTENDED_FRAME_BOUNDS in global physical pixels"}else{"GetWindowRect in PMv2 physical pixels"},"control_channels":{"native_semantic":{"channel":"windows_uia_and_win32_wm_settext","available":uia_details["status"]=="available","foreground_required":false,"capabilities":["uia_invoke","uia_toggle","uia_select","uia_scroll","uia_value","win32_wm_settext"]},"synthetic_input":{"channel":"windows_sendinput_foreground_gated","available":self.input_grant.as_ref().is_some_and(|g| g.allows(&before)),"background_window_scoped":false,"foreground_system_available":true}},"content_fidelity":content_fidelity,"native_window_epoch_assurance":"HWND + PID + process creation + class; UIA root runtime when available. No WinEvent generation tracking","physical_host_guest_mapping":"not attested inside Windows; external input grant records configured VM route separately","input_grant":self.input_grant});
        if let Some(map) = diagnostics.as_object_mut() {
            if !desktop_system_modals.is_empty() {
                map.insert("desktop_system_modals".into(), json!(desktop_system_modals));
            }
            if maximized_overhang_clamped {
                map.insert(
                    "capture_bounds_clamped_for_maximized_overhang".into(),
                    json!(true),
                );
            }
        }
        self.diagnostics = diagnostics;
        Ok(Scene{identity:self.identity.clone(),assurance:"native-attested".into(),binding:Some(binding),mutation_ready,blocked:Some(blocked),image_size:[rectangle.width,rectangle.height],pixel_to_desktop:Some([1.,0.,0.,1.,f64::from(rectangle.x),f64::from(rectangle.y)]),elements,captured_unix_ms:SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64,atomicity:"bounded UIA walk/GDI pre-post checks; input rechecks native focus/identity per balanced gesture; no atomic window-scoped SendInput or compositor transaction".into(),image_normalization:format!("top-down BGRA BI_RGB to RGB PNG; alpha discarded; physical pixels, no scaling; modal={modal:?}"),png})
    }

    pub(super) fn inspect_impl(
        &mut self,
        scope: &Scope,
        predicate: &Predicate,
        expected: &str,
    ) -> Result<Oracle> {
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
