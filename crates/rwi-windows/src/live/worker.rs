//! Bounded background worker loop for Windows Live preview sessions.
use super::{Mode, PanelPresenter, Shared};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) fn run_worker(shared: Arc<Shared>, mut presenter: Box<dyn PanelPresenter>) {
    loop {
        let (source, generation, max_edge, interval_ms, should_capture, want_window, label, disp) = {
            let Ok(mut s) = shared.state.lock() else {
                break;
            };
            s.expire();
            if s.mode == Mode::Stopped {
                break;
            }
            let now = Instant::now();
            let allowed = s.presentation_allowed();
            let should_capture = matches!(s.mode, Mode::Running | Mode::Recovering)
                && allowed
                && s.source_retry_ready(now);
            let want_window = !s.options.host_image_only
                && allowed
                && matches!(
                    s.mode,
                    Mode::Running | Mode::Recovering | Mode::Paused | Mode::Completing
                );
            if should_capture {
                s.capture_pending = true;
            }
            (
                s.source.clone(),
                s.generation,
                s.options.max_edge,
                s.options.interval_ms,
                should_capture,
                want_window,
                s.options.label.clone(),
                s.display.clone(),
            )
        };

        if should_capture {
            let Ok(op) = rwi_core::operation::Registry::default().begin(None) else {
                if let Ok(mut s) = shared.state.lock() {
                    s.capture_pending = false;
                    s.last_error = Some("operation_unavailable".into());
                    s.stop("operation_unavailable");
                }
                break;
            };
            if let Ok(mut s) = shared.state.lock() {
                s.native_operation = Some(op.clone());
            }
            let started = Instant::now();
            let cap_res = rwi_core::operation::run(&op, || {
                source.check_display(disp.as_ref())?;
                source.capture(max_edge)
            });
            op.finish();
            let elapsed_ms = started.elapsed().as_millis();
            if let Ok(mut s) = shared.state.lock() {
                s.capture_pending = false;
                s.native_operation = None;
                s.last_capture_ms = Some(elapsed_ms);
                s.expire();
                if s.accepts(generation) {
                    match cap_res {
                        Ok(cap) => s.capture_succeeded(cap),
                        Err(err) if err.code == "live_display_changed" => {
                            s.last_error = Some(err.code);
                            s.last_error_detail = Some(err.next_step);
                            s.stop("display_changed");
                        }
                        Err(err) => s.capture_failed(err),
                    }
                }
            }
        }

        let (panel_input, completing_active) = {
            let Ok(mut s) = shared.state.lock() else {
                break;
            };
            s.expire();
            if s.mode == Mode::Stopped {
                break;
            }
            let completing = s.mode == Mode::Completing;
            let meta = s.latest_panel_meta.clone();
            let completing_rgb = if completing && s.presentation_allowed() {
                let progress = s
                    .completing_since
                    .and_then(|at| rwi_pointer::live_hud::completion_progress(at, Instant::now()));
                let out = match (progress, s.completing_panel.as_ref(), meta.as_ref()) {
                    (Some(t), Some((rgb, sz)), Some((win, pid, rect))) => Some((
                        super::hud::decorate_panel_rgb(rgb, *sz, win, *pid, *rect, Some(t)),
                        *sz,
                    )),
                    _ => None,
                };
                if let (Some(t), Some(base), Some((win, pid, rect))) =
                    (progress, s.completing_frame.as_ref(), meta.as_ref())
                {
                    let clean_source = s
                        .completing_clean_rgb
                        .as_ref()
                        .map(|(rgb, sz)| (rgb.as_slice(), *sz));
                    let decoded_fallback = if clean_source.is_none() {
                        rwi_imaging::decode_original(&base.png).ok()
                    } else {
                        None
                    };
                    let base_pixels = clean_source.or_else(|| {
                        decoded_fallback
                            .as_ref()
                            .map(|r| (r.rgb.as_slice(), r.size))
                    });
                    if let Some((base_rgb, base_sz)) = base_pixels {
                        let hd_rgb = super::hud::decorate_panel_rgb(
                            base_rgb,
                            base_sz,
                            win,
                            *pid,
                            *rect,
                            Some(t),
                        );
                        if let Ok(png) = rwi_imaging::encode_rgb(base_sz, &hd_rgb) {
                            let mut next = (**base).clone();
                            next.image_size = base_sz;
                            next.png = png;
                            s.captured += 1;
                            s.export_latest =
                                super::CachedFrame::new(s.generation, s.captured, Arc::new(next));
                        }
                    }
                }
                out
            } else {
                None
            };
            let input = if s.options.host_image_only {
                None
            } else {
                let frame = if completing_rgb.is_some() {
                    completing_rgb
                } else if s.mode == Mode::Running && s.presentation_allowed() {
                    match (s.latest_panel.as_ref(), meta) {
                        (Some((rgb, sz)), Some((win, pid, rect))) => Some((
                            super::hud::decorate_panel_rgb(rgb, *sz, &win, pid, rect, None),
                            *sz,
                        )),
                        (Some(raw), None) => Some(raw.clone()),
                        _ => None,
                    }
                } else {
                    None
                };
                Some((
                    want_window && s.mode != Mode::Stopped && s.presentation_allowed(),
                    frame,
                ))
            };
            (input, completing)
        };

        if let Some((show_win, frame_opt)) = panel_input {
            let sync_res = presenter.sync(
                show_win,
                frame_opt.as_ref().map(|(b, sz)| (b.as_slice(), *sz)),
                &label,
                disp.as_ref(),
            );
            if let Ok(mut s) = shared.state.lock() {
                match sync_res {
                    Ok((vis, img, wid)) => {
                        if img && !s.image_present {
                            s.presented += 1;
                        } else if img && frame_opt.is_some() {
                            s.presented = s.presented.max(s.captured);
                        }
                        s.visible = vis;
                        s.image_present = img;
                        s.window_id = wid;
                    }
                    Err(failure) => {
                        s.presenter_failure = Some(failure);
                        s.visible = false;
                        s.image_present = false;
                        s.stop("presenter_failed");
                    }
                }
            }
        }

        shared.wake.notify_all();

        let Ok(mut s) = shared.state.lock() else {
            break;
        };
        s.expire();
        if s.mode == Mode::Stopped {
            break;
        }
        let wait = if completing_active {
            Duration::from_millis(40)
        } else {
            Duration::from_millis(interval_ms)
        }
        .min(s.deadline.saturating_duration_since(Instant::now()));
        let _ = shared.wake.wait_timeout(s, wait);
    }

    presenter.shutdown();
    if let Ok(mut s) = shared.state.lock() {
        s.capture_pending = false;
        s.native_operation = None;
        s.visible = false;
        s.image_present = false;
        s.window_id = None;
        s.worker_done = true;
    }
    shared.wake.notify_all();
}
