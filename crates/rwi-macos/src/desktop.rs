//! Headless per-user desktop backend; selection is an explicit later read-only call.
use crate::{
    capture::Capturer,
    catalog::{Catalog, WindowRecord},
    geometry::Rect,
    native::{Display, NativeMac, process_epoch, window_inventory, windows},
    session,
};
use rwi_core::*;
mod backend;
mod visible_desktop_capability;
mod window_ops;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::{Duration, Instant};

const PLACEMENT_SETTLE_BUDGET: Duration = Duration::from_millis(950);
const PLACEMENT_SETTLE_INTERVAL: Duration = Duration::from_millis(50);

/// Two distinct native inventory samples must agree. A first sample merely
/// showing the destination display can still be an in-flight window animation.
fn placement_stable(previous: &mut Option<Rect>, current: Option<Rect>) -> bool {
    let Some(current) = current else {
        *previous = None;
        return false;
    };
    let stable = previous.is_some_and(|last| last.same(current));
    *previous = Some(current);
    stable
}

fn placement_at_requested_origin(rect: Rect, origin: [f64; 2]) -> bool {
    (rect.x - origin[0]).abs() <= 1.0 && (rect.y - origin[1]).abs() <= 1.0
}

pub struct NativeMacDesktop {
    identity: Identity,
    uid: u32,
    allow_input: bool,
    selected: Option<NativeMac>,
    catalog: Catalog,
    capturer: Capturer,
    dispatches: Arc<AtomicU64>,
    keyboard_dispatch: Option<rwi_core::post_evidence::KeyboardDispatch>,
    authorized_display: Option<crate::catalog::AuthorizedDisplay>,
    live: Option<crate::live::Session>,
    fixed_attachment: bool,
}
struct DesktopLiveControl {
    identity: Identity,
    uid: u32,
    session: Option<Arc<crate::live::Controls>>,
}
impl LiveController for DesktopLiveControl {
    fn latest_image(
        &self,
        query: rwi_core::live_image::LiveImageQuery,
    ) -> Result<rwi_core::live_image::LiveImageReply> {
        if session::identity_for_uid(self.uid)? != self.identity {
            return Err(fault(
                "session_mismatch",
                "Native session changed; no cached image export.",
            ));
        }
        self.session
            .as_ref()
            .ok_or_else(|| fault("live_not_started", "Start an owned Live preview first."))?
            .latest_image(query)
    }
    fn control(&self, action: LiveAction) -> Result<Value> {
        if action == LiveAction::Start {
            return Err(fault(
                "live_start_requires_executor",
                "Preview creation stays on the native work lane.",
            ));
        }
        Ok(self.session.as_ref().map(|session| session.control_native(action))
            .unwrap_or_else(|| json!({"status":"stopped","worker_done":true,"capture_pending":false,"presenter_visible":false,"presenter_image_present":false,"options":null,"input_authority":false,"input_sent":false})))
    }
    fn view_update(&self, update: LiveViewUpdate) -> Result<Value> {
        if session::identity_for_uid(self.uid)? != self.identity {
            return Err(fault(
                "session_mismatch",
                "The native macOS user/security session/boot/seat changed; open a new context.",
            ));
        }
        self.session
            .as_ref()
            .ok_or_else(|| {
                fault(
                    "live_not_started",
                    "Start a bound preview before publishing presence.",
                )
            })?
            .view_update(update)
    }
    fn control_companion(&self, action: LiveAction) -> Result<Value> {
        if action == LiveAction::Start {
            return Err(fault(
                "live_start_requires_executor",
                "Preview creation stays on the native work lane.",
            ));
        }
        Ok(self
            .session
            .as_ref()
            .map(|session| session.control_companion_native(action))
            .unwrap_or_else(|| json!({"status":"stopped","ignored":true,"input_sent":false})))
    }
    fn present_remote_companion(&self, frame: &RemoteCompanionFrame) -> Result<Option<Value>> {
        if session::identity_for_uid(self.uid)? != self.identity {
            return Err(fault(
                "session_mismatch",
                "Native session changed; remote companion presentation skipped.",
            ));
        }
        let Some(session) = self.session.as_ref() else {
            return Ok(None);
        };
        match session.present_remote_companion(&self.identity, frame)? {
            Ok(status) => Ok(Some(status)),
            Err(()) => Ok(None),
        }
    }
    fn refresh_companion_deadline(
        &self,
        source_target: &str,
        duration_ms: u64,
        host_client_pid: Option<u32>,
    ) -> Result<Option<Value>> {
        if session::identity_for_uid(self.uid)? != self.identity {
            return Err(fault(
                "session_mismatch",
                "Native session changed; companion keepalive skipped.",
            ));
        }
        let Some(session) = self.session.as_ref() else {
            return Ok(None);
        };
        session.refresh_companion_deadline_native(source_target, duration_ms, host_client_pid)
    }
}
fn apply_selected_click_capabilities(
    caps: &mut Value,
    input_enabled: bool,
    selected_semantic_only: Option<bool>,
) {
    if let Some(semantic_only) = selected_semantic_only {
        caps["pointer_click"] = NativeMac::pointer_click_capabilities(input_enabled, semantic_only);
    }
}
impl NativeMacDesktop {
    /// Reads only native process/console identity, never windows, AX, capture or input.
    pub fn new(
        uid: u32,
        allow_input: bool,
        authorized_display: Option<crate::AuthorizedDisplay>,
    ) -> Result<Self> {
        Ok(Self::from_identity(
            session::identity_for_uid(uid)?,
            uid,
            allow_input,
            authorized_display,
        ))
    }
    fn from_identity(
        identity: Identity,
        uid: u32,
        allow_input: bool,
        authorized_display: Option<crate::AuthorizedDisplay>,
    ) -> Self {
        Self {
            identity,
            uid,
            allow_input,
            selected: None,
            catalog: Catalog::default(),
            capturer: Capturer::default(),
            dispatches: Arc::new(AtomicU64::new(0)),
            keyboard_dispatch: None,
            authorized_display,
            live: None,
            fixed_attachment: false,
        }
    }
    /// Same exact catalog/window/process validation for legacy binding and
    /// side-effect-free attachment. Never selects by title or foreground.
    fn validate_selection(
        &self,
        selection: &WindowSelection,
    ) -> Result<(
        WindowRecord,
        crate::native::Window,
        Option<Display>,
        Option<u32>,
    )> {
        self.check_identity()?;
        let selected = self.catalog.select(selection)?;
        let all = if selected.semantic_only {
            crate::native::focused_dialog_window(selected.pid)?
                .into_iter()
                .collect()
        } else {
            windows()?
        };
        let candidates = all
            .iter()
            .filter(|w| format!("cgwindow:{}", w.id) == selected.window)
            .collect::<Vec<_>>();
        if candidates.len() != 1 || candidates[0].pid != selected.pid {
            return Err(fault(
                "window_epoch_changed",
                "The exact discovered window/PID is absent or ambiguous; no replacement by title.",
            ));
        }
        let current = candidates[0].clone();
        let all_displays = crate::native::displays().ok();
        let display = all_displays
            .as_deref()
            .and_then(|list| crate::native::containing_display(list, current.rect).cloned());
        // Align bind-time `bound_display_id` with geometry ops (`display_for_window`),
        // supporting 1pt edge-clipped single-display windows while failing closed on
        // multi-display spans (`AUDIT-20261213-020` P2-1).
        let bound_display_id = all_displays
            .as_deref()
            .and_then(|list| crate::native::display_for_window(list, current.rect))
            .map(|d| d.id);
        let current_record = WindowRecord::from_native(
            &self.identity,
            &current,
            process_epoch(current.pid)?,
            display.as_ref(),
        )?;
        selected.require_same(&if selected.semantic_only {
            current_record.logical()
        } else {
            current_record
        })?;
        Ok((selected, current, display, bound_display_id))
    }
    fn selected_backend(
        &self,
        selected: &WindowRecord,
        current: &crate::native::Window,
        bound_display_id: Option<u32>,
    ) -> Result<NativeMac> {
        let mut backend = NativeMac::with_shared_resources(
            current.pid,
            current.id,
            self.allow_input,
            self.capturer.clone(),
            self.dispatches.clone(),
        )?;
        backend.semantic_only = selected.semantic_only;
        backend.set_authorized_display(self.authorized_display);
        backend.set_bound_display_id(bound_display_id);
        backend.require_discovered_process(&selected.process_start)?;
        if backend.identity() != self.identity {
            return Err(fault(
                "session_mismatch",
                "Native context changed while selecting a window.",
            ));
        }
        self.check_identity()?;
        backend.probe_sheet_surface_on_bind(current.owner_name.as_deref())?;
        Ok(backend)
    }
    fn check_identity(&self) -> Result<()> {
        if session::identity_for_uid(self.uid)? != self.identity {
            return Err(fault(
                "session_mismatch",
                "The native macOS user/security session/boot/seat changed; open a new context, never reuse its lease or frames.",
            ));
        }
        Ok(())
    }
    fn selected(&mut self) -> Result<&mut NativeMac> {
        self.selected.as_mut().ok_or_else(||fault("window_selection_required","No window is selected on this desktop target. Call computer.discover then computer.attach_window (preferred) or computer.bind_window with an exact window/PID/epoch. No foreground window is chosen automatically."))
    }
    fn export_live_source_impl(&mut self) -> Result<LiveSourceHandle> {
        self.check_identity()?;
        Ok(LiveSourceHandle(Box::new(self.selected()?.visual_copy()?)))
    }
    fn companion_live_sync_impl(
        &mut self,
        source: LiveSourceHandle,
        mut options: LiveOptions,
    ) -> Result<Value> {
        self.check_identity()?;
        options.companion = true;
        options.validate()?;
        let source = *source.0.downcast::<NativeMac>().map_err(|_| {
            fault(
                "live_source_mismatch",
                "Companion Live source belongs to a different platform backend.",
            )
        })?;
        let source = if let Some(live) = &self.live {
            match live.follow_companion(source, options.duration_ms)? {
                Ok(status) => return Ok(status),
                Err(returned) => returned,
            }
        } else {
            source
        };
        let session = crate::live::Session::start(source, options)?;
        let status = session.status();
        self.live = Some(session);
        Ok(status)
    }
    fn companion_live_present_remote_impl(
        &mut self,
        frame: rwi_core::RemoteCompanionFrame,
    ) -> Result<Value> {
        self.check_identity()?;
        if let Some(live) = &self.live
            && let Ok(status) = live.present_remote_companion(&self.identity, &frame)?
        {
            return Ok(status);
        }
        let session = crate::live::Session::start_remote_companion(self.identity.clone(), frame)?;
        let status = session.status();
        self.live = Some(session);
        Ok(status)
    }
    /// Read-only bounded settle after exactly one AXPosition mutation. A
    /// timeout reports unconfirmed placement rather than replaying the move.
    fn settle_window_placement(
        &mut self,
        pid: u32,
        window_name: &str,
        target: &Display,
        requested_origin: [f64; 2],
    ) -> Result<Value> {
        let started = Instant::now();
        let semantic_only = self.selected()?.semantic_only;
        let mut previous = None;
        let mut checks = 0u32;
        loop {
            rwi_core::operation::checkpoint("macos_window_placement_readback")?;
            self.check_identity()?;
            self.selected()?
                .require_discovered_process(&process_epoch(pid)?)?;
            let current_displays = crate::native::displays()?;
            let topology_same = current_displays.iter().any(|display| display == target);
            let window = if semantic_only {
                // The logical AX dialog can have its own off-screen CG ID.
                // Its independently grounded focused record is the only valid
                // readback; a separately numbered rendered panel is not an alias.
                self.selected()?.window_record().ok()
            } else {
                windows()?.into_iter().find(|window| {
                    window.pid == pid && format!("cgwindow:{}", window.id) == window_name
                })
            };
            checks += 1;
            let bounds = window.as_ref().map(|window| window.rect);
            let current_display = bounds.and_then(|rect| {
                crate::native::containing_display(&current_displays, rect)
                    .map(crate::catalog::DisplayRecord::from_native)
            });
            let on_target = topology_same
                && current_display
                    .as_ref()
                    .is_some_and(|display| display.id == target.id);
            let confirmed = placement_stable(
                &mut previous,
                bounds.filter(|rect| {
                    on_target && placement_at_requested_origin(*rect, requested_origin)
                }),
            );
            if confirmed || started.elapsed() >= PLACEMENT_SETTLE_BUDGET {
                return Ok(json!({
                    "window": window_name,
                    "bounds": bounds.map(|rect| [rect.x, rect.y, rect.w, rect.h]),
                    "display": current_display,
                    "requested_origin": requested_origin,
                    "placement_confirmed": confirmed,
                    "semantic_only": semantic_only,
                    "rendered_surface_confirmed": if semantic_only {Value::Null} else {json!(confirmed)},
                    "settle_checks": checks,
                    "settle_elapsed_ms": started.elapsed().as_millis(),
                    "native_move_sent": true,
                    "input_sent": false,
                    "activated": false,
                    "next": if confirmed && semantic_only {
                        "Logical AX dialog placement is confirmed. Discover the rendered popup separately before claiming its visual surface moved; old references are invalid."
                    } else if confirmed {
                        "Reobserve the moved window before input; old frames and coordinates are invalid."
                    } else {
                        "Placement was not confirmed within the bounded readback. Discover the exact window and display; do not replay the move."
                    },
                }));
            }
            std::thread::sleep(PLACEMENT_SETTLE_INTERVAL);
        }
    }
}

