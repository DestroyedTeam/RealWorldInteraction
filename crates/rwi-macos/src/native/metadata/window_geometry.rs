//! Native macOS `AXSize` resize, sheet classification, and shared window-geometry
//! safety helpers (`RWI-PROP-20261208-003`, hardened by `AUDIT-20261208-002` B2/B4).
//!
//! Strict safety invariants:
//! - Zero-pre-IPC WeChat/WeCom & executable-path exclusion before any `AXUIElementCreateApplication`.
//! - Enforces `allow_input`, `AXIsProcessTrusted()`, `console_identity()`, `process_epoch()`,
//!   `!semantic_only`, and `authorized_display` before every write.
//! - Resolves bound windows strictly via `_AXUIElementGetWindow == Some(self.window)`.
//! - Reads real `NSScreen.visibleFrame` work area (notch & Dock aware); never enters native FullScreen Space.
mod state_ops;

use super::window_geometry_policy::{
    StatePlan, check_authorized_display_policy_for_bound, check_process_allowed_for_geometry,
    classify_sheet_attr_read, classify_sheet_probe_error, display_for_window, fallback_work_area,
    plan_window_state, rect_matches_work_area, state_transition_settled,
    validate_resize_window_state, validate_resize_within_bounds, visible_frame_to_cg_top_left,
};
use super::*;
use crate::capture::offscreen_policy::AxWindowSurface;
use core_foundation::{base::TCFType, boolean::CFBoolean, string::CFString};
use core_graphics::{
    display::CGDisplay,
    geometry::{CGPoint, CGSize},
};
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSRect, NSString};
use rwi_core::{WindowSize, WindowStateAction};
use serde_json::{Value, json};

const MAX_AX_WINDOWS_SCAN: usize = 128;

#[derive(Default)]
pub(in crate::native) struct WindowGeometryState {
    pub(super) pre_maximize_rect: Option<Rect>,
    pub(super) sheet_surface: Option<bool>,
    pub(super) window_surface: Option<AxWindowSurface>,
    pub(super) authorized_display: Option<crate::catalog::AuthorizedDisplay>,
    pub(super) bound_display_id: Option<u32>,
}

pub(super) fn ax_element_window_surface(element: &Cf) -> Result<AxWindowSurface> {
    let read_opt = |attr: &str| -> Result<Option<String>> {
        classify_sheet_attr_read(
            attr,
            element.attr(attr).and_then(|val| val.string().map(Some)),
        )
    };
    let role = read_opt("AXRole")?;
    let subrole = read_opt("AXSubrole")?;
    Ok(AxWindowSurface::classify(
        role.as_deref(),
        subrole.as_deref(),
    ))
}

#[cfg(test)]
pub(super) fn ax_element_is_sheet_strict(element: &Cf) -> Result<bool> {
    Ok(matches!(
        ax_element_window_surface(element)?,
        AxWindowSurface::Sheet
    ))
}

fn rect_json(r: Rect) -> Value {
    json!({"x": r.x, "y": r.y, "width": r.w, "height": r.h})
}

fn read_ax_minimized(window: &Cf) -> Result<bool> {
    match window.attr("AXMinimized") {
        Ok(val) => val.boolean().ok_or_else(|| {
            fault(
                "window_state_unreadable",
                "Native AXMinimized attribute was not a boolean.",
            )
        }),
        Err(err) if ffi::attribute_is_absent(&err, "AXMinimized") => Ok(false),
        Err(err) => Err(err),
    }
}

