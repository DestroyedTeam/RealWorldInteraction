//! Native macOS `AXSize` resize and `AXMinimized`/maximize/restore window state
//! management (`RWI-PROP-20261208-003`).
//!
//! Strict safety invariants:
//! - Never activates or steals foreground focus.
//! - Never enters macOS native FullScreen Space (which detaches CGWindowID visibility).
//! - Verifies `AXUIElementIsAttributeSettable` before any write and validates display bounds.
//! - Resolves minimized windows via `_AXUIElementGetWindow` across `AXWindows` so `restore`
//!   works even after `CGWindowListCopyWindowInfo(onScreenOnly)` drops the minimized window.
use super::*;
use core_foundation::{base::TCFType, boolean::CFBoolean, string::CFString};
use core_graphics::geometry::{CGPoint, CGSize};
use rwi_core::{WindowSize, WindowStateAction};
use serde_json::{Value, json};

const MENU_BAR_SAFE_INSET_PT: f64 = 25.0;
const MAX_AX_WINDOWS_SCAN: usize = 128;

/// Select the unrotated active display owning `rect`: prefers exact full containment,
/// falling back to the unrotated display with the largest positive intersection area
/// so windows clipped near the Dock/screen edge can still be resized or maximized.
pub(super) fn display_for_window(displays: &[Display], rect: Rect) -> Option<&Display> {
    if let Some(exact) = containing_display(displays, rect) {
        return Some(exact);
    }
    displays
        .iter()
        .filter(|d| d.rotation.abs() < 0.01 && d.rect.w > 0.0 && d.rect.h > 0.0)
        .filter_map(|d| {
            let ix0 = rect.x.max(d.rect.x);
            let iy0 = rect.y.max(d.rect.y);
            let ix1 = (rect.x + rect.w).min(d.rect.x + d.rect.w);
            let iy1 = (rect.y + rect.h).min(d.rect.y + d.rect.h);
            let area = (ix1 - ix0).max(0.0) * (iy1 - iy0).max(0.0);
            (area > 0.0).then_some((area, d))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, d)| d)
}

pub(super) fn validate_resize_within_display(size: WindowSize, display: Rect) -> Result<()> {
    size.validate()?;
    if f64::from(size.width) > display.w + 0.5 || f64::from(size.height) > display.h + 0.5 {
        return Err(fault(
            "resize_exceeds_display",
            "Requested window size exceeds its containing display; nothing was resized.",
        ));
    }
    Ok(())
}

pub(super) fn safe_maximize_frame(display: Rect) -> Result<(CGPoint, CGSize)> {
    let menu_inset = if display.y.abs() < 1.0 {
        MENU_BAR_SAFE_INSET_PT
    } else {
        0.0
    };
    let h = (display.h - menu_inset).max(0.0);
    if display.w < f64::from(rwi_core::window_geometry::MIN_WINDOW_EDGE_PT)
        || h < f64::from(rwi_core::window_geometry::MIN_WINDOW_EDGE_PT)
    {
        return Err(fault(
            "placement_impossible",
            "Containing display has insufficient usable area for safe maximize.",
        ));
    }
    Ok((
        CGPoint::new(display.x, display.y + menu_inset),
        CGSize::new(display.w, h),
    ))
}

pub(super) fn ax_element_is_sheet(element: &Cf) -> bool {
    crate::capture::sheet_filter::is_sheet_role(
        element
            .attr("AXRole")
            .ok()
            .and_then(|v| v.string().ok())
            .as_deref(),
        element
            .attr("AXSubrole")
            .ok()
            .and_then(|v| v.string().ok())
            .as_deref(),
    )
}

