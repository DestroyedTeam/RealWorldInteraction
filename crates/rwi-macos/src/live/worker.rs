//! Context-owned bounded capture worker; presenter stays on the main thread.
use super::*;

pub(super) fn run(shared: Arc<Shared>) {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_loop(&shared)));
    loop {
        let mut state = shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.capture_pending = false;
        if let Some(operation) = &state.native_operation {
            operation.finish();
        }
        if state.mode != Mode::Stopped {
            let reason = if outcome.is_err() {
                "worker_panicked"
            } else {
                "worker_ended"
            };
            state.last_error = Some(reason.into());
            state.stop(reason);
        }
        // A timed-out callback still owns its capture slot. Keep the bounded
        // session reservation until the native scope has actually released.
        if !state.native_pending() {
            state.worker_done = true;
            return;
        }
        drop(state);
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn run_loop(shared: &Arc<Shared>) {
    let mut family_capture = crate::native::LiveFamilyCapture::default();
    loop {
        let Ok(mut state) = shared.state.lock() else {
            return;
        };
        state.expire();
        if state.mode == Mode::Stopped {
            return;
        }
        if state.mode == Mode::Completing {
            let pending = if state.presentation_allowed()
                && let Some(base) = state.completing_frame.clone()
            {
                let progress = state
                    .completing_since
                    .and_then(|t| rwi_pointer::live_hud::completion_progress(t, Instant::now()))
                    .unwrap_or(1.0);
                Some((state.generation, base, progress))
            } else {
                None
            };
            if let Some((complete_gen, base, progress)) = pending {
                drop(state);
                let mut animated = (*base).clone();
                if let Some(decorated) = hud_render::decorate_live_capture(&base, Some(progress)) {
                    animated.png = decorated;
                }
                let Ok(mut state) = shared.state.lock() else {
                    return;
                };
                state.expire();
                if state.mode == Mode::Completing
                    && state.generation == complete_gen
                    && state.presentation_allowed()
                {
                    state.captured += 1;
                    let frame = Arc::new(animated);
                    state.export_latest =
                        image::CachedFrame::new(state.generation, state.captured, frame.clone());
                    state.latest = Some(frame);
                }
                let _ = shared.wake.wait_timeout(state, Duration::from_millis(45));
            } else {
                let _ = shared.wake.wait_timeout(state, Duration::from_millis(45));
            }
            continue;
        }
        if state.remote_feed
            || matches!(state.mode, Mode::Paused | Mode::Hidden)
            || !state.presentation_allowed()
            || state.native_pending()
            || !state.source_retry_ready(Instant::now())
        {
            let _ = shared.wake.wait_timeout(state, Duration::from_millis(50));
            continue;
        }
        let Some(source) = state.source.clone() else {
            let _ = shared.wake.wait_timeout(state, Duration::from_millis(50));
            continue;
        };
        let (additional_sources, generation, options, display) = (
            state.additional_sources.clone(),
            state.generation,
            state.options.clone(),
            state.display.clone(),
        );
        state.capture_pending = true;
        let operation = match rwi_core::operation::Registry::default().begin(None) {
            Ok(operation) => operation,
            Err(error) => {
                state.last_error = Some(error.code);
                state.stop("operation_unavailable");
                return;
            }
        };
        state.native_operation = Some(operation.clone());
        drop(state);
        let start = Instant::now();
        let capture = rwi_core::operation::run(&operation, || {
            presentation_mode::check_topology(display.as_ref(), displays).and_then(|()| {
                source.live_visual_capture_with_additional(
                    VisualOptions {
                        max_edge: options.max_edge,
                        ..Default::default()
                    },
                    &mut family_capture,
                    &additional_sources,
                )
            })
        });
        operation.finish();
        // Perform icon extraction and HUD PNG re-encoding outside shared.state.lock() so the
        // AppKit main thread and live RPCs never block on heavy image work.
        let prepared = capture.map(|mut frame| {
            if let Some(icon) = crate::native::app_icon::app_icon_for_pid(frame.window.pid) {
                rwi_pointer::live_hud::register_app_icon(
                    &frame.window.window,
                    frame.window.pid,
                    icon.badge.clone(),
                );
                if let Some(obj) = frame.details.as_object_mut() {
                    obj.insert("app_icon".into(), icon.metadata_json());
                }
            }
            let raw_for_complete = Arc::new(frame.clone());
            if let Some(decorated) = hud_render::decorate_live_capture(&frame, None) {
                frame.png = decorated;
            }
            (frame, raw_for_complete)
        });
        let Ok(mut state) = shared.state.lock() else {
            return;
        };
        state.capture_pending = false;
        state.expire();
        if state.accepts(generation) {
            state.last_capture_ms = Some(start.elapsed().as_millis());
            match prepared {
                Ok((frame, raw_for_complete)) => {
                    state.capture_succeeded(frame);
                    state.completing_frame = Some(raw_for_complete);
                }
                Err(error) => state.capture_failed(error),
            }
        }
        // Host-view heartbeat updates wake the worker to clear a hidden panel,
        // but are not capture ticks. Keep the requested interval anchored to
        // the prior capture start rather than treating every wake as permission
        // for another ScreenCaptureKit frame.
        let next = (start + Duration::from_millis(options.interval_ms))
            .max(Instant::now() + Duration::from_millis(20));
        wait_for_next_frame(shared, state, next, generation);
    }
}

pub(super) fn wait_for_next_frame(
    shared: &Shared,
    mut state: std::sync::MutexGuard<'_, State>,
    deadline: Instant,
    generation: u64,
) {
    loop {
        state.expire();
        if state.mode != Mode::Running
            || state.generation != generation
            || !state.presentation_allowed()
        {
            return;
        }
        let Some(wait) = deadline.checked_duration_since(Instant::now()) else {
            return;
        };
        state = shared
            .wake
            .wait_timeout(state, wait)
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
    }
}