fn ns_screen_visible_frame_cg(display: &Display) -> Option<Rect> {
    objc2::rc::autoreleasepool(|_| {
        let screen_class = AnyClass::get(c"NSScreen")?;
        let primary_height = CGDisplay::main().bounds().size.height;
        let key = NSString::from_str("NSScreenNumber");
        unsafe {
            let screens: Option<Retained<AnyObject>> = msg_send![screen_class, screens];
            let screens = screens?;
            let count: usize = msg_send![&*screens, count];
            for idx in 0..count {
                let screen: *mut AnyObject = msg_send![&*screens, objectAtIndex: idx];
                if screen.is_null() {
                    continue;
                }
                let desc: *mut AnyObject = msg_send![screen, deviceDescription];
                if desc.is_null() {
                    continue;
                }
                let number: *mut AnyObject = msg_send![desc, objectForKey: &*key];
                if number.is_null() {
                    continue;
                }
                let screen_id: u32 = msg_send![number, unsignedIntValue];
                if screen_id == display.id {
                    let frame: NSRect = msg_send![screen, visibleFrame];
                    return visible_frame_to_cg_top_left(
                        primary_height,
                        frame.origin.x,
                        frame.origin.y,
                        frame.size.width,
                        frame.size.height,
                        display.rect,
                    );
                }
            }
        }
        None
    })
}

fn work_area_for_display(display: &Display) -> Result<Rect> {
    if let Some(visible) = ns_screen_visible_frame_cg(display) {
        return Ok(visible);
    }
    fallback_work_area(display.rect)
}

fn set_ax_point(window: &Cf, point: CGPoint) -> Result<()> {
    let value = unsafe { Cf::owned(ffi::AXValueCreate(1, (&point as *const CGPoint).cast()))? };
    let attr = CFString::new("AXPosition");
    let status = unsafe {
        ffi::AXUIElementSetAttributeValue(window.0, attr.as_concrete_TypeRef().cast(), value.0)
    };
    if status != 0 {
        return Err(fault(
            "window_move_failed",
            &format!("Native AXPosition write returned AXError {status}."),
        ));
    }
    Ok(())
}

fn set_ax_size(window: &Cf, size: CGSize) -> Result<()> {
    let value = unsafe { Cf::owned(ffi::AXValueCreate(2, (&size as *const CGSize).cast()))? };
    let attr = CFString::new("AXSize");
    let status = unsafe {
        ffi::AXUIElementSetAttributeValue(window.0, attr.as_concrete_TypeRef().cast(), value.0)
    };
    if status != 0 {
        return Err(fault(
            "window_resize_failed",
            &format!("Native AXSize write returned AXError {status}."),
        ));
    }
    Ok(())
}

fn set_ax_minimized(window: &Cf, minimized: bool) -> Result<()> {
    let attr = CFString::new("AXMinimized");
    let val = if minimized {
        CFBoolean::true_value()
    } else {
        CFBoolean::false_value()
    };
    let status = unsafe {
        ffi::AXUIElementSetAttributeValue(
            window.0,
            attr.as_concrete_TypeRef().cast(),
            val.as_concrete_TypeRef().cast(),
        )
    };
    if status != 0 {
        return Err(fault(
            "window_state_failed",
            &format!("Native AXMinimized write returned AXError {status}."),
        ));
    }
    Ok(())
}

impl NativeMac {
    pub(crate) fn set_authorized_display(
        &self,
        authorized: Option<crate::catalog::AuthorizedDisplay>,
    ) {
        if let Ok(mut state) = self.window_geometry.lock() {
            state.authorized_display = authorized;
        }
    }

    pub(crate) fn set_bound_display_id(&self, display_id: Option<u32>) {
        if let Ok(mut state) = self.window_geometry.lock() {
            state.bound_display_id = display_id;
        }
    }

    pub(in crate::native) fn record_sheet_surface(&self, is_sheet: bool) {
        if let Ok(mut state) = self.window_geometry.lock() {
            state.sheet_surface = Some(is_sheet);
            if is_sheet {
                state.window_surface = Some(AxWindowSurface::Sheet);
            }
        }
    }

    pub(in crate::native) fn record_window_surface(&self, surface: AxWindowSurface) {
        if let Ok(mut state) = self.window_geometry.lock() {
            state.window_surface = Some(surface);
            state.sheet_surface = Some(matches!(surface, AxWindowSurface::Sheet));
        }
    }

