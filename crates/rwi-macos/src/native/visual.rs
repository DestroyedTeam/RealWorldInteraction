//! Response-only exact-window visual capture. No AX tree, input frame or lease.
use super::*;
use crate::capture::offscreen_policy::{AxWindowSurface, CaptureTargetFacts, CaptureTargetPolicy};
use crate::catalog::WindowRecord;
use rwi_core::{
    VisualCapture, VisualFeedback, VisualOptions, VisualRect, lifecycle::WindowIdentity,
};
use serde_json::json;

pub(super) struct VisualWindow {
    pub(super) record: WindowRecord,
    pub(super) displays: Vec<Display>,
    pub(super) rect: Rect,
    pub(super) on_screen_inventory_match: bool,
}

/// A failed read is not AX absence or input authority. Only an exact AXWindows
/// read failure or a completed, unambiguous AX search can use fresh CG/SCK pixels.
/// CannotComplete (-25204) retains the bounded settle attempts in observe and
/// the original diagnostic; permissions, identity and action failures stay errors.
pub(super) fn ax_unavailable_for_visual(error: &Fault) -> bool {
    if error.code == "window_missing" {
        return error.diagnostic.as_ref().is_some_and(|d| {
            d["expected_window"].is_u64()
                && d["ax_descendants_checked"].is_u64()
                && d["ax_search_truncated"] == false
        });
    }
    error.code == "ax_attribute_unavailable"
        && error.diagnostic.as_ref().is_some_and(|d| {
            d["api"] == "AXUIElementCopyAttributeValue"
                && d["attribute"] == "AXWindows"
                && matches!(d["ax_error"].as_i64(), Some(-25204 | -25205 | -25212))
                && d["operation_kind"] == "read"
                && d["replay_allowed"] == false
        })
}

fn visual_only_consistency(ax_error: &Fault, attempts: u8, capture_ms: u64) -> serde_json::Value {
    json!({
        "scope":"last_observe", "visual_only":true, "window_context_stable":true,
        "pixel_semantic_atomic":false, "controls_source":"unavailable",
        "input_reference_available":false, "input_revalidation_required":true,
        "attempts":attempts, "capture_ms":capture_ms,
        "ax_coverage_after":{"complete":false,"reason":"ax_read_failed"},
        "ax_error":ax_error
    })
}

fn visual_only_scene(
    identity: Identity,
    capture: crate::capture::Capture,
    ax_error: &Fault,
) -> Scene {
    Scene {
        identity,
        assurance: "native-observed-exact-window; visual-only; AX unavailable; no input authority"
            .into(),
        binding: None,
        mutation_ready: false,
        blocked: None,
        image_size: capture.size,
        pixel_to_desktop: None,
        elements: Vec::new(),
        captured_unix_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        atomicity: format!(
            "non-atomic exact-window ScreenCaptureKit capture after AX failure {}; pre/post native session, process birth, window identity, bounds and display checks; no input frame",
            ax_error.code
        ),
        image_normalization: "ScreenCaptureKit native pixels -> straight RGBA PNG; original-size read-only artifact; no pixel-to-desktop input mapping".into(),
        png: capture.png,
    }
}

fn integer_visual_rect(rect: Rect) -> Result<VisualRect> {
    if !rect.valid() {
        return Err(fault(
            "visual_geometry_unknown",
            "The selected window has no usable visual rectangle.",
        ));
    }
    let values = [rect.x, rect.y, rect.w, rect.h];
    if values
        .iter()
        .any(|value| (value.round() - value).abs() > 0.001)
        || rect.x < f64::from(i32::MIN)
        || rect.y < f64::from(i32::MIN)
        || rect.x > f64::from(i32::MAX)
        || rect.y > f64::from(i32::MAX)
        || rect.w > f64::from(u32::MAX)
        || rect.h > f64::from(u32::MAX)
    {
        return Err(fault(
            "visual_geometry_fractional",
            "This visual channel requires integer macOS desktop-point bounds; no rounded coordinate mapping is substituted.",
        ));
    }
    let source = VisualRect {
        x: rect.x as i32,
        y: rect.y as i32,
        width: rect.w as u32,
        height: rect.h as u32,
    };
    source.validate()?;
    Ok(source)
}

fn process_birth(process: &str, pid: u32) -> Result<u64> {
    let mut parts = process.split(':');
    let parsed = parts.next().and_then(|value| value.parse::<u32>().ok());
    let seconds = parts.next().and_then(|value| value.parse::<u64>().ok());
    let micros = parts.next().and_then(|value| value.parse::<u64>().ok());
    if parsed != Some(pid)
        || parts.next().is_some()
        || micros.is_none_or(|value| value >= 1_000_000)
    {
        return Err(fault(
            "process_identity_unknown",
            "The pinned native process birth could not be represented for visual metadata.",
        ));
    }
    seconds
        .zip(micros)
        .and_then(|(seconds, micros)| seconds.checked_mul(1_000_000)?.checked_add(micros))
        .filter(|value| *value != 0)
        .ok_or_else(|| {
            fault(
                "process_identity_unknown",
                "The native process birth is invalid.",
            )
        })
}