pub(crate) fn native_capabilities(
    allow_input: bool,
    permissions: Value,
    console_set: Option<i64>,
) -> Value {
    let mut capabilities = json!({
        "adapter":"rust-macos-native","capture":"ScreenCaptureKit.SCScreenshotManager",
        "input":"CoreGraphics.CGEvent","oracle":"Accessibility.AXUIElement",
        "native_semantic_actions":["AXPress","AXOpen","AXConfirm","AXShowMenu","AXCancel","AXPick","AXScrollToVisible","AXScrollDownByPage","AXScrollUpByPage","AXScrollLeftByPage","AXScrollRightByPage"],
        "checked_context_policy":"native_element","input_opt_in":allow_input,


        "semantic_object_identity":{"implemented":true,"scope":"current selected native backend","identity":"retained type-checked AXUIElement plus CFEqual window/object identity and non-reused serial; not attribute hash alone","max_retained_objects":crate::native::AX_TREE_MAX_NODES*2,"revalidation":"selected object only; exact native window membership, process/provider, geometry, role, value, enabled/actions and existing core binding guards","ancestry_max_nodes":32,"ancestry_read_budget_ms":500,"replacement_or_eviction":"fresh observation required; no attribute-search fallback"},
        "permissions":permissions,"permission_prompts":false,
        "evidence":"native_api_observed","hardware_attestation":false,
        "seat_kind":"logical_on_console_domain","native_console_set_id":console_set,"native_hardware_seat_observed":console_set.is_some(),
        "window_discovery":{"implemented":true,"scope":"on_screen_same_native_user; exact-PID queries may additionally expose one independently grounded focused semantic-only AX dialog","max_native_rows":2048,"max_page_rows":8,"max_page_bytes":12288,"catalog_ttl_ms":crate::catalog::CATALOG_TTL_MS},
        "binding_identity":"fresh exact CGWindowID (including a logical AX dialog's own ID) + PID + process start + context + observed bounds/title fingerprint; no window creation-time or continuous lifetime attestation",
        "semantic_dialog_discovery":{"implemented":true,"exact_pid_required":true,"visual_available":false,"input":"advertised native AX actions only"},
        "visual_only_snapshot":{"implemented":true,"trigger":"exact AXWindows read CannotComplete after bounded settle, explicitly unsupported/no-value, or complete unambiguous AX search with no match","ax_error_preserved":true,"capture":"exact bound CGWindowID/PID via ScreenCaptureKit","controls":false,"input_reference":false,"native_tile":true,"live_source_unchanged":true},
        "local_pixel_grounding":{"implemented":true,"evidence":"stable textured local bitmap patch plus native input checks","native_surfaces":["AXScrollArea","exact application-hit AXWindow with explicitly empty AXChildren","exact SystemWide-hit AXWindow"],"window_canvas_requires_exact_pid_object_and_window_number":true,"blank_patch":"exact_textured_context_or_full_frame_match_required","exact_context_extents_px":[192,384],"context_translation_search":false,"visual_only_input":false},
        "modal_policy":"the exact focused selected dialog may receive its advertised AX action; a different window blocked by it or an unknown modal state fails closed",
        "ax_tree":"bounded_partial","ax_tree_budget":{"max_nodes":crate::native::AX_TREE_MAX_NODES,"max_queue":crate::native::AX_TREE_MAX_QUEUE,"max_duration_ms":3000,"max_depth":crate::native::AX_TREE_MAX_DEPTH},"mapping":"exact on-screen window SCK/AX point bounds; finite window-local mapping with active unrotated intersection",
        "pointer_move":{"implemented":true,"event":"mouse_moved","button_transition":false,"activation_requested":false,"cursor_warp_requested":false,"global_fallback":false,"motion_history":"unknown","goal_verification":"independent","scope":"one grounded exact-window point; native prerequisites checked per operation"},
        "pointer_drag":{"implemented":true,"button":"left","coordinate_space":"offset_from_grounded_reference_in_desktop_points","max_waypoints":rwi_core::trajectory::MAX_WAYPOINTS,"max_duration_ms":rwi_core::trajectory::MAX_DURATION_MS,"sample_interval_ms":crate::native::NATIVE_SAMPLE_INTERVAL_MS,"sampling_policy":"bounded interpolation; all requested vertices and times retained","max_lateness_ms":rwi_core::input_trajectory::MAX_LATENESS_MS,"scope":"pinned window; every sample must stay inside the observed frame; background postToPid attempt, no cursor movement or effect acknowledgement"},"pointer_feedback":{"implemented":true},
        "capture_visual":{"implemented":true,"selected_window_required":true,"source_space":"macos_desktop_points","max_edge":{"minimum":64,"maximum":2048,"default":1024},"delivery":{"capture":"lossless_png","formats":["jpeg","png"],"default":"jpeg","jpeg_quality":{"minimum":rwi_core::MIN_JPEG_QUALITY,"maximum":rwi_core::MAX_JPEG_QUALITY,"default":rwi_core::DEFAULT_JPEG_QUALITY}},"capture":"exact_window_ScreenCaptureKit","capture_scope":"exact_window_local","containing_display_required":false,"input_authority":false,"frame_created":false,"ax_walk":false,"sheet_classification":"bind_time_cached_after_zero_ipc_exclusion","retention":"response_only"},"native_roi":{"implemented":false},
        "live":{"implemented":true,"ownership":"MCP_device_context","source":"explicit_bound_window","automatic_owner_inference":false,"explicit_additional_visual_windows":{"implemented":true,"max_sources":3,"selection":"exact native fingerprint; observation-only; no inferred owner edge","input_authority":false},"presentation":"RWI_Agent_native_panel","max_sessions":4,"default_duration_ms":120000,"max_duration_ms":600000},
        "lifecycle":{"implemented":false},"recovery":"read-only HID + combined session resource state, requiring listen-event preflight and agent idle writer proof",
        "unsupported":["legacy_grant_activation","launch","native owner-chain transition","minimized/hidden window discovery","wholly offscreen input","rotated displays","native ROI","clipboard","unattended unlock"],
        "text_input":"only the exact focused, explicitly classified non-secure AX text element; unknown classifications remain unavailable",
        "background_operation":"exact-window observation; process/window-addressed input without system-cursor movement or explicit system-frontmost request; target AppKit active/key/order may change, client-dependent; independently verify effect and receiver state",
        "background_input":{"delivery":"CGEventPostToPid/window-addressed","foreground_transition":"none","native_acknowledgement":false,"application_effect_attested":false,"readback_required":true},
        "interruption_coverage":"per-batch focus, hit-test, layout, session, permissions, lease and cancellation; not a complete global human-input observer",
        "lock_state":crate::session::current_lock_state(),"secure_event_input_enabled":crate::session::is_secure_event_input_enabled(),"live_acceptance":"per_session_status_required",
        "atomicity":"pre/post validation; neither CGEventPost nor property equality proves the business goal"
    });
    capabilities["live"]["host_image_only"] = json!({"implemented":true,"viewer_display_required":false,"requires_host_view_binding":true,"native_overlay":false,"Host_render_attested":false});
    capabilities["window_geometry"] = json!({"implemented":true,"available":false,"coordinate_space":"macos_desktop_points","operations":["resize_window","minimize","maximize","restore"],"api":"AXSize+AXMinimized+AXPosition"});
    capabilities["set_text"] = json!({"implemented":true,"available":false,"platform":"macos",
        "api":"AXUIElementSetAttributeValue","attribute":"AXValue","max_setter_attempts":1,
        "semantics":"entire current ordinary plain CFString replacement; empty clears",
        "roles":["AXTextField","AXTextArea"],"specialized_subroles":false,"max_utf8_bytes":4096,
        "selected_window_required":true,"activation_requested":false,"keyboard_events":false,
        "clipboard":false,"automatic_fallback":false,"append_or_caret":false,
        "goal_attested_by_capability":false,"readback":"two full retained-object CFString reads; no DOM or typing claim"});
    capabilities["focus_element"] = json!({"implemented":true,"available":false,"platform":"macos",
            "api":"AXUIElementSetAttributeValue","attribute":"AXFocused","max_setter_attempts":1,
            "selected_window_required":true,"permission":"existing Accessibility; no prompt",
            "scope":"fresh exact ordinary visual-window plain editable AX element; retained CF/window/provider/context",
            "write_budget":"zero already-focused or one guarded setter; never 0 -> 1",
            "activation_requested":false,"click_or_key_fallback":false,"value_written":false,
            "goal_attested_by_capability":false,"cached_availability_is_authority":false,
            "readback":"independent element AXFocused + application AXFocusedUIElement CF + application AXFocusedWindow CF; OS foreground separate"});
    capabilities["select_window_local"] = json!({"implemented":true,"available":false,"platform":"macos",
        "selected_window_required":true,"kinds":["main","key"],"api":"AXUIElementSetAttributeValue",
        "attributes":{"main":"AXMain","key":"AXFocused"},"max_setter_attempts":1,
        "existing_AX_permission_required":true,"kind_support":"fresh exact per-kind settable status required; Main is not a Key fallback",
        "write_budget":"zero exact already-selected or one guarded setter; never 0 -> 1",
        "activation_requested":false,"raise_click_key_type_fallback":false,"typing_authorized":false,
        "element_focus_route_unchanged":true,"readback":"window Main/Focused and exact application MainWindow/FocusedWindow CF; full OS foreground tuple separate",
        "goal_attested_by_capability":false,"cached_availability_is_authority":false});
    capabilities["paired_pointer_drag"] = json!({"implemented":true,"endpoint_authority":"two independently resolved input targets; same native desktop/shared lease","delivery":"initiating PID/window addressed; native drag manager owns destination routing","fallback":false,"native_goal_attested":false,"required_destination_readback":true});
    capabilities["background_input"]["foreground_transition_scope"] =
        json!("no explicit system-frontmost request; not target AppKit key/order preservation");
    capabilities["keyboard_preparation"] = crate::background::key_window_record::capabilities();
    capabilities["background_input"]["target_appkit_state_unchanged_attested"] = json!(false);
    capabilities["background_input"]["window_order_unchanged_attested"] = json!(false);
    capabilities["background_input"]["receiver_preparation"] = json!({
        "pointer":"none; requested addressed sequence only",
        "keyboard":"legacy AppKit activation when inactive after payload/focus validation",
        "application_effect_attested":false,
    });
    capabilities["foreground_activation"] = json!({
        "implemented": true,
        "route": "explicit public AXRaise/AXFrontmost once; on-screen exact visual window",
        "fallback": false,
    });
    capabilities["native_semantic_action_policy"] = json!("advertised_element_action");
    capabilities["pointer_move"]["default_delivery"] = json!("background_window");
    capabilities["pointer_move"]["background_skylight_experimental"] = json!({
        "implemented":true,"available":crate::background::skylight::available(),
        "opt_in_required":true,"route":"private SLEventPostToPid/window-addressed MouseMoved",
        "value":{"delivery":"background_skylight_experimental"},
        "fallback":false,"native_acknowledgement":false,"application_effect_attested":false,
        "activation_requested":false,"cursor_warp_requested":false,"authentication_requested":false,
        "scope":"experimental macOS pointer-only; exact native binding/lease/permissions still required"
    });
    capabilities["pointer_move"]["background_appkit_experimental"] =
        crate::background::appkit_move::capabilities();
    capabilities["pointer_move"]["background_appkit_tracking_experimental"] =
        crate::background::appkit_tracking::capabilities();
    capabilities["pointer_move"]["background_cooperative_tracking_experimental"] =
        crate::cooperative_tracking::capability();
    capabilities["pointer_move"]["foreground_system"] = json!({
        "implemented":true,"route":"explicit CGEventPost(HID)","moves_system_cursor":true,
        "activation_requested":false,"fallback":false,"native_acknowledgement":false,
        "point_policy":"exactly one unrotated active display at the point; no clamp","value":{"delivery":"foreground_system","expected_foreground":"fresh exact selected-window tuple from current_foreground"},
        "requires":"fresh grounded reference + shared input lease + exact current foreground + idle HID + existing post/listen permissions",
        "goal_verification":"independent; not guaranteed tracking or tooltip"
    });
    capabilities["pointer_move"]["visible_desktop_system"] =
        visible_desktop_capability::describe(allow_input);
    capabilities["pointer_drag"]["default_delivery"] = json!("background_window");
    capabilities["pointer_drag"]["background_chromium_electron_note"] = json!(
        "postToPid does not update global NSEvent.pressedMouseButtons; use delivery=foreground_system after bring_to_front for Chromium/Electron web drags"
    );
    capabilities["pointer_drag"]["foreground_system"] = json!({
        "implemented": true,
        "route": "explicit CGEventPost(HID)",
        "updates_pressed_mouse_buttons": true,
        "moves_system_cursor": true,
        "activation_requested": false,
        "fallback": false
    });
    capabilities
}

fn feedback_overlay(visible: bool, point: Option<[f64; 2]>) -> Result<Value> {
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

#[cfg(test)]
mod tests;