    pub(in crate::native) fn copy_sheet_surface_from(&self, other: &NativeMac) {
        let (sheet, surface) = other
            .window_geometry
            .lock()
            .ok()
            .map(|s| (s.sheet_surface, s.window_surface))
            .unwrap_or((None, None));
        if let Some(is_sheet) = sheet
            && let Ok(mut state) = self.window_geometry.lock()
        {
            state.sheet_surface = Some(is_sheet);
        }
        if let Some(surface) = surface
            && let Ok(mut state) = self.window_geometry.lock()
        {
            state.window_surface = Some(surface);
        }
    }

    fn require_process_not_excluded(&self, owner_name: Option<&str>) -> Result<()> {
        let exec_path = chromium_ax::process_executable_path(self.pid);
        let (bundle_id, localized_name) =
            crate::native::app_icon::process_identity_for_pid(self.pid);
        check_process_allowed_for_geometry(
            exec_path.as_deref(),
            bundle_id.as_deref(),
            localized_name.as_deref(),
            owner_name,
        )
    }

    fn verify_live_session_and_process(&self) -> Result<()> {
        if console_identity()? != self.identity || process_epoch(self.pid)? != self.process {
            return Err(fault(
                "session_or_process_changed",
                "Pinned macOS session or process instance changed; rebind explicitly.",
            ));
        }
        Ok(())
    }

    fn authorize_geometry_mutation(&self, owner_name: Option<&str>) -> Result<()> {
        self.require_process_not_excluded(owner_name)?;
        if !self.allow_input {
            return Err(fault(
                "input_not_enabled",
                "Window geometry mutation requires explicit input enablement.",
            ));
        }
        if unsafe { ffi::AXIsProcessTrusted() } == 0 {
            return Err(fault(
                "accessibility_permission_missing",
                "Accessibility permission is required for window geometry management.",
            ));
        }
        if self.semantic_only {
            return Err(fault(
                "semantic_action_required",
                "Window resize and state transitions are not supported on semantic-only surfaces.",
            ));
        }
        self.verify_live_session_and_process()
    }

    fn check_authorized_display(&self, display: Option<&Display>) -> Result<()> {
        let (auth, bound_display_id) = self
            .window_geometry
            .lock()
            .ok()
            .map(|s| (s.authorized_display, s.bound_display_id))
            .unwrap_or((None, None));
        check_authorized_display_policy_for_bound(auth, display, bound_display_id)
    }

    /// Strict exact-window AX lookup via `_AXUIElementGetWindow == Some(self.window)`.
    /// Never uses geometric single-candidate fallback before writes.
    fn resolve_exact_ax_window(&self, application: &Cf) -> Result<Cf> {
        let windows_val = application.attr("AXWindows")?;
        let ax_windows = unsafe { ffi::array(windows_val.0, MAX_AX_WINDOWS_SCAN)? };
        let mut matched: Option<Cf> = None;
        for candidate in ax_windows {
            // AXUIElementSetMessagingTimeout does not inherit from application to child refs;
            // bound every candidate probe before querying `_AXUIElementGetWindow` (`C1`).
            unsafe {
                ffi::AXUIElementSetMessagingTimeout(candidate.0, 1.0);
            }
            if ffi::window_number_for_ax_element(&candidate) == Some(self.window) {
                if matched.is_some() {
                    return Err(fault(
                        "window_binding_ambiguous",
                        "Multiple AXWindows matched the pinned CGWindowID.",
                    ));
                }
                matched = Some(candidate);
            }
        }
        matched.ok_or_else(|| {
            fault(
                "window_binding_ambiguous",
                "No AXWindow matched exact pinned CGWindowID via _AXUIElementGetWindow; refusing geometric fallback.",
            )
        })
    }

