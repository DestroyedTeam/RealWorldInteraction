//! Operator-host presentation of headless remote/VM Companion Live frames.
use super::*;
use rwi_core::{
    RemoteCompanionFrame, VisualFeedback, VisualFeedbackMode, VisualRect, lifecycle::WindowIdentity,
};

fn build_remote_capture(
    identity: rwi_core::Identity,
    frame: &RemoteCompanionFrame,
) -> VisualCapture {
    let [w, h] = frame.image_size;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    VisualCapture {
        identity,
        window: WindowIdentity {
            window: format!("remote:{}", frame.source_device),
            pid: 0,
            process_created: 0,
            native_epoch: "remote".into(),
        },
        source_rect: VisualRect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        },
        source_pixel_size: [w, h],
        image_size: [w, h],
        visual_to_desktop: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        captured_unix_ms: now_ms,
        assurance: "remote-companion-relay".into(),
        atomicity: "authenticated device-to-operator read-only PNG frame relay".into(),
        normalization: "pre-encoded bounded SDR PNG from remote device agent".into(),
        feedback: VisualFeedback {
            requested: VisualFeedbackMode::Exclude,
            suspension_ticket: None,
            exclusion: "remote-device-headless".into(),
            before_copy: Value::Null,
            after_copy: Value::Null,
            after_release: Value::Null,
        },
        details: json!({
            "remote_device": frame.source_device,
            "title": frame.title,
        }),
        png: frame.png.clone(),
    }
}

fn remote_metadata(frame: &RemoteCompanionFrame) -> Value {
    json!({
        "remote_device": frame.source_device,
        "title": frame.title,
        "image_size": frame.image_size,
        "window": {
            "window": format!("remote:{}", frame.source_device),
            "pid": 0,
        },
    })
}

fn remote_icon(frame: &RemoteCompanionFrame) -> Option<(String, String, Vec<u8>)> {
    Some((
        frame.app_icon_id.clone()?,
        frame.app_icon_label.clone().unwrap_or_default(),
        frame.app_icon_png.clone()?,
    ))
}

impl Controls {
    pub(crate) fn present_remote_companion(
        &self,
        identity: &rwi_core::Identity,
        frame: &RemoteCompanionFrame,
    ) -> Result<std::result::Result<Value, ()>> {
        let capture = Arc::new(build_remote_capture(identity.clone(), frame));
        let meta = remote_metadata(frame);
        let icon = remote_icon(frame);
        // Only walk process tree / call AppKit when `host_client_pid` actually changes (B4).
        let incoming_client_pid = frame.options.host_client_pid;
        let resolved_scope = {
            let needs_resolve = incoming_client_pid.is_some()
                && self
                    .shared
                    .state
                    .lock()
                    .ok()
                    .is_some_and(|s| s.host_scope.map(|(p, _)| p) != incoming_client_pid);
            needs_resolve.then(|| host_scope::init_host_scope(incoming_client_pid))
        };
        {
            let mut s = self
                .shared
                .state
                .lock()
                .map_err(|_| fault("live_state_unavailable", "Preview state unavailable."))?;
            s.expire();
            if s.mode == Mode::Stopped {
                if s.options.companion && s.stop_reason.as_deref() == Some("requested") {
                    return Err(fault(
                        "companion_live_user_dismissed",
                        "User closed the companion Live panel for this session.",
                    ));
                }
                return Ok(Err(()));
            }
            if !s.options.companion {
                return Err(fault(
                    "manual_live_active",
                    "A manual Live preview is already active on this target.",
                ));
            }
            s.deadline = Instant::now() + Duration::from_millis(frame.options.duration_ms);
            if let Some(next_scope) = resolved_scope {
                s.host_scope = next_scope;
            }
            s.options.pinned = frame.options.pinned;
            if !s.remote_feed {
                s.clear();
                s.remote_feed = true;
            }
            if matches!(s.mode, Mode::Completing | Mode::Recovering | Mode::Paused) {
                s.mode = Mode::Running;
                s.completing_since = None;
                s.last_error = None;
                s.reset_source_recovery();
            }
            s.metadata = meta;
            s.remote_app_icon = icon;
            s.captured += 1;
            s.completing_frame = Some(capture.clone());
            s.latest = Some(capture);
        }
        self.shared.wake.notify_all();
        Ok(Ok(self.status()))
    }
}

impl Session {
    pub(crate) fn present_remote_companion(
        &self,
        identity: &rwi_core::Identity,
        frame: &RemoteCompanionFrame,
    ) -> Result<std::result::Result<Value, ()>> {
        self.controls.present_remote_companion(identity, frame)
    }

