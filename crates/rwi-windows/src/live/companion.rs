//! Session-companion Live anti-stacking, same-window keepalive, and in-place hot-swap for Windows.
use super::*;

pub(super) fn slot_occupied(
    registry: &BTreeMap<u64, Weak<Shared>>,
    display_id: Option<u32>,
) -> bool {
    registry.values().any(|weak| {
        weak.upgrade().is_some_and(|shared| {
            shared
                .state
                .lock()
                .map(|mut state| {
                    state.expire();
                    state.options.companion
                        && state.mode != Mode::Stopped
                        && state.display.as_ref().map(|d| d.id) == display_id
                })
                .unwrap_or(false)
        })
    })
}

impl Session {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn follow_companion(
        &self,
        source: Arc<dyn SourceCapture>,
        duration_ms: u64,
    ) -> Result<std::result::Result<Value, Arc<dyn SourceCapture>>> {
        if source.pid() == std::process::id() {
            return Err(fault(
                "live_self_capture_excluded",
                "Select an application window, not an RWI Agent presenter.",
            ));
        }
        let mut switched = false;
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
                return Ok(Err(source));
            }
            if !s.options.companion {
                return Err(fault(
                    "manual_live_active",
                    "A manual Live preview is already active on this target.",
                ));
            }
            s.deadline = Instant::now() + Duration::from_millis(duration_ms);
            let same_window = s.source.pid() == source.pid()
                && !source.window_id().is_empty()
                && s.source.window_id() == source.window_id();
            if same_window {
                if s.mode == Mode::Completing {
                    s.mode = Mode::Running;
                    s.completing_since = None;
                    s.clear();
                    switched = true;
                }
            } else {
                s.source = source;
                s.options.additional_windows.clear();
                s.metadata = Value::Null;
                s.latest_panel_meta = None;
                s.completing_panel = None;
                s.completing_frame = None;
                s.completing_clean_rgb = None;
                s.completing_since = None;
                s.reset_source_recovery();
                s.clear();
                if matches!(s.mode, Mode::Completing | Mode::Recovering | Mode::Paused) {
                    s.mode = Mode::Running;
                    s.last_error = None;
                }
                switched = true;
            }
        }
        if switched {
            self.shared.wake.notify_all();
        }
        Ok(Ok(self.status()))
    }
}

impl Controls {
    pub(crate) fn control_companion_value(&self, action: LiveAction) -> Value {
        let is_companion = self
            .shared
            .state
            .lock()
            .map(|s| s.options.companion)
            .unwrap_or(false);
        if !is_companion {
            return json!({
                "ignored": true,
                "reason": "not_companion_session",
                "input_sent": false,
            });
        }
        self.control_value(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockSource {
        pid: u32,
        wid: String,
    }
    impl SourceCapture for MockSource {
        fn pid(&self) -> u32 {
            self.pid
        }
        fn window_id(&self) -> &str {
            &self.wid
        }
        fn capture(&self, _max_edge: u32) -> Result<CapturedPreview> {
            Err(fault("window_missing", "mock"))
        }
        fn check_display(&self, _display: Option<&PreviewDisplay>) -> Result<()> {
            Ok(())
        }
    }

    fn display(id: u32) -> PreviewDisplay {
        PreviewDisplay {
            id,
            device: format!("\\\\.\\DISPLAY{id}"),
            primary: id == 1,
            built_in: id == 1,
            uuid: None,
            bounds: [0.0, 0.0, 1920.0, 1080.0],
        }
    }

    fn start_test(companion: bool, display_id: u32, pid: u32, wid: &str) -> Result<Session> {
        let mut opts: LiveOptions =
            serde_json::from_value(json!({"display":{"id":display_id},"duration_ms":60_000}))
                .unwrap();
        opts.companion = companion;
        Session::start_with(
            Arc::new(MockSource {
                pid,
                wid: wid.into(),
            }),
            opts,
            Some(display(display_id)),
            Box::new(NoopPresenter),
        )
    }

    #[test]
    fn windows_companion_slot_blocks_second_companion_but_allows_manual() {
        let first = start_test(true, 91, 4001, "hwnd:100").unwrap();
        let dup = start_test(true, 91, 4002, "hwnd:200");
        assert_eq!(dup.err().unwrap().code, "companion_live_slot_occupied");

        // Manual session on the same display is still allowed.
        let manual = start_test(false, 91, 4003, "hwnd:300").unwrap();
        let ignored = manual.control_companion_value(LiveAction::Stop);
        assert_eq!(ignored["ignored"], true);
        assert!(manual.active());

        // Same-window follow extends deadline without bumping generation; cross-window hot-swaps.
        let before_gen = first.shared.state.lock().unwrap().generation;
        let same = Arc::new(MockSource {
            pid: 4001,
            wid: "hwnd:100".into(),
        });
        first.follow_companion(same, 240_000).unwrap().ok().unwrap();
        assert_eq!(first.shared.state.lock().unwrap().generation, before_gen);

        let other = Arc::new(MockSource {
            pid: 4002,
            wid: "hwnd:200".into(),
        });
        first
            .follow_companion(other, 240_000)
            .unwrap()
            .ok()
            .unwrap();
        assert!(first.shared.state.lock().unwrap().generation > before_gen);
        assert_eq!(first.shared.state.lock().unwrap().source.pid(), 4002);

        // Stopping companion via control_companion works and frees the slot.
        let stopped = first.control_companion_value(LiveAction::Stop);
        assert_eq!(stopped["status"], "stopped");
        drop(first);
        drop(manual);
    }
}
