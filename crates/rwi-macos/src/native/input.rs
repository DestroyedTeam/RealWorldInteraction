//! First-frame grounding and invocation-local native continuation guards.
use super::*;
mod anchor_native;
pub(crate) mod drag;
mod drag_between;
pub(crate) mod foreground_click;
pub(crate) use drag::NATIVE_SAMPLE_INTERVAL_MS;
mod continuation;
mod dispatch;
mod mouse_gesture;
mod pointer_dispatch;
mod request;
use request::native_action_request;
mod pointer_surface;
use pointer_surface::native_pointer_requires_axpress;
mod move_pointer;
use anchor_native::AxObject;
use continuation::{Facts, Kind, Sequence};
use mouse_gesture::MouseGesture;
mod foreground_move;
mod key_preparation;
mod text_effect;
mod visible_desktop;

impl NativeMac {
    pub(super) fn dispatch_input(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
        value: Option<&str>,
    ) -> Result<Option<bool>> {
        self.text_effect = None;
        self.pointer_dispatch = None;
        self.keyboard_dispatch = None;
        if !self.allow_input {
            return Err(fault(
                "input_not_enabled",
                "Start an explicitly authorized candidate with --allow-input.",
            ));
        }
        let requested_native_action =
            native_action_request(intent, target.native_action.as_deref(), value)?;
        let (click_options, click_gesture) = match intent {
            Intent::Click => rwi_core::parse_click_value(value)?,
            _ => (None, None),
        };
        let experimental_click = click_options.is_some();
        let click_count: u8 = if matches!(intent, Intent::DoubleClick) {
            2
        } else if let Some(options) = &click_options {
            options.click_count()
        } else {
            click_gesture.as_ref().map_or(1, |g| g.click_count)
        };
        let click_flags = if let Some(options) = &click_options {
            mouse_gesture::modifier_flags(options.modifiers())
        } else {
            click_gesture.as_ref().map_or(CGEventFlags::empty(), |g| {
                mouse_gesture::modifier_flags(&g.modifiers)
            })
        };
        let move_options = if matches!(intent, Intent::MovePointer) {
            rwi_core::MovePointerOptions::parse(value)?
        } else {
            rwi_core::MovePointerOptions::BackgroundWindow {}
        };
        let drag_options = if matches!(intent, Intent::Drag(_)) {
            rwi_core::DragDeliveryOptions::parse(value)?
        } else {
            rwi_core::DragDeliveryOptions::BackgroundWindow {}
        };
        let foreground_pointer = move_options.requires_foreground()
            || drag_options.requires_foreground()
            || click_options
                .as_ref()
                .is_some_and(rwi_core::ClickDeliveryOptions::requires_foreground);
        let desktop_pointer = matches!(
            move_options,
            rwi_core::MovePointerOptions::VisibleDesktopSystem { .. }
        );
        let cooperative_pointer = matches!(
            move_options,
            rwi_core::MovePointerOptions::BackgroundCooperativeTrackingExperimental { .. }
        );
        // The global combined-session timer cannot prove a human or receiving
        // window. Scope a possible conflict to native foreground/focused identity.
        // Only an explicit native semantic action can use exact sibling isolation.
        // Synthetic delivery may prepare a shared app receiver: retain PID yield.
        // A momentary blip is debounced (bounded, cancellable, read-only wait);
        // only sustained activity on the same resource yields.
        let same_resource = || {
            let (foreground_pid, focused_window) = self.foreground_input_window();
            let same = crate::activity::same_input_resource(
                self.pid,
                self.window,
                foreground_pid,
                focused_window,
                target.native_action.is_some(),
            );
            (same, focused_window)
        };
        if crate::activity::user_active(1.2).is_some()
            && same_resource().0
            && let Some(evidence) = crate::activity::settle(
                crate::activity::ActivitySource::Session,
                "macos_user_active_debounce",
            )?
            && let (true, focused_window) = same_resource()
        {
            let mut error = crate::activity::user_active_fault(
                "Sustained recent session input may conflict with the selected foreground resource.",
                Some(&evidence),
            );
            if let Some(diagnostic) = error.diagnostic.as_deref_mut() {
                diagnostic["scope"] = serde_json::json!("foreground_native_window_when_known");
                diagnostic["selected_window"] = serde_json::json!(self.window_name());
                diagnostic["focused_window"] = serde_json::json!(focused_window);
                diagnostic["window_identity_known"] = serde_json::json!(focused_window.is_some());
                diagnostic["native_window_isolated"] =
                    serde_json::json!(target.native_action.is_some());
                diagnostic["combined_session_recent_seconds"] =
                    serde_json::json!(evidence.last_seconds_since_input);
                diagnostic["hid_system_recent_seconds"] =
                    serde_json::json!(crate::activity::seconds_since_hid_input());
            }
            return Err(error);
        }
        if target.scope.pid != self.pid || target.scope.window != self.window_name() {
            return Err(fault(
                "target_mismatch",
                "Reference belongs to another native target.",
            ));
        }
        require_surface_action(self.semantic_only, intent, target.native_action.as_deref())?;
        // Explicit actions retain their marked reference and fresh advertisement checks.
        // Do not make their authority depend on ordinary-pointer surface classification.
        if let Some(action) = requested_native_action {
            return self.dispatch_native_action(expected, target, action);
        }
        let input_kind = Kind::for_click_count(intent, click_count);
        let mut sequence = Sequence::with_kind(input_kind);
        let counter = self.dispatches.clone();
        let delivery = crate::background::Delivery {
            pid: self.pid,
            window: self.window,
            frame: self.window_frame()?,
        };
        let pointer = matches!(
            intent,
            Intent::Click
                | Intent::MovePointer
                | Intent::DoubleClick
                | Intent::ContextMenu
                | Intent::Scroll
                | Intent::Drag(_)
        );
        // Sheet/panel windows that the application does not list in AXWindows
        // cannot be reached by background synthetic events (the click
        // dispatches but never activates); they accept the native
        // accessibility press action instead, with the same grounded element
        // validation and no synthetic primer.
        let native_press = matches!(intent, Intent::Click) && self.native_press_required(target)?;
        if (experimental_click || click_gesture.is_some()) && native_press {
            return Err(fault(
                if experimental_click {
                    "experimental_click_pointer_required"
                } else {
                    "pointer_click_required"
                },
                "This target requires an advertised native action; pointer delivery or modifier/multi-click cannot substitute AXPress or fall back.",
            ));
        }
        if pointer && !native_press {
            validate_capture_fringe(delivery.frame, target.point, intent)?;
        }
        let background_pointer =
            pointer && !foreground_pointer && !desktop_pointer && !cooperative_pointer;
        if background_pointer && !crate::background::pointer_delivery_available() {
            return Err(fault(
                "background_delivery_unavailable",
                "Window-local background event addressing is unavailable on this macOS build; no input dispatched.",
            ));
        }
        // Validate keyboard targets and payloads before the AppKit activation
        // event. Otherwise a rejected field has already incremented the effect
        // counter and is correctly (but unnecessarily) reported as uncertain.
        // The sequence still revalidates immediately before every down/up pair.
        if !pointer {
            crate::session::require_keyboard_event_input_unlocked()?;
        }
        let text_witness = self.prepare_text_witness(expected, target, intent, value)?;
        let key_input = self.prepare_key_input(intent, value)?;
        // The local animated-pixel exception is valid only on a native bitmap
        // canvas. Confirm the exact AX hit before even a background AppKit
        // activation, then repeat the check at dispatch.
        if target.pixel_anchor_used {
            self.input_anchor_facts(target, input_kind)?
                .validate(expected, target, input_kind)?;
        }
        // Pointer input is exactly the requested addressed sequence. Do not
        // manufacture an AppKit application-activated notification first: it
        // changes receiving active/key/order state before even the first down.
        // This does not promise that an inactive client consumes pointer input.
        // Keyboard compatibility retains its separately validated preparation.
        let receiver_prepared = !experimental_click
            && !matches!(intent, Intent::MovePointer)
            && needs_background_activation(
                intent,
                native_press,
                false,
                self.foreground_pid(),
                self.pid,
            )
            // AXMain can stay true after the application loses activation.
            // It is not evidence that AppKit will deliver the first mouse-down.
            && crate::background::activate_background_window(self.pid, self.window);
        if receiver_prepared {
            dispatch::count(&counter);
            std::thread::sleep(std::time::Duration::from_millis(30));
            // Do not prime with an unrelated mouse click. A titlebar can
            // contain toolbar/accessory controls (or the whole content view),
            // so no hard-coded point is a neutral activation target. The only
            // pointer sequence below is the caller's grounded intent; an app
            // ignoring its first mouse still requires independent readback.
        }
        // Preparation is an application effect but never holds a button/key.
        // Keep it in the effect counter; prove separately whether the caller's
        // requested event sequence was reached before a returned failure.
        let requested_input_before = counter.load(std::sync::atomic::Ordering::Acquire);
        let mut pointer_posts: Option<rwi_core::pointer_dispatch::PointerDispatch> = None;
        let click_started = Instant::now();
        let mut key_posts =
            rwi_core::post_evidence::KeyboardDispatch::new("background_window", "CGEventPostToPid");
        let result = (|| {
            match intent {
                Intent::DragBetween(_) => {
                    return Err(fault(
                        "paired_dispatch_required",
                        "Paired input must pass both endpoint guards, never ordinary act.",
                    ));
                }
                Intent::MovePointer => {
                    if let rwi_core::MovePointerOptions::BackgroundCooperativeTrackingExperimental { phase, owner_endpoint, registration_id } = &move_options {
                        let title=expected.mutation_context.as_ref().map(|c|c.window_title.as_str())
                            .ok_or_else(||fault("cooperative_context_unknown","Exact native window title/epoch context is required."))?;
                        let frame=[delivery.frame.x,delivery.frame.y,delivery.frame.w,delivery.frame.h];
                        let client=crate::cooperative_tracking::client::Client::prepare(owner_endpoint,registration_id,
                            crate::cooperative_tracking::client::ExpectedNativeTarget {
                                pid:self.pid,birth:&self.process,window:self.window,frame,title,
                                native_epoch:&expected.native_epoch,
                            })?;
                        client.matches_context(self.window,frame,title,&expected.native_epoch)?;
                        let local=crate::background::window_local(target.point,delivery.frame);
                        let base=[local[0],delivery.frame.h-local[1]];
                        client.execute(*phase,base,|| {
                            // AFTER final socket connection/peer/request construction,
                            // immediately BEFORE its first mutation byte is written.
                            self.read_input_batch(true,expected,target,intent)?
                                .validate(expected,target,Kind::Pointer)?;
                            let call=operation::native_call("macos_cooperative_tracking_owner_once")?;
                            dispatch::count(&counter);
                            Ok(call)
                        })?;
                    } else {
                    let event = move_pointer::event_for(target.point, &delivery, &move_options)?;
                    let skylight_move = if matches!(
                        move_options,
                        rwi_core::MovePointerOptions::BackgroundSkylightExperimental {}
                    ) {
                        Some(crate::background::skylight::prepare_pointer(
                            &event,
                            &delivery,
                            target.point,
                        )?)
                    } else {
                        None
                    };
                    move_pointer::guarded_single(
                        &counter,
                        || {
                            if foreground_pointer || desktop_pointer {
                                // Debounce first; every strict guard below re-reads fresh state.
                                crate::activity::require_settled(
                                    crate::activity::ActivitySource::Hid,
                                    "macos_system_pointer_user_active_debounce",
                                    "System pointer yields to sustained or unknown HID activity.",
                                )?;
                            }
                            self.read_input_batch(true, expected, target, intent)?
                                .validate(expected, target, Kind::Pointer)?;
                            if let rwi_core::MovePointerOptions::ForegroundSystem {
                                expected_foreground: foreground,
                            } = &move_options
                            {
                                foreground_move::guard(self, foreground, target.point)?;
                            }
                            if let rwi_core::MovePointerOptions::VisibleDesktopSystem { expected_foreground } = &move_options {
                                visible_desktop::guard(self, expected_foreground, target.point)?;
                            }
                            Ok(())
                        },
                        || {
                            if foreground_pointer || desktop_pointer {
                                foreground_move::post(&event)
                            } else if let Some(prepared) = skylight_move {
                                prepared.post()
                            } else {
                                crate::background::deliver_pointer(&event, &delivery, target.point)
                            }
                        },
                    )?;
                    }
                }
                Intent::Drag(path) => {
                    self.dispatch_drag(expected, target, path, &drag_options)?;
                }
                Intent::Click | Intent::DoubleClick | Intent::ContextMenu => {
                    if native_press {
                        return self.dispatch_native_action(expected, target, "AXPress");
                    }
                    if let Some(rwi_core::ClickDeliveryOptions::ForegroundSystem {
                        expected_foreground,
                        ..
                    }) = &click_options
                    {
                        self.dispatch_foreground_click(
                            (expected, target, intent, input_kind, expected_foreground),
                            (click_count, click_flags, click_started),
                            (&mut sequence, &counter, &mut pointer_posts),
                        )?;
                    } else {
                        let right = matches!(intent, Intent::ContextMenu);
                        let button = if right {
                            CGMouseButton::Right
                        } else {
                            CGMouseButton::Left
                        };
                        let mut gesture = MouseGesture::new(target.point, button)?;
                        for n in 1..=i64::from(click_count) {
                            let (press, release) = gesture.click_pair_with_flags(n, click_flags)?;
                            if let Some(options) = &click_options {
                                let pair =
                                    crate::background::skylight::prepare_selected_click_pair(
                                        &press,
                                        &release,
                                        gesture.source(),
                                        &delivery,
                                        target.point,
                                        options,
                                    )?;
                                // Same native/semantic/context/lease checks and counted
                                // pair custody. Up is cleanup of this exact down; no
                                // checkpoint, activation or fallback between them.
                                sequence.pair(
                                    expected,
                                    target,
                                    &counter,
                                    pair,
                                    |first| {
                                        self.read_input_batch_for_kind(
                                            first, expected, target, intent, input_kind,
                                        )
                                    },
                                    |prepared| prepared.post(),
                                )?;
                            } else {
                                let trace = pointer_posts.get_or_insert_with(
                                    rwi_core::pointer_dispatch::PointerDispatch::background_window,
                                );
                                sequence.pair(
                                    expected,
                                    target,
                                    &counter,
                                    (press, release),
                                    |first| {
                                        self.read_input_batch_for_kind(
                                            first, expected, target, intent, input_kind,
                                        )
                                    },
                                    |e| {
                                        crate::background::prepare_pointer_with_flags(
                                            e,
                                            &delivery,
                                            target.point,
                                            click_flags,
                                        );
                                        let timing = post_evidence::timed(e, click_started, || {
                                            crate::activity::record_cg_event_post(
                                                crate::activity::PostScope::CombinedOnly,
                                                e,
                                                || e.post_to_pid(delivery.pid as libc::pid_t),
                                            )
                                        });
                                        trace.record_returned(
                                            pointer_dispatch::sample_with_timing(
                                                e,
                                                click_started,
                                                Some(timing),
                                            ),
                                        );
                                    },
                                )?;
                            }
                        }
                    }
                }
                Intent::Text => {
                    let text = value.ok_or_else(|| {
                        fault("value_required", "Text intent requires Unicode value.")
                    })?;
                    for chunk in utf16_scalar_chunks(text) {
                        let (down, up) = key_events(0, CGEventFlags::empty(), Some(&chunk))?;
                        sequence.pair(
                            expected,
                            target,
                            &counter,
                            (down, up),
                            |first| self.read_input_batch(first, expected, target, intent),
                            |e| {
                                crate::background::prepare_key(e, &delivery);
                                post_evidence::key(&mut key_posts, e, click_started, || {
                                    crate::activity::record_cg_event_post(
                                        crate::activity::PostScope::CombinedOnly,
                                        e,
                                        || e.post_to_pid(delivery.pid as libc::pid_t),
                                    )
                                });
                            },
                        )?;
                    }
                }
                Intent::KeyChord => {
                    self.dispatch_key_input(
                        (expected, target, intent),
                        &mut sequence,
                        &delivery,
                        key_input.expect("validated key input"),
                        (&mut key_posts, click_started),
                    )?;
                }
                Intent::Scroll => {
                    let delta = rwi_core::ScrollDelta::parse(value, 2000)?;
                    let (wheel_count, wheel1, wheel2) = if delta.delta_x == 0 {
                        (1, delta.delta_y, 0)
                    } else {
                        (2, delta.delta_y, delta.delta_x)
                    };
                    let event = CGEvent::new_scroll_event(
                        source()?,
                        ScrollEventUnit::PIXEL,
                        wheel_count,
                        wheel1,
                        wheel2,
                        0,
                    )
                    .map_err(|_| fault("input_allocation_failed", "No scroll event allocated."))?;
                    unsafe {
                        ffi::CGEventSetLocation(
                            event.as_ptr().cast(),
                            CGPoint::new(target.point[0], target.point[1]),
                        );
                    }
                    let facts = self.read_input_batch(true, expected, target, intent)?;
                    facts.validate(expected, target, Kind::Scroll)?;
                    dispatch::single(&counter, || {
                        crate::background::deliver_pointer(&event, &delivery, target.point)
                    })?;
                }
            }
            // CGEventPost returns void: native dispatch is not an OS effect acknowledgement.
            Ok(None)
        })();
        self.pointer_dispatch = pointer_posts.filter(|trace| !trace.events.is_empty());
        self.keyboard_dispatch = (key_posts.posted_events > 0).then_some(key_posts);
        self.record_text_effect(text_witness, result.is_ok());
        result.map_err(|error| {
            let requested_input_after = counter.load(std::sync::atomic::Ordering::Acquire);
            let error = dispatch::preparation_only_failure(
                error,
                receiver_prepared,
                requested_input_before,
                requested_input_after,
            );
            dispatch::balanced_sequence_stopped_failure(
                error,
                matches!(intent, Intent::DoubleClick | Intent::Text) || click_count > 1,
                sequence.completed_pairs(),
                requested_input_before,
                requested_input_after,
            )
        })
    }
    fn native_press_required(&self, target: &Resolved) -> Result<bool> {
        if target.scope.element.is_none() {
            // Existing bitmap-coordinate path keeps its independent native guards.
            return Ok(false);
        }
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 0.25);
        }
        // Resolve this exact pinned window, including actual sheets, without using
        // AXMainWindow as a proxy for its kind or changing focus/activation.
        let window = self.resolve_window_element(&application, self.window_record()?.rect)?;
        let role = window.attr("AXRole").ok().and_then(|v| v.string().ok());
        let subrole = window.attr("AXSubrole").ok().and_then(|v| v.string().ok());
        let modal = window.attr("AXModal").ok().and_then(|v| v.boolean());
        native_pointer_requires_axpress(role.as_deref(), subrole.as_deref(), modal)
    }
    fn dispatch_native_action(
        &mut self,
        expected: &Binding,
        target: &Resolved,
        action_name: &str,
    ) -> Result<Option<bool>> {
        // Wait for cold-activated Chromium/Electron action bridge before final facts & dispatch.
        super::metadata::wait_for_cold_action_readiness(self.pid, &self.process)?;
        let facts = self.pointer_anchor_facts(target)?;
        facts.validate(expected, target, Kind::Pointer)?;
        if !crate::native::action_names(facts.hit.native())
            .iter()
            .any(|name| name == action_name)
        {
            return Err(fault(
                "unsupported_action",
                "The exact element does not advertise this native action; nothing was dispatched.",
            ));
        }
        use core_foundation::base::TCFType;
        let action = core_foundation::string::CFString::new(action_name);
        let actual_pid = facts.hit.native().pid()?;
        let owner_epoch = super::delegation::validate_hosted_descendant(self.pid, actual_pid)?;
        if process_epoch(actual_pid)? != owner_epoch {
            return Err(fault(
                "delegate_process_changed",
                "Native action provider changed before dispatch.",
            ));
        }
        let _call = operation::native_call("macos_native_action")?;
        // Action callbacks may redraw or enter modal processing. Give this exact
        // object a bounded action budget, independent of short metadata probes.
        // This configures one request; it never retries a dispatched action.
        let timeout_code =
            unsafe { ffi::AXUIElementSetMessagingTimeout(facts.hit.native().0, 0.5) };
        if timeout_code != 0 {
            return Err(fault(
                "native_action_timeout_configuration_failed",
                &format!(
                    "Cannot configure exact AX action timeout: AXError {timeout_code}; no action dispatched."
                ),
            ));
        }
        dispatch::count(&self.dispatches);
        let code = unsafe {
            ffi::AXUIElementPerformAction(facts.hit.native().0, action.as_concrete_TypeRef().cast())
        };
        if code != 0 {
            return Err(native_action_failure(action_name, code));
        }
        Ok(None)
    }
    fn read_input_batch(
        &mut self,
        first: bool,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
    ) -> Result<Facts<AxObject>> {
        self.read_input_batch_for_kind(first, expected, target, intent, Kind::of(intent))
    }
    fn read_input_batch_for_kind(
        &mut self,
        first: bool,
        expected: &Binding,
        target: &Resolved,
        intent: &Intent,
        kind: Kind,
    ) -> Result<Facts<AxObject>> {
        operation::checkpoint("macos_before_input_batch")?;
        let mut scoped = target.clone();
        if first {
            let now = self.revalidate(target)?;
            validate_batch_scene(&self.identity, expected, target, &now)?;
            scoped.pixel_anchor_used |= (scoped.pixel_anchor.is_some()
                || scoped.red_marker_anchor.is_some())
                && now.binding.as_ref().map(|binding| &binding.content) != Some(&expected.content);
        }
        self.input_anchor_facts_in_sequence(&scoped, kind, !first && matches!(intent, Intent::Text))
    }
}
mod batch_guard;
use batch_guard::{require_surface_action, validate_batch_scene, validate_capture_fringe};

#[cfg(test)]
mod tests;

mod policy;
use policy::{native_action_failure, needs_background_activation, validate_keyboard_payload};