    pub(crate) fn start_remote_companion(
        identity: rwi_core::Identity,
        mut frame: RemoteCompanionFrame,
    ) -> Result<Self> {
        frame.options.companion = true;
        frame.options.host_image_only = false;
        frame.options.host_view_id = None;
        frame.options.validate()?;
        if !INSTALLED.load(Ordering::Acquire) {
            return Err(fault(
                "live_presenter_unavailable",
                "The Agent main-thread presenter is not installed.",
            ));
        }
        let display = presentation_mode::preview_display(&frame.options, displays)?;
        let mut registry = sessions()
            .lock()
            .map_err(|_| fault("live_state_unavailable", "Preview registry unavailable."))?;
        registry.retain(|_, weak| {
            weak.upgrade().is_some_and(|s| {
                s.state
                    .lock()
                    .map(|s| !(s.mode == Mode::Stopped && s.worker_done))
                    .unwrap_or(true)
            })
        });
        if registry.len() >= CAPACITY {
            return Err(fault(
                "live_capacity",
                "At most four active or draining preview sessions; stop an existing preview.",
            ));
        }
        if companion::slot_occupied(&registry, display.as_ref().map(|d| d.id)) {
            return Err(fault(
                "companion_live_slot_occupied",
                "Another active session already owns the companion Live panel on this display.",
            ));
        }
        let capture = Arc::new(build_remote_capture(identity, &frame));
        let meta = remote_metadata(&frame);
        let icon = remote_icon(&frame);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let host_scope = host_scope::init_host_scope(frame.options.host_client_pid);
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                host_view: None,
                host_scope,
                source: None,
                remote_feed: true,
                remote_app_icon: icon,
                additional_sources: Vec::new(),
                generation: 1,
                mode: Mode::Running,
                deadline: Instant::now() + Duration::from_millis(frame.options.duration_ms),
                options: frame.options,
                display,
                latest: Some(capture.clone()),
                completing_frame: Some(capture),
                completing_since: None,
                export_latest: None,
                metadata: meta,
                captured: 1,
                presented: 0,
                capture_pending: false,
                native_operation: None,
                worker_done: false,
                visible: false,
                image_present: false,
                window_id: None,
                last_capture_ms: None,
                last_error: None,
                last_error_detail: None,
                source_retry_count: 0,
                source_retry_at: None,
                presenter_failure: None,
                stop_reason: None,
            }),
            wake: Condvar::new(),
        });
        let worker = shared.clone();
        std::thread::Builder::new()
            .name(format!("rwi-live-{id}"))
            .spawn(move || run(worker))
            .map_err(|_| {
                fault(
                    "live_worker_unavailable",
                    "Could not start the bounded preview worker.",
                )
            })?;
        registry.insert(id, Arc::downgrade(&shared));
        Ok(Self {
            controls: Arc::new(Controls { id, shared }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_test_png(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(rgb).unwrap();
        }
        out
    }

    fn sample_remote_frame(device: &str, title: &str) -> RemoteCompanionFrame {
        let mut opts: LiveOptions = serde_json::from_value(json!({"companion": true})).unwrap();
        opts.duration_ms = 120_000;
        RemoteCompanionFrame {
            source_device: device.into(),
            title: title.into(),
            image_size: [2, 2],
            png: encode_test_png(2, 2, &[12u8; 12]),
            app_icon_id: Some("win-calc-icon".into()),
            app_icon_label: Some("Calculator".into()),
            app_icon_png: Some(encode_test_png(1, 1, &[34, 56, 78])),
            options: opts,
        }
    }

    fn fixture_identity() -> rwi_core::Identity {
        serde_json::from_value(json!({
            "host": "mac-host", "guest": null, "session": "s", "seat": "s", "desktop": "d"
        }))
        .unwrap()
    }

    #[test]
    fn active_companion_hot_swaps_between_local_mac_and_remote_win11_frames() {
        let session = super::super::tests::session();
        {
            let mut s = session.shared.state.lock().unwrap();
            s.options.companion = true;
        }
        let id = fixture_identity();
        let frame = sample_remote_frame("win11-vm", "Calculator");
        let st = session
            .present_remote_companion(&id, &frame)
            .unwrap()
            .expect("hot-swap into remote mode");
        assert_eq!(st["session_id"], "live:999");
        assert_eq!(st["source"]["remote_device"], "win11-vm");
        assert_eq!(st["source"]["title"], "Calculator");
        {
            let s = session.shared.state.lock().unwrap();
            assert!(s.remote_feed);
            assert!(s.remote_app_icon.is_some());
            assert!(s.latest.is_some());
            assert!(s.completing_frame.is_some());
        }

        // Switching back to a local macOS window clears remote_feed on the same session_id.
        let mut local = NativeMac::fixture_for_live();
        local.pid = 777;
        local.window = 88;
        let back = session
            .follow_companion(local, 120_000)
            .unwrap()
            .ok()
            .expect("return to local");
        assert_eq!(back["session_id"], "live:999");
        {
            let s = session.shared.state.lock().unwrap();
            assert!(!s.remote_feed);
            assert!(s.remote_app_icon.is_none());
            assert_eq!(s.source.as_ref().unwrap().pid, 777);
        }

        // Manual session refuses remote companion frames.
        let manual = super::super::tests::session();
        assert_eq!(
            manual
                .present_remote_companion(&id, &frame)
                .unwrap_err()
                .code,
            "manual_live_active"
        );
    }
}