    /// Bind-time authoritative sheet classification after zero-pre-IPC WeChat exclusion.
    /// Caches definitive `Some(bool)` so subsequent `capture_visual`/`wait_for(visual)`
    /// polls emit zero AX IPC.
    pub(crate) fn probe_sheet_surface_on_bind(&self, owner_name: Option<&str>) -> Result<()> {
        self.require_process_not_excluded(owner_name)?;
        if self.semantic_only || unsafe { ffi::AXIsProcessTrusted() } == 0 {
            return Ok(());
        }
        let Ok(application) =
            (unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32)) })
        else {
            return Ok(());
        };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 0.25);
        }
        if let Ok(rect) = self.window_frame()
            && let Ok(window) = self.resolve_window_element(&application, rect)
        {
            unsafe {
                ffi::AXUIElementSetMessagingTimeout(window.0, 0.25);
            }
            if let Ok(surface) = ax_element_window_surface(&window) {
                self.record_window_surface(surface);
            }
        }
        Ok(())
    }

    /// Return the cached/classified AX window role for the pinned window. On a
    /// warm bind/metadata cache this performs zero AX IPC. Cold-path timeouts and
    /// malformed attributes fail closed; only a cleanly proven absent window maps
    /// to `Unknown` (which can still capture only when both on-screen proofs pass).
    pub(crate) fn cached_or_probe_ax_surface(&self, rect: Rect) -> Result<(AxWindowSurface, bool)> {
        if let Ok(state) = self.window_geometry.lock()
            && let Some(cached) = state.window_surface
        {
            return Ok((cached, false));
        }
        self.require_process_not_excluded(None)?;
        if unsafe { ffi::AXIsProcessTrusted() } == 0 {
            return Ok((AxWindowSurface::Unknown, false));
        }
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 0.25);
        }
        match self.resolve_window_element(&application, rect) {
            Ok(window) => {
                unsafe {
                    ffi::AXUIElementSetMessagingTimeout(window.0, 0.25);
                }
                let surface = ax_element_window_surface(&window).map_err(|err| {
                    fault(
                        "sheet_classification_unavailable",
                        &format!(
                            "Unable to read AXRole/AXSubrole before visual capture ({}): refusing silent parent-window fallback.",
                            err.code
                        ),
                    )
                })?;
                self.record_window_surface(surface);
                Ok((surface, true))
            }
            Err(err) => {
                let _is_sheet = classify_sheet_probe_error(&err)?;
                self.record_window_surface(AxWindowSurface::Unknown);
                Ok((AxWindowSurface::Unknown, true))
            }
        }
    }

    /// Returns `(is_sheet, ax_probed)`. On warm cache hit (bind/observe/live_family),
    /// returns `Ok((cached, false))` with ZERO AX IPC. On cold path, runs zero-pre-IPC
    /// WeChat exclusion first and fails closed on real AX timeouts/errors instead of
    /// silently degrading an `AXSheet` to parent-window capture.
    #[cfg(test)]
    pub(crate) fn cached_or_probe_is_ax_sheet(&self) -> Result<(bool, bool)> {
        if let Ok(state) = self.window_geometry.lock()
            && let Some(cached) = state.sheet_surface
        {
            return Ok((cached, false));
        }
        self.require_process_not_excluded(None)?;
        if unsafe { ffi::AXIsProcessTrusted() } == 0 {
            return Ok((false, false));
        }
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 0.25);
        }
        let rect = self.window_frame()?;
        match self.resolve_window_element(&application, rect) {
            Ok(window) => {
                unsafe {
                    ffi::AXUIElementSetMessagingTimeout(window.0, 0.25);
                }
                let is_sheet = ax_element_is_sheet_strict(&window).map_err(|err| {
                    fault(
                        "sheet_classification_unavailable",
                        &format!(
                            "Unable to read AXRole/AXSubrole before visual capture ({}): refusing silent parent-window fallback.",
                            err.code
                        ),
                    )
                })?;
                self.record_sheet_surface(is_sheet);
                Ok((is_sheet, true))
            }
            Err(err) => {
                let is_sheet = classify_sheet_probe_error(&err)?;
                self.record_sheet_surface(is_sheet);
                Ok((is_sheet, true))
            }
        }
    }

    pub(crate) fn resize_window_to(&self, size: WindowSize) -> Result<Value> {
        size.validate()?;
        self.authorize_geometry_mutation(None)?;
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 1.0);
        }
        let window = self.resolve_exact_ax_window(&application)?;
        let minimized = read_ax_minimized(&window)?;
        if minimized {
            validate_resize_window_state(true, false)?;
        }
        let record = self.window_record()?;
        self.require_process_not_excluded(record.owner_name.as_deref())?;
        let expected = record.rect;
        if !ax_rect(&window)?.same(expected) {
            return Err(fault(
                "window_binding_ambiguous",
                "Resolved AX window bounds do not match pinned CGWindowID.",
            ));
        }
        let all_displays = displays()?;
        let display = display_for_window(&all_displays, expected).ok_or_else(|| {
            fault(
                "display_not_found",
                "Pinned window does not intersect an unrotated active display; nothing was resized.",
            )
        })?;
        self.check_authorized_display(Some(display))?;
        let work_area = work_area_for_display(display)?;
        let maximized = rect_matches_work_area(expected, work_area);
        validate_resize_window_state(false, maximized)?;
        validate_resize_within_bounds(size, work_area)?;
        if !window.attribute_settable("AXSize")? {
            return Err(fault(
                "window_not_resizable",
                "Pinned window does not allow native AXSize writes; nothing was resized.",
            ));
        }
        self.verify_live_session_and_process()?;
        self.dispatches
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        set_ax_size(
            &window,
            CGSize::new(f64::from(size.width), f64::from(size.height)),
        )?;
        // Clear any stale pre-maximize snapshot after a successful normal resize.
        if let Ok(mut state) = self.window_geometry.lock() {
            state.pre_maximize_rect = None;
        }
        let after = ax_rect(&window).ok();
        Ok(json!({
            "window": self.window_name(),
            "pid": self.pid,
            "native_api": "AXSize",
            "coordinate_space": "macos_desktop_points",
            "requested": size,
            "before": rect_json(expected),
            "after": after.map(rect_json),
            "observed_rectangle": after.map(rect_json),
            "work_area": rect_json(work_area),
            "display_id": display.id,
            "input_sent": false,
            "activated": false,
            "goal_verified": false
        }))
    }
}

