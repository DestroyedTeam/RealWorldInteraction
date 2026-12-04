//! Context-owned Windows Live preview sessions, cached image export, and
//! optional non-activating Win32 topmost preview panel.
mod companion;
mod controls;
pub(crate) mod hud;
#[cfg(windows)]
pub(crate) mod native;
#[cfg(test)]
mod tests;
mod worker;

use rwi_core::{
    LiveAction, LiveOptions, LiveViewUpdate, Result, VisualCapture, fault,
    live_image::{LiveImageCursor, MAX_LIVE_IMAGE_BYTES},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Condvar, Mutex, OnceLock, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

pub(crate) const CAPACITY: usize = 4;
pub(super) const SOURCE_RECOVERY_ATTEMPTS: u8 = 8;
const SOURCE_RECOVERY_DELAY: Duration = Duration::from_secs(1);
pub(crate) const VIEW_LEASE: Duration = Duration::from_millis(1500);
pub(crate) const HOST_DESCRIPTION: &str = "Host_component_cached_image; Host_render_unattested";
pub(crate) const NATIVE_DESCRIPTION: &str = "RWI_Agent_native_nonactivating_panel";

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static SESSIONS: OnceLock<Mutex<BTreeMap<u64, Weak<Shared>>>> = OnceLock::new();

fn sessions() -> &'static Mutex<BTreeMap<u64, Weak<Shared>>> {
    SESSIONS.get_or_init(Mutex::default)
}