fn rect_json(r: Rect) -> Value {
    json!({"x": r.x, "y": r.y, "width": r.w, "height": r.h})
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
    pub(crate) fn is_ax_sheet(&self) -> bool {
        let Ok(application) =
            (unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32)) })
        else {
            return false;
        };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 0.25);
        }
        let Ok(rect) = self.window_frame() else {
            return false;
        };
        let Ok(window) = self.resolve_window_element(&application, rect) else {
            return false;
        };
        ax_element_is_sheet(&window)
    }

    fn resolve_ax_window_including_minimized(&self, application: &Cf) -> Result<Cf> {
        let windows_val = application.attr("AXWindows")?;
        let ax_windows = unsafe { ffi::array(windows_val.0, MAX_AX_WINDOWS_SCAN)? };
        let mut matched: Option<Cf> = None;
        for candidate in ax_windows {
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
        if let Some(found) = matched {
            return Ok(found);
        }
        // Fallback for on-screen dialogs/windows where private window number SPI is unavailable.
        let expected = self.window_record()?.rect;
        self.resolve_window_element(application, expected)
    }

    pub(crate) fn resize_window_to(&self, size: WindowSize) -> Result<Value> {
        size.validate()?;
        if process_epoch(self.pid)? != self.process {
            return Err(fault(
                "window_epoch_changed",
                "Pinned process changed before resize; nothing was resized.",
            ));
        }
        let expected = self.window_record()?.rect;
        let all_displays = displays()?;
        let display = display_for_window(&all_displays, expected).ok_or_else(|| {
            fault(
                "display_not_found",
                "Pinned window does not intersect an unrotated active display; nothing was resized.",
            )
        })?;
        validate_resize_within_display(size, display.rect)?;
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 1.0);
        }
        let window = self.resolve_window_element(&application, expected)?;
        if !ax_rect(&window)?.same(expected) {
            return Err(fault(
                "window_binding_ambiguous",
                "Resolved AX window bounds do not match pinned CGWindowID.",
            ));
        }
        if !window.attribute_settable("AXSize")? {
            return Err(fault(
                "window_not_resizable",
                "Pinned window does not allow native AXSize writes; nothing was resized.",
            ));
        }
        self.dispatches
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        set_ax_size(
            &window,
            CGSize::new(f64::from(size.width), f64::from(size.height)),
        )?;
        let after = ax_rect(&window).ok();
        Ok(json!({
            "window": self.window_name(),
            "native_api": "AXSize",
            "requested": size,
            "before": rect_json(expected),
            "after": after.map(rect_json),
            "display_id": display.id,
            "input_sent": false,
            "activated": false,
            "goal_verified": false
        }))
    }

    pub(crate) fn apply_window_state(&self, state: WindowStateAction) -> Result<Value> {
        if process_epoch(self.pid)? != self.process {
            return Err(fault(
                "window_epoch_changed",
                "Pinned process changed before window state update; state unchanged.",
            ));
        }
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        unsafe {
            ffi::AXUIElementSetMessagingTimeout(application.0, 1.0);
        }
        match state {
            WindowStateAction::Minimize => {
                let window = self.resolve_ax_window_including_minimized(&application)?;
                if !window.attribute_settable("AXMinimized")? {
                    return Err(fault(
                        "window_state_unsupported",
                        "Pinned window does not allow native AXMinimized writes.",
                    ));
                }
                self.dispatches
                    .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                set_ax_minimized(&window, true)?;
                let minimized_after = window.attr("AXMinimized").ok().and_then(|v| v.boolean());
                Ok(json!({
                    "window": self.window_name(),
                    "requested": "minimize",
                    "native_api": "AXMinimized",
                    "minimized_after": minimized_after,
                    "input_sent": false,
                    "activated": false,
                    "goal_verified": false
                }))
            }
            WindowStateAction::Maximize => {
                let expected = self.window_record()?.rect;
                let all_displays = displays()?;
                let display = display_for_window(&all_displays, expected).ok_or_else(|| {
                    fault(
                        "display_not_found",
                        "Pinned window does not intersect an unrotated active display.",
                    )
                })?;
                let (origin, size) = safe_maximize_frame(display.rect)?;
                let window = self.resolve_window_element(&application, expected)?;
                if !ax_rect(&window)?.same(expected) {
                    return Err(fault(
                        "window_binding_ambiguous",
                        "Resolved AX window bounds do not match pinned CGWindowID.",
                    ));
                }
                if !window.attribute_settable("AXPosition")?
                    || !window.attribute_settable("AXSize")?
                {
                    return Err(fault(
                        "window_not_resizable",
                        "Pinned window does not allow native AXPosition/AXSize writes for maximize.",
                    ));
                }
                if let Ok(mut saved) = self.pre_maximize_rect.lock()
                    && saved.is_none()
                {
                    *saved = Some(expected);
                }
                self.dispatches
                    .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                set_ax_point(&window, origin)?;
                set_ax_size(&window, size)?;
                let after = ax_rect(&window).ok();
                Ok(json!({
                    "window": self.window_name(),
                    "requested": "maximize",
                    "native_api": "AXPosition+AXSize",
                    "display_id": display.id,
                    "before": rect_json(expected),
                    "after": after.map(rect_json),
                    "input_sent": false,
                    "activated": false,
                    "goal_verified": false
                }))
            }
            WindowStateAction::Restore => {
                let window = self.resolve_ax_window_including_minimized(&application)?;
                let was_minimized = window
                    .attr("AXMinimized")
                    .ok()
                    .and_then(|v| v.boolean())
                    .unwrap_or(false);
                if was_minimized {
                    if !window.attribute_settable("AXMinimized")? {
                        return Err(fault(
                            "window_state_unsupported",
                            "Pinned window does not allow clearing AXMinimized.",
                        ));
                    }
                    self.dispatches
                        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                    set_ax_minimized(&window, false)?;
                    let minimized_after = window.attr("AXMinimized").ok().and_then(|v| v.boolean());
                    return Ok(json!({
                        "window": self.window_name(),
                        "requested": "restore",
                        "native_api": "AXMinimized",
                        "was_minimized": true,
                        "minimized_after": minimized_after,
                        "input_sent": false,
                        "activated": false,
                        "goal_verified": false
                    }));
                }
                let saved = self
                    .pre_maximize_rect
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.take());
                if let Some(prev) = saved {
                    if !window.attribute_settable("AXPosition")?
                        || !window.attribute_settable("AXSize")?
                    {
                        return Err(fault(
                            "window_not_resizable",
                            "Pinned window does not allow restoring saved AXPosition/AXSize.",
                        ));
                    }
                    self.dispatches
                        .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
                    set_ax_point(&window, CGPoint::new(prev.x, prev.y))?;
                    set_ax_size(&window, CGSize::new(prev.w, prev.h))?;
                    let after = ax_rect(&window).ok();
                    return Ok(json!({
                        "window": self.window_name(),
                        "requested": "restore",
                        "native_api": "AXPosition+AXSize",
                        "restored_from_maximize": true,
                        "after": after.map(rect_json),
                        "input_sent": false,
                        "activated": false,
                        "goal_verified": false
                    }));
                }
                Ok(json!({
                    "window": self.window_name(),
                    "requested": "restore",
                    "native_api": "AXMinimized",
                    "already_normal": true,
                    "minimized_after": false,
                    "input_sent": false,
                    "activated": false,
                    "goal_verified": false
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_bounds_and_safe_maximize_respect_display_geometry() {
        let primary = Rect {
            x: 0.0,
            y: 0.0,
            w: 1512.0,
            h: 982.0,
        };
        assert!(
            validate_resize_within_display(
                WindowSize {
                    width: 800,
                    height: 600
                },
                primary
            )
            .is_ok()
        );
        assert_eq!(
            validate_resize_within_display(
                WindowSize {
                    width: 1600,
                    height: 600
                },
                primary
            )
            .unwrap_err()
            .code,
            "resize_exceeds_display"
        );
        let (pt, sz) = safe_maximize_frame(primary).unwrap();
        assert_eq!(pt.x, 0.0);
        assert_eq!(pt.y, MENU_BAR_SAFE_INSET_PT);
        assert_eq!(sz.width, 1512.0);
        assert_eq!(sz.height, 982.0 - MENU_BAR_SAFE_INSET_PT);

        let secondary = Rect {
            x: 1512.0,
            y: -200.0,
            w: 2560.0,
            h: 1440.0,
        };
        let (pt2, sz2) = safe_maximize_frame(secondary).unwrap();
        assert_eq!(pt2.x, 1512.0);
        assert_eq!(pt2.y, -200.0);
        assert_eq!(sz2.width, 2560.0);
        assert_eq!(sz2.height, 1440.0);

        // Window extending 15pt past the bottom screen edge still resolves its owning display.
        let disp_list = vec![Display {
            id: 1,
            uuid: None,
            built_in: true,
            rect: primary,
            pixels: [3024, 1964],
            rotation: 0.0,
        }];
        let clipped = Rect {
            x: 180.0,
            y: 577.0,
            w: 640.0,
            h: 420.0,
        };
        assert_eq!(display_for_window(&disp_list, clipped).unwrap().id, 1);
    }
}