#[cfg(test)]
mod sheet_cache_tests {
    use super::*;

    #[test]
    fn sheet_surface_cache_copies_across_visual_clones_and_avoids_ax_probe() {
        let src = NativeMac::fixture_for_live();
        let dst = NativeMac::fixture_for_live();

        // Unpopulated cache stays None when copied (never defaults to false).
        dst.copy_sheet_surface_from(&src);
        assert_eq!(dst.window_geometry.lock().unwrap().sheet_surface, None);

        // Populated sheet surface propagates and hits warm cache with ax_probed == false.
        src.record_sheet_surface(true);
        dst.copy_sheet_surface_from(&src);
        assert_eq!(dst.cached_or_probe_is_ax_sheet().unwrap(), (true, false));

        // Explicit non-sheet surface also stays warm without AX IPC.
        let non_sheet = NativeMac::fixture_for_live();
        non_sheet.record_sheet_surface(false);
        assert_eq!(
            non_sheet.cached_or_probe_is_ax_sheet().unwrap(),
            (false, false)
        );
    }

    #[test]
    fn non_string_sheet_attribute_fails_closed_instead_of_converting_to_none() {
        let non_string_err = fault("ax_type", "Expected CFString.");
        let err = classify_sheet_attr_read("AXRole", Err(non_string_err)).unwrap_err();
        assert_eq!(err.code, "ax_type");
    }
}