pub(crate) fn capability() -> Value {
    json!({
        "implemented": true,
        "ownership": "MCP_device_context",
        "source": "explicit_bound_window",
        "automatic_owner_inference": false,
        "explicit_additional_visual_windows": {
            "implemented": true,
            "max_sources": 3,
            "input_authority": false,
        },
        "presentation": "RWI_Agent_native_panel",
        "max_sessions": CAPACITY,
        "default_duration_ms": 120_000,
        "max_duration_ms": 600_000,
        "host_image_only": {
            "implemented": true,
            "viewer_display_required": false,
            "requires_host_view_binding": true,
            "native_overlay": false,
            "Host_render_attested": false,
        },
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct PreviewDisplay {
    pub id: u32,
    pub device: String,
    pub primary: bool,
    pub built_in: bool,
    pub uuid: Option<String>,
    pub bounds: [f64; 4],
}

pub(crate) struct CapturedPreview {
    pub visual: VisualCapture,
    pub panel_rgb: Vec<u8>,
    pub panel_size: [u32; 2],
    /// Clean undecorated HD RGB matching `visual.image_size` so `Mode::Completing` composites
    /// `✓ DONE` cleanly without double-ghosting a prior `LIVE`/`ACT` HUD pill.
    pub clean_visual_rgb: Option<Vec<u8>>,
}

pub(crate) trait SourceCapture: Send + Sync {
    fn pid(&self) -> u32;
    fn window_id(&self) -> &str {
        ""
    }
    fn capture(&self, max_edge: u32) -> Result<CapturedPreview>;
    fn check_display(&self, display: Option<&PreviewDisplay>) -> Result<()>;
}

pub(crate) trait PanelPresenter: Send {
    fn sync(
        &mut self,
        want_window: bool,
        frame: Option<(&[u8], [u32; 2])>,
        label: &str,
        display: Option<&PreviewDisplay>,
    ) -> std::result::Result<(bool, bool, Option<String>), Value>;
    fn shutdown(&mut self);
}

pub(crate) struct NoopPresenter;
impl PanelPresenter for NoopPresenter {
    fn sync(
        &mut self,
        _want_window: bool,
        _frame: Option<(&[u8], [u32; 2])>,
        _label: &str,
        _display: Option<&PreviewDisplay>,
    ) -> std::result::Result<(bool, bool, Option<String>), Value> {
        Ok((false, false, None))
    }
    fn shutdown(&mut self) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Running,
    Recovering,
    Paused,
    Hidden,
    Completing,
    Stopped,
}

pub(crate) struct ViewGate {
    pub id: String,
    pub sequence: u64,
    pub visible_until: Option<Instant>,
}
impl ViewGate {
    pub fn new(id: String) -> Self {
        Self {
            id,
            sequence: 0,
            visible_until: None,
        }
    }
    pub fn visible(&self, now: Instant) -> bool {
        self.visible_until.is_some_and(|until| now < until)
    }
    pub fn expire(&mut self, now: Instant) -> bool {
        if self.visible_until.is_some_and(|until| now >= until) {
            self.visible_until = None;
            true
        } else {
            false
        }
    }
    pub fn update(&mut self, update: &LiveViewUpdate, now: Instant) -> Result<bool> {
        update.validate()?;
        if update.view_id != self.id {
            return Err(fault(
                "live_view_mismatch",
                "The visibility event belongs to another preview generation.",
            ));
        }
        if update.sequence <= self.sequence {
            return Ok(false);
        }
        self.sequence = update.sequence;
        self.visible_until = update.visible.then_some(now + VIEW_LEASE);
        Ok(true)
    }
}

pub(crate) struct CachedFrame {
    pub(super) cursor: LiveImageCursor,
    pub(super) image: Arc<VisualCapture>,
    pub(super) received_at: Instant,
}
impl CachedFrame {
    fn new(generation: u64, sequence: u64, image: Arc<VisualCapture>) -> Option<Self> {
        let png = &image.png;
        let [w, h] = image.image_size;
        if png.len() < 24
            || png.len() > MAX_LIVE_IMAGE_BYTES
            || !png.starts_with(b"\x89PNG\r\n\x1a\n")
            || &png[12..16] != b"IHDR"
            || w == 0
            || h == 0
            || w > 2048
            || h > 2048
            || u32::from_be_bytes(png[16..20].try_into().ok()?) != w
            || u32::from_be_bytes(png[20..24].try_into().ok()?) != h
        {
            return None;
        }
        Some(Self {
            cursor: LiveImageCursor {
                generation,
                sequence,
            },
            image,
            received_at: Instant::now(),
        })
    }
}

pub(crate) struct State {
    pub(crate) source: Arc<dyn SourceCapture>,
    pub(crate) generation: u64,
    pub(crate) mode: Mode,
    pub(crate) options: LiveOptions,
    pub(crate) display: Option<PreviewDisplay>,
    pub(crate) deadline: Instant,
    pub(crate) latest_panel: Option<(Vec<u8>, [u32; 2])>,
    pub(crate) latest_panel_meta: Option<(String, u32, [f64; 4])>,
    pub(crate) completing_panel: Option<(Vec<u8>, [u32; 2])>,
    pub(crate) completing_frame: Option<Arc<VisualCapture>>,
    pub(crate) completing_clean_rgb: Option<(Vec<u8>, [u32; 2])>,
    pub(crate) completing_since: Option<Instant>,
    pub(crate) export_latest: Option<CachedFrame>,
    pub(crate) metadata: Value,
    pub(crate) captured: u64,
    pub(crate) presented: u64,
    pub(crate) capture_pending: bool,
    pub(crate) native_operation: Option<rwi_core::operation::Operation>,
    pub(crate) worker_done: bool,
    pub(crate) visible: bool,
    pub(crate) image_present: bool,
    pub(crate) window_id: Option<String>,
    pub(crate) last_capture_ms: Option<u128>,
    pub(crate) last_error: Option<String>,
    pub(crate) last_error_detail: Option<String>,
    pub(crate) source_retry_count: u8,
    pub(crate) source_retry_at: Option<Instant>,
    pub(crate) presenter_failure: Option<Value>,
    pub(crate) stop_reason: Option<String>,
    pub(crate) host_view: Option<ViewGate>,
}

impl State {
    fn reset_source_recovery(&mut self) {
        self.source_retry_count = 0;
        self.source_retry_at = None;
        self.last_error_detail = None;
    }
    pub(crate) fn capture_failed(&mut self, error: rwi_core::Fault) {
        if !matches!(self.mode, Mode::Running | Mode::Recovering) {
            return;
        }
        let temporary = matches!(
            error.code.as_str(),
            "window_missing"
                | "window_not_visible"
                | "visual_window_changed"
                | "window_epoch_changed"
                | "visual_display_changed"
        );
        self.last_error = Some(error.code);
        self.last_error_detail = Some(error.next_step);
        self.clear();
        if temporary {
            self.source_retry_count = self
                .source_retry_count
                .saturating_add(1)
                .min(SOURCE_RECOVERY_ATTEMPTS);
            if self.source_retry_count < SOURCE_RECOVERY_ATTEMPTS {
                self.mode = Mode::Recovering;
                self.source_retry_at = Some(Instant::now() + SOURCE_RECOVERY_DELAY);
                return;
            }
        }
        self.mode = Mode::Paused;
        self.source_retry_at = None;
    }
    pub(crate) fn source_retry_ready(&self, now: Instant) -> bool {
        self.mode != Mode::Recovering || self.source_retry_at.is_some_and(|at| now >= at)
    }
    pub(crate) fn capture_succeeded(&mut self, cap: CapturedPreview) {
        self.mode = Mode::Running;
        self.reset_source_recovery();
        let frame = cap.visual;
        self.metadata = json!({
            "window": frame.window,
            "title": frame.details["title"],
            "captured_unix_ms": frame.captured_unix_ms,
            "image_size": frame.image_size,
            "capture_backend": frame.details["capture_backend"],
            "additional_sources": frame.details["additional_sources"],
        });
        self.captured += 1;
        let meta = (
            frame.window.window.clone(),
            frame.window.pid,
            [
                f64::from(frame.source_rect.x),
                f64::from(frame.source_rect.y),
                f64::from(frame.source_rect.width),
                f64::from(frame.source_rect.height),
            ],
        );
        self.latest_panel_meta = Some(meta);
        let image_size = frame.image_size;
        let arc_frame = Arc::new(frame);
        self.completing_frame = Some(arc_frame.clone());
        self.completing_clean_rgb = cap.clean_visual_rgb.map(|rgb| (rgb, image_size));
        self.export_latest = CachedFrame::new(self.generation, self.captured, arc_frame);
        self.completing_panel = Some((cap.panel_rgb.clone(), cap.panel_size));
        if self.options.host_image_only {
            self.latest_panel = None;
            self.visible = false;
            self.image_present = false;
            self.window_id = None;
        } else {
            self.latest_panel = Some((cap.panel_rgb, cap.panel_size));
        }
        self.last_error = None;
    }
    pub(crate) fn clear(&mut self) {
        if let Some(op) = &self.native_operation {
            op.cancel();
        }
        self.generation = self.generation.wrapping_add(1);
        self.latest_panel = None;
        self.export_latest = None;
    }
    pub(crate) fn native_pending(&self) -> bool {
        self.native_operation
            .as_ref()
            .is_some_and(|op| op.status().native_call_pending)
    }
    pub(crate) fn stop(&mut self, reason: &str) {
        if self.mode == Mode::Stopped {
            return;
        }
        self.mode = Mode::Stopped;
        self.completing_since = None;
        self.completing_panel = None;
        self.completing_frame = None;
        self.completing_clean_rgb = None;
        self.source_retry_at = None;
        self.stop_reason = Some(reason.into());
        self.clear();
    }
    pub(crate) fn expire(&mut self) {
        if self
            .host_view
            .as_mut()
            .is_some_and(|v| v.expire(Instant::now()))
        {
            self.clear();
        }
        if self.mode == Mode::Completing
            && self.completing_since.is_none_or(|at| {
                rwi_pointer::live_hud::completion_progress(at, Instant::now()).is_none()
            })
        {
            self.stop("completed");
        }
        if self.mode != Mode::Stopped && Instant::now() >= self.deadline {
            self.stop("duration_expired");
        }
    }
    pub(crate) fn presentation_allowed(&self) -> bool {
        self.host_view
            .as_ref()
            .is_none_or(|v| v.visible(Instant::now()))
    }
    pub(crate) fn control(&mut self, action: LiveAction) {
        self.expire();
        match action {
            LiveAction::Pause
                if matches!(self.mode, Mode::Running | Mode::Recovering | Mode::Paused) =>
            {
                self.mode = Mode::Paused;
                self.last_error = None;
                self.reset_source_recovery();
                self.clear();
            }
            LiveAction::Hide if self.mode != Mode::Stopped => {
                self.mode = Mode::Hidden;
                self.completing_since = None;
                self.last_error = None;
                self.reset_source_recovery();
                self.clear();
            }
            LiveAction::Resume
                if matches!(self.mode, Mode::Paused | Mode::Recovering | Mode::Hidden) =>
            {
                self.mode = Mode::Running;
                self.last_error = None;
                self.reset_source_recovery();
                self.deadline = Instant::now() + Duration::from_millis(self.options.duration_ms);
                self.clear();
            }
            LiveAction::Complete if self.mode != Mode::Stopped => {
                if self.mode == Mode::Hidden
                    || !self.presentation_allowed()
                    || self.completing_panel.is_none()
                {
                    self.stop("completed");
                } else if self.mode != Mode::Completing {
                    self.mode = Mode::Completing;
                    self.completing_since = Some(Instant::now());
                    self.source_retry_at = None;
                    self.clear();
                }
            }
            LiveAction::Stop => self.stop("requested"),
            _ => (),
        }
    }
    pub(crate) fn accepts(&self, generation: u64) -> bool {
        matches!(self.mode, Mode::Running | Mode::Recovering)
            && self.presentation_allowed()
            && self.generation == generation
            && Instant::now() < self.deadline
    }
}

pub(crate) struct Shared {
    pub(crate) state: Mutex<State>,
    pub(crate) wake: Condvar,
}

pub(crate) struct Controls {
    pub(super) id: u64,
    pub(crate) shared: Arc<Shared>,
}

pub(crate) struct Session {
    controls: Arc<Controls>,
}
impl std::ops::Deref for Session {
    type Target = Controls;
    fn deref(&self) -> &Controls {
        &self.controls
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(mut s) = self.shared.state.lock() {
            s.stop("context_closed");
        }
        self.shared.wake.notify_all();
    }
}

impl Session {
    pub(crate) fn start_with(
        source: Arc<dyn SourceCapture>,
        options: LiveOptions,
        display: Option<PreviewDisplay>,
        presenter: Box<dyn PanelPresenter>,
    ) -> Result<Self> {
        options.validate()?;
        if source.pid() == std::process::id() {
            return Err(fault(
                "live_self_capture_excluded",
                "Select an application window, not an RWI Agent presenter.",
            ));
        }
        if !options.host_image_only && display.is_none() {
            return Err(fault(
                "live_display_missing",
                "Native previews need one explicit display.",
            ));
        }
        let mut registry = sessions()
            .lock()
            .map_err(|_| fault("live_state_unavailable", "Preview registry unavailable."))?;
        registry.retain(|_, weak| {
            weak.upgrade().is_some_and(|s| {
                s.state
                    .lock()
                    .map(|st| !(st.mode == Mode::Stopped && st.worker_done))
                    .unwrap_or(true)
            })
        });
        if registry.len() >= CAPACITY {
            return Err(fault(
                "live_capacity",
                "At most four active or draining preview sessions; stop an existing preview.",
            ));
        }
        if options.companion
            && !options.host_image_only
            && companion::slot_occupied(&registry, display.as_ref().map(|d| d.id))
        {
            return Err(fault(
                "companion_live_slot_occupied",
                "Another active session already owns the companion Live panel on this display.",
            ));
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                host_view: options.host_view_id.clone().map(ViewGate::new),
                source,
                generation: 1,
                mode: Mode::Running,
                deadline: Instant::now() + Duration::from_millis(options.duration_ms),
                options,
                display,
                latest_panel: None,
                latest_panel_meta: None,
                completing_panel: None,
                completing_frame: None,
                completing_clean_rgb: None,
                completing_since: None,
                export_latest: None,
                metadata: Value::Null,
                captured: 0,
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
        let worker_shared = shared.clone();
        std::thread::Builder::new()
            .name(format!("rwi-win-live-{id}"))
            .spawn(move || worker::run_worker(worker_shared, presenter))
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

    pub(crate) fn controller(&self) -> Arc<Controls> {
        self.controls.clone()
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn active(&self) -> bool {
        self.shared
            .state
            .lock()
            .map(|mut s| {
                s.expire();
                s.mode != Mode::Stopped
            })
            .unwrap_or(false)
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn set_source(&self, source: Arc<dyn SourceCapture>) {
        if source.pid() == std::process::id() {
            return;
        }
        if let Ok(mut s) = self.shared.state.lock() {
            s.expire();
            if s.mode != Mode::Stopped {
                s.source = source;
                s.options.additional_windows.clear();
                s.metadata = Value::Null;
                s.latest_panel_meta = None;
                s.completing_panel = None;
                s.completing_frame = None;
                s.completing_clean_rgb = None;
                s.reset_source_recovery();
                s.clear();
                if matches!(s.mode, Mode::Paused | Mode::Recovering)
                    && s.last_error.take().is_some()
                {
                    s.mode = Mode::Running;
                }
            }
        }
        self.shared.wake.notify_all();
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn source_failed(&self, error: String) {
        if let Ok(mut s) = self.shared.state.lock()
            && s.mode != Mode::Stopped
        {
            if s.mode != Mode::Hidden {
                s.mode = Mode::Paused;
            }
            s.reset_source_recovery();
            s.last_error = Some(error);
            s.clear();
        }
        self.shared.wake.notify_all();
    }
}
