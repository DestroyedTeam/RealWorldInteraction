//! Session-companion Live anti-stacking, same-window keepalive, and in-place hot-swap.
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
                    !state.options.host_image_only
                        && state.options.companion
                        && state.mode != Mode::Stopped
                        && state.display.as_ref().map(|d| d.id) == display_id
                })
                .unwrap_or(false)
        })
    })
}

impl Session {
    pub(crate) fn follow_companion(
        &self,
        source: NativeMac,
        duration_ms: u64,
    ) -> Result<std::result::Result<Value, NativeMac>> {
        if source.pid == std::process::id() {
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
                if s.options.companion
                    && !s.options.host_image_only
                    && s.stop_reason.as_deref() == Some("requested")
                {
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
            let same_window = !s.remote_feed
                && s.source
                    .as_ref()
                    .is_some_and(|cur| cur.pid == source.pid && cur.window == source.window);
            if same_window {
                if s.mode == Mode::Completing {
                    s.mode = Mode::Running;
                    s.completing_since = None;
                    s.clear();
                    switched = true;
                }
            } else {
                s.source = Some(Arc::new(source));
                s.remote_feed = false;
                s.remote_app_icon = None;
                s.additional_sources.clear();
                s.options.additional_windows.clear();
                s.metadata = Value::Null;
                s.completing_frame = None;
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
    pub(crate) fn refresh_companion_deadline_native(
        &self,
        source_target: &str,
        duration_ms: u64,
        host_client_pid: Option<u32>,
    ) -> Result<Option<Value>> {
        // Only walk process tree / call AppKit when `host_client_pid` actually changes (B4).
        let resolved_scope = {
            let needs_resolve = host_client_pid.is_some()
                && self
                    .shared
                    .state
                    .lock()
                    .ok()
                    .is_some_and(|s| s.host_scope.map(|(p, _)| p) != host_client_pid);
            needs_resolve.then(|| host_scope::init_host_scope(host_client_pid))
        };
        let mut s = self
            .shared
            .state
            .lock()
            .map_err(|_| fault("live_state_unavailable", "Preview state unavailable."))?;
        s.expire();
        if s.mode == Mode::Stopped {
            if s.options.companion
                && !s.options.host_image_only
                && s.stop_reason.as_deref() == Some("requested")
            {
                return Err(fault(
                    "companion_live_user_dismissed",
                    "User closed the companion Live panel for this session.",
                ));
            }
            return Ok(None);
        }
        if !s.options.companion {
            return Err(fault(
                "manual_live_active",
                "A manual Live preview is already active on this target.",
            ));
        }
        if s.remote_feed {
            return Ok(None);
        }
        let Some(src) = s.source.as_ref() else {
            return Ok(None);
        };
        // Exact attached window match ONLY (B2): context root targets (`bind_window` without
        // `:window:cgwindow:<id>`) MUST fall back to `companion_live_sync` so switching Window A ->
        // Window B inside the same context never locks Live onto stale Window A.
        let expected_suffix = format!(":window:cgwindow:{}", src.window);
        if !source_target.ends_with(&expected_suffix) {
            return Ok(None);
        }
        s.deadline = Instant::now() + Duration::from_millis(duration_ms);
        if let Some(next_scope) = resolved_scope {
            s.host_scope = next_scope;
        }
        if s.mode == Mode::Completing {
            s.mode = Mode::Running;
            s.completing_since = None;
            s.clear();
            drop(s);
            self.shared.wake.notify_all();
        } else {
            drop(s);
        }
        Ok(Some(self.status()))
    }

    pub(crate) fn control_companion_native(&self, action: LiveAction) -> Value {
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
        self.control_native(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn companion_session(display_id: u32, pid: u32, window: u32) -> Session {
        let session = super::super::tests::session();
        {
            let mut s = session.shared.state.lock().unwrap();
            s.options.companion = true;
            s.display.as_mut().unwrap().id = display_id;
            let mut src = NativeMac::fixture_for_live();
            src.pid = pid;
            src.window = window;
            s.source = Some(Arc::new(src));
        }
        session
    }

    #[test]
    fn companion_slot_guard_blocks_only_duplicate_companion_on_same_display() {
        let mut registry = BTreeMap::new();
        let active = companion_session(1, 100, 10);
        registry.insert(1, Arc::downgrade(&active.shared));
        assert!(slot_occupied(&registry, Some(1)));
        assert!(!slot_occupied(&registry, Some(2)));

        // Non-companion manual session never occupies the companion slot.
        let manual = super::super::tests::session();
        manual
            .shared
            .state
            .lock()
            .unwrap()
            .display
            .as_mut()
            .unwrap()
            .id = 2;
        registry.insert(2, Arc::downgrade(&manual.shared));
        assert!(!slot_occupied(&registry, Some(2)));

        // Stopped companion session frees the slot immediately.
        active.shared.state.lock().unwrap().stop("completed");
        assert!(!slot_occupied(&registry, Some(1)));
    }

    #[test]
    fn companion_follow_keeps_frame_on_same_window_and_hotswaps_on_switch() {
        let session = companion_session(1, 100, 10);
        let before_gen = session.shared.state.lock().unwrap().generation;

        let mut same = NativeMac::fixture_for_live();
        same.pid = 100;
        same.window = 10;
        let status = session
            .follow_companion(same, 240_000)
            .unwrap()
            .ok()
            .expect("active companion");
        assert_eq!(status["session_id"], "live:999");
        {
            let s = session.shared.state.lock().unwrap();
            assert_eq!(s.generation, before_gen, "same window must not clear frame");
            assert!(s.latest.is_some());
            assert!(
                s.deadline.saturating_duration_since(Instant::now()) > Duration::from_secs(200)
            );
        }

        // Switching to a different window hot-swaps in place and clears old metadata.
        let mut other = NativeMac::fixture_for_live();
        other.pid = 200;
        other.window = 20;
        let switched = session
            .follow_companion(other, 240_000)
            .unwrap()
            .ok()
            .expect("still active");
        assert_eq!(switched["session_id"], "live:999");
        {
            let s = session.shared.state.lock().unwrap();
            assert!(s.generation > before_gen);
            assert_eq!(s.source.as_ref().unwrap().pid, 200);
            assert_eq!(s.source.as_ref().unwrap().window, 20);
            assert!(s.latest.is_none());
            assert!(s.completing_frame.is_none());
            assert_eq!(s.mode, Mode::Running);
        }
    }

    #[test]
    fn companion_follow_wakes_completing_and_never_hijacks_manual_session() {
        let session = companion_session(1, 100, 10);
        {
            let mut s = session.shared.state.lock().unwrap();
            s.mode = Mode::Completing;
            s.completing_since = Some(Instant::now());
        }
        let mut same = NativeMac::fixture_for_live();
        same.pid = 100;
        same.window = 10;
        session
            .follow_companion(same, 120_000)
            .unwrap()
            .ok()
            .unwrap();
        assert_eq!(session.shared.state.lock().unwrap().mode, Mode::Running);

        let manual = super::super::tests::session();
        let err = match manual.follow_companion(NativeMac::fixture_for_live(), 120_000) {
            Err(e) => e,
            Ok(_) => panic!("manual session must reject companion follow"),
        };
        assert_eq!(err.code, "manual_live_active");

        let ignored = manual.control_companion_native(LiveAction::Stop);
        assert_eq!(ignored["ignored"], true);
        assert_eq!(manual.shared.state.lock().unwrap().mode, Mode::Running);

        // User-requested close ("requested") suppresses auto-reopen; idle "completed" allows wake.
        let closed_by_user = companion_session(1, 100, 10);
        closed_by_user
            .shared
            .state
            .lock()
            .unwrap()
            .stop("requested");
        let dismissed =
            match closed_by_user.follow_companion(NativeMac::fixture_for_live(), 120_000) {
                Err(e) => e,
                Ok(_) => panic!("user-closed companion panel must not auto-reopen"),
            };
        assert_eq!(dismissed.code, "companion_live_user_dismissed");

        // Stopping a headless remote source ("requested") never counts as user panel dismissal.
        let stopped_headless = companion_session(1, 100, 10);
        {
            let mut s = stopped_headless.shared.state.lock().unwrap();
            s.options.host_image_only = true;
            s.stop("requested");
        }
        assert!(
            stopped_headless
                .follow_companion(NativeMac::fixture_for_live(), 120_000)
                .unwrap()
                .is_err(),
            "headless relay stop must allow fresh restart without user-dismissal block"
        );

        let completed_idle = companion_session(1, 100, 10);
        completed_idle
            .shared
            .state
            .lock()
            .unwrap()
            .stop("completed");
        assert!(
            completed_idle
                .follow_companion(NativeMac::fixture_for_live(), 120_000)
                .unwrap()
                .is_err(),
            "idle-completed companion panel should allow fresh start on next op"
        );
    }

    #[test]
    fn refresh_deadline_requires_exact_attached_window_and_falls_back_on_root_bind_target() {
        let session = companion_session(1, 100, 10);
        // Context root target (bind_window without :window:cgwindow:<id>) must NOT hit fast path
        // so switching Window A -> Window B in one context always runs companion_live_sync (B2).
        assert!(
            session
                .refresh_companion_deadline_native("mac-host:m1:c1", 120_000, None)
                .unwrap()
                .is_none()
        );
        // Different attached window must also fall back to companion_live_sync.
        assert!(
            session
                .refresh_companion_deadline_native(
                    "mac-host:m1:c1:window:cgwindow:20",
                    120_000,
                    None
                )
                .unwrap()
                .is_none()
        );
        // Exact same attached window takes the lock-free fast path.
        let refreshed = session
            .refresh_companion_deadline_native("mac-host:m1:c1:window:cgwindow:10", 120_000, None)
            .unwrap()
            .expect("exact matching attached window should refresh fast");
        assert_eq!(refreshed["session_id"], "live:999");
    }
}