// A response-only record is separate from input eligibility.
fn record_for_visual(
    identity: &Identity,
    window: &Window,
    process: String,
    displays: &[Display],
) -> Result<WindowRecord> {
    // Exact-window SCK capture owns its point/pixel scale. A containing display
    // is descriptive only here; absence must not invent one or grant input.
    // Native session, process, on-screen identity and pre/post topology guards
    // remain at the caller. Normal metadata/input still require valid mapping.
    WindowRecord::from_native(
        identity,
        window,
        process,
        containing_display(displays, window.rect),
    )
}

mod additional;
mod selection;

impl NativeMac {
    #[cfg(test)]
    pub(crate) fn fixture_for_live() -> Self {
        Self {
            pid: 1,
            window: 1,
            identity: Identity {
                host: "fixture".into(),
                guest: None,
                session: "fixture".into(),
                seat: "fixture".into(),
                desktop: "fixture".into(),
            },
            process: "1:1:1".into(),
            allow_input: false,
            semantic_only: false,
            capturer: Capturer::default(),
            hit_diagnostics: std::sync::Mutex::new(vec![]),
            dispatches: std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)),
            objects: std::sync::Mutex::new(super::objects::Objects::default()),
            last_observation: std::sync::Mutex::new(serde_json::Value::Null),
            text_effect: None,
            pointer_dispatch: None,
            keyboard_dispatch: None,
            window_geometry: std::sync::Mutex::new(Default::default()),
        }
    }
    /// Independent capture slot for a bounded local viewer; no input capability.
    pub(crate) fn visual_copy(&self) -> Result<Self> {
        if self.semantic_only {
            return Err(fault(
                "semantic_surface_has_no_pixels",
                "This logical AX dialog has no asserted visible surface. Keep visual selection separate.",
            ));
        }
        let copy = Self::with_shared_resources(
            self.pid,
            self.window,
            false,
            Capturer::default(),
            self.dispatches.clone(),
        )?;
        if copy.identity != self.identity || copy.process != self.process {
            return Err(fault(
                "session_or_process_changed",
                "Live source identity changed before subscription.",
            ));
        }
        copy.copy_sheet_surface_from(self);
        Ok(copy)
    }

    /// Give AX-incompatible windows a read-only original-pixel snapshot. The
    /// first and second CG inventory samples plus SCK's exact window/PID/rect
    /// check are independent of the failed AX lookup. No Binding, transform or
    /// controls are created, so neither this frame nor its image tiles can
    /// become an input reference.
    pub(super) fn observe_visual_only(&self, ax_error: &Fault, attempts: u8) -> Result<Scene> {
        operation::checkpoint("macos_visual_only_begin")?;
        let before = self.visual_window()?;
        let policy = CaptureTargetPolicy {
            on_screen_inventory_match: before.on_screen_inventory_match,
            ax_surface: AxWindowSurface::Unknown,
        };
        crate::capture::offscreen_policy::require_capture_safe(CaptureTargetFacts {
            window: self.window,
            pid: self.pid,
            on_screen_inventory_match: policy.on_screen_inventory_match,
            sck_is_on_screen: None,
            ax_surface: policy.ax_surface,
        })?;
        let phase = Instant::now();
        let capture = self
            .capturer
            .capture(self.pid, self.window, before.rect, policy)?;
        let capture_ms = phase.elapsed().as_millis() as u64;
        operation::checkpoint("macos_visual_only_post_capture")?;
        let after = self.visual_window()?;
        if !before.record.same_authoritative_observation(&after.record)
            || before.displays != after.displays
            || before.on_screen_inventory_match != after.on_screen_inventory_match
        {
            return Err(fault(
                "visual_window_changed",
                "Window identity, geometry or display topology changed during visual-only capture; discard this image.",
            ));
        }
        let occlusion = occlusion::inspect_window(self.window, self.pid, after.rect);
        if let Ok(mut saved) = self.last_observation.lock() {
            *saved = visual_only_consistency(ax_error, attempts, capture_ms);
            saved["capture_phases"] = capture.timings.details();
            if let Some(summary) = &occlusion {
                summary.apply_to(&mut saved);
            }
        }
        Ok(visual_only_scene(self.identity.clone(), capture, ax_error))
    }
    pub(super) fn visual_window(&self) -> Result<VisualWindow> {
        if console_identity()? != self.identity || process_epoch(self.pid)? != self.process {
            return Err(fault(
                "session_or_process_changed",
                "Visual capture requires the original macOS user/session and process birth.",
            ));
        }
        let displays = displays()?;
        let (window, on_screen_inventory_match) = selection::read(self.pid, self.window)?;
        let record = record_for_visual(&self.identity, &window, self.process.clone(), &displays)?;
        Ok(VisualWindow {
            record,
            displays,
            rect: window.rect,
            on_screen_inventory_match,
        })
    }

    pub(crate) fn visual_capture(&self, options: VisualOptions) -> Result<VisualCapture> {
        let mut chrome_env = occlusion::LiveChromeEnv::new();
        self.visual_capture_with_chrome_env(options, &mut chrome_env)
    }

    pub(crate) fn visual_capture_with_chrome_env(
        &self,
        options: VisualOptions,
        chrome_env: &mut occlusion::LiveChromeEnv,
    ) -> Result<VisualCapture> {
        if self.semantic_only {
            return Err(fault(
                "semantic_surface_has_no_pixels",
                "Select an independently discovered visible window for pixels; no AX-to-CG surrogate is inferred.",
            ));
        }
        options.validate()?;
        operation::checkpoint("macos_visual_begin")?;
        let before = self.visual_window()?;
        let source_rect = integer_visual_rect(before.rect)?;
        let before_feedback = crate::overlay::status_json();
        let (ax_surface, sheet_ax_probed) = match self.cached_or_probe_ax_surface(before.rect) {
            Ok(value) => value,
            Err(_) if !before.on_screen_inventory_match => (AxWindowSurface::Unknown, true),
            Err(error) => return Err(error),
        };
        let is_sheet = ax_surface.is_sheet();
        let policy = CaptureTargetPolicy {
            on_screen_inventory_match: before.on_screen_inventory_match,
            ax_surface,
        };
        crate::capture::offscreen_policy::require_capture_safe(CaptureTargetFacts {
            window: self.window,
            pid: self.pid,
            on_screen_inventory_match: policy.on_screen_inventory_match,
            sck_is_on_screen: None,
            ax_surface: policy.ax_surface,
        })?;
        let capture = self.capturer.capture_visual(
            self.pid,
            self.window,
            before.rect,
            options.max_edge,
            is_sheet,
            policy,
        )?;
        let captured_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        operation::checkpoint("macos_visual_post_capture")?;
        let after = self.visual_window()?;
        if !before.record.same_authoritative_observation(&after.record)
            || before.displays != after.displays
            || before.on_screen_inventory_match != after.on_screen_inventory_match
        {
            return Err(fault(
                "visual_window_changed",
                "Window identity, geometry or display topology changed during capture; discard this image.",
            ));
        }
        let image_size = capture.size;
        if image_size
            .iter()
            .any(|size| *size == 0 || *size > options.max_edge)
        {
            return Err(fault(
                "visual_output_budget",
                "ScreenCaptureKit output exceeds the requested bounded visual size.",
            ));
        }
        let after_feedback = crate::overlay::status_json();
        let sx = f64::from(source_rect.width) / f64::from(image_size[0]);
        let sy = f64::from(source_rect.height) / f64::from(image_size[1]);
        let mut details = json!({
            "capture_backend":"ScreenCaptureKit.SCScreenshotManager",
            "capture_phases":capture.timings.brief(), "source_space":"macos_desktop_points",
            "title": before.record.title, "display": before.record.display,
            "capture_scope": "exact_window_local", "containing_display_required": false,
            "on_screen_inventory_match": before.on_screen_inventory_match,
            "ax_window_surface": ax_surface.name(),
            "offscreen_capture_guard": "SCWindow.isOnScreen_checked_before_filter_creation",
            "native_record_scope": "exact ID/PID; offscreen record does not classify hidden/minimized",
            "ax_walk": false, "sheet_ax_probed": sheet_ax_probed, "input_authority": false, "frame_created": false,
            "selection_updated": false, "output_png_bytes": capture.png.len(),
        });
        if let Some(summary) =
            occlusion::inspect_window_with_env(self.window, self.pid, after.rect, chrome_env)
        {
            summary.apply_to(&mut details);
        }
        Ok(VisualCapture {
            identity: self.identity.clone(),
            window: WindowIdentity {
                window: before.record.window,
                pid: self.pid,
                process_created: process_birth(&self.process, self.pid)?,
                native_epoch: before.record.native_epoch,
            },
            source_rect,
            source_pixel_size: capture.native_size,
            image_size,
            visual_to_desktop: [
                sx,
                0.0,
                0.0,
                sy,
                f64::from(source_rect.x) + (sx - 1.0) / 2.0,
                f64::from(source_rect.y) + (sy - 1.0) / 2.0,
            ],
            captured_unix_ms,
            assurance: "native-observed-exact-window; no continuous window-birth attestation".into(),
            atomicity: "non-atomic ScreenCaptureKit exact-window capture; pre/post PID, process birth, bounds, title and display topology checks; separate panels are not included".into(),
            normalization: "macOS desktop-point source -> ScreenCaptureKit native pointPixelScale, bounded to max_edge -> straight RGBA PNG; response-only visual, not an input frame".into(),
            feedback: VisualFeedback {
                requested: options.feedback,
                suspension_ticket: None,
                exclusion: "The exact-window filter does not composite the separate RWI Agent feedback window; include does not promise a marker.".into(),
                before_copy: before_feedback,
                after_copy: after_feedback.clone(),
                after_release: after_feedback,
            },
            details,
            png: capture.png,
        })
    }
}

#[cfg(test)]
mod tests;
