//! Offline unit tests for Windows Live preview state machine and cached PNG export.
use super::*;
use rwi_core::{
    Identity, LiveController, VisualFeedback, VisualFeedbackMode, VisualRect,
    lifecycle::WindowIdentity,
    live_image::{LiveImageQuery, LiveImageReply},
};

struct FakeSource {
    pid: u32,
}

impl SourceCapture for FakeSource {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn capture(&self, _max_edge: u32) -> Result<CapturedPreview> {
        let rgb = vec![12, 34, 56];
        let png = rwi_imaging::encode_rgb([1, 1], &rgb)?;
        let visual = VisualCapture {
            identity: Identity {
                host: "win-test".into(),
                guest: None,
                session: "s1".into(),
                seat: "WinSta0".into(),
                desktop: "Default".into(),
            },
            window: WindowIdentity {
                window: "hwnd:100".into(),
                pid: self.pid,
                process_created: 1,
                native_epoch: "ep1".into(),
            },
            source_rect: VisualRect {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
            source_pixel_size: [1, 1],
            image_size: [1, 1],
            visual_to_desktop: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            captured_unix_ms: 1,
            assurance: "test".into(),
            atomicity: "test".into(),
            normalization: "test".into(),
            feedback: VisualFeedback {
                requested: VisualFeedbackMode::Exclude,
                suspension_ticket: None,
                exclusion: "test".into(),
                before_copy: json!({}),
                after_copy: json!({}),
                after_release: json!({}),
            },
            details: json!({"title": "Paint", "capture_backend": "test"}),
            png,
        };
        Ok(CapturedPreview {
            visual,
            panel_rgb: rgb.clone(),
            panel_size: [1, 1],
            clean_visual_rgb: Some(rgb),
        })
    }
    fn check_display(&self, _display: Option<&PreviewDisplay>) -> Result<()> {
        Ok(())
    }
}

#[test]
fn host_image_only_live_session_exports_cached_png_and_drains_on_stop() {
    assert_eq!(capability()["implemented"], true);
    let view_id = "a".repeat(32);
    let opts: LiveOptions = serde_json::from_value(json!({
        "host_image_only": true,
        "host_view_id": view_id,
        "interval_ms": 250,
        "duration_ms": 5000,
    }))
    .unwrap();
    let session = Session::start_with(
        Arc::new(FakeSource {
            pid: std::process::id().wrapping_add(77),
        }),
        opts,
        None,
        Box::new(NoopPresenter),
    )
    .unwrap();
    let ctrl = session.controller();
    let upd = ctrl
        .view_update(LiveViewUpdate {
            view_id: view_id.clone(),
            sequence: 1,
            visible: true,
        })
        .unwrap();
    assert_eq!(upd["accepted"], true);
    assert_eq!(upd["presentation_allowed"], true);

    let deadline = Instant::now() + Duration::from_secs(2);
    let first = loop {
        match ctrl.latest_image(LiveImageQuery {
            view_id: view_id.clone(),
            after: None,
        }) {
            Ok(LiveImageReply::Ready(img)) => break img,
            _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            other => panic!("expected Ready live image, got {other:?}"),
        }
    };
    assert_eq!(first.image.image_size, [1, 1]);
    let same = ctrl
        .latest_image(LiveImageQuery {
            view_id: view_id.clone(),
            after: Some(first.cursor),
        })
        .unwrap();
    assert!(matches!(same, LiveImageReply::Unchanged(c) if c == first.cursor));

    let stopped = ctrl.control(LiveAction::Stop).unwrap();
    assert_eq!(stopped["status"], "stopped");
    assert_eq!(stopped["stop_completion"]["state"], "drained");
    assert_eq!(stopped["worker_done"], true);
}

#[test]
fn live_rejects_self_pid_and_missing_native_display() {
    let opts_self: LiveOptions = serde_json::from_value(json!({
        "host_image_only": true,
        "host_view_id": "b".repeat(32),
    }))
    .unwrap();
    let err = Session::start_with(
        Arc::new(FakeSource {
            pid: std::process::id(),
        }),
        opts_self,
        None,
        Box::new(NoopPresenter),
    )
    .err()
    .unwrap();
    assert_eq!(err.code, "live_self_capture_excluded");

    let opts_unvalidated: LiveOptions = serde_json::from_value(json!({"display": null})).unwrap();
    let err_unval = Session::start_with(
        Arc::new(FakeSource {
            pid: std::process::id().wrapping_add(99),
        }),
        opts_unvalidated,
        None,
        Box::new(NoopPresenter),
    )
    .err()
    .unwrap();
    assert_eq!(err_unval.code, "invalid_live_presentation");

    let opts_native: LiveOptions =
        serde_json::from_value(json!({"display": {"built_in": true}})).unwrap();
    let err2 = Session::start_with(
        Arc::new(FakeSource {
            pid: std::process::id().wrapping_add(99),
        }),
        opts_native,
        None,
        Box::new(NoopPresenter),
    )
    .err()
    .unwrap();
    assert_eq!(err2.code, "live_display_missing");
}

#[test]
fn live_complete_plays_bounded_animation_and_stops_with_completed_reason() {
    let opts: LiveOptions = serde_json::from_value(json!({
        "display": {"id": 1},
        "interval_ms": 250,
        "duration_ms": 30_000,
    }))
    .unwrap();
    let display = PreviewDisplay {
        id: 1,
        device: "DISPLAY1".into(),
        primary: true,
        built_in: true,
        uuid: None,
        bounds: [0.0, 0.0, 1920.0, 1080.0],
    };
    let session = Session::start_with(
        Arc::new(FakeSource {
            pid: std::process::id().wrapping_add(8),
        }),
        opts,
        Some(display),
        Box::new(NoopPresenter),
    )
    .unwrap();
    let ctrl = session.controller();
    let deadline = Instant::now() + Duration::from_secs(2);
    while ctrl.status()["frames_captured"].as_u64().unwrap_or(0) == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(15));
    }
    let done = ctrl.control(LiveAction::Complete).unwrap();
    assert_eq!(done["status"], "stopped");
    assert_eq!(done["stop_reason"], "completed");
    assert_eq!(done["worker_done"], true);
    let state = session.shared.state.lock().unwrap();
    assert!(state.completing_clean_rgb.is_none());
}
