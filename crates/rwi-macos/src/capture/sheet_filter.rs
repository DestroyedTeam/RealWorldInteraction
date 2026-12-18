//! Display-filtered ScreenCaptureKit capture for macOS `AXSheet` windows (`RWI-PROP-20261208-002`).
//!
//! `SCContentFilter(initWithDesktopIndependentWindow:)` can return the scaled parent
//! window extent when capturing a sheet attached to a document window (`trycua/cua#9254`).
//! Using `SCContentFilter(initWithDisplay:includingWindows:@[selected])` with an explicit
//! display-local logical `sourceRect` captures only the pinned sheet at exact 1:1 geometry.
use crate::geometry::Rect;
use objc2::{
    msg_send,
    rc::{Allocated, Retained},
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::NSRect;
use rwi_core::{Result, fault};

const DISPLAY_CONTAINMENT_TOLERANCE_PT: f64 = 0.5;
const MAX_SHAREABLE_DISPLAYS: usize = 64;

/// Returns true when the resolved AX window represents a macOS `AXSheet`.
#[cfg(test)]
pub(crate) fn is_sheet_role(role: Option<&str>, subrole: Option<&str>) -> bool {
    matches!(role, Some("AXSheet")) || matches!(subrole, Some("AXSheet"))
}

/// Select the unique display fully containing `sheet_rect` and compute its
/// display-local logical `sourceRect` (relative to that display's origin in points).
/// Fails closed if zero or multiple displays match or if dimensions collapse.
pub(super) fn sheet_display_source_rect(
    displays: &[Rect],
    sheet_rect: Rect,
) -> Result<(usize, Rect)> {
    if !sheet_rect.x.is_finite()
        || !sheet_rect.y.is_finite()
        || !sheet_rect.w.is_finite()
        || !sheet_rect.h.is_finite()
        || sheet_rect.w <= 0.0
        || sheet_rect.h <= 0.0
    {
        return Err(fault(
            "capture_geometry_unknown",
            "AXSheet bounds must be finite and positive for display-filtered capture.",
        ));
    }
    let mut matched: Option<(usize, Rect)> = None;
    for (idx, d) in displays.iter().enumerate() {
        if !d.x.is_finite() || !d.y.is_finite() || d.w <= 0.0 || d.h <= 0.0 {
            continue;
        }
        let inside = sheet_rect.x >= d.x - DISPLAY_CONTAINMENT_TOLERANCE_PT
            && sheet_rect.y >= d.y - DISPLAY_CONTAINMENT_TOLERANCE_PT
            && sheet_rect.x + sheet_rect.w <= d.x + d.w + DISPLAY_CONTAINMENT_TOLERANCE_PT
            && sheet_rect.y + sheet_rect.h <= d.y + d.h + DISPLAY_CONTAINMENT_TOLERANCE_PT;
        if inside {
            if matched.is_some() {
                return Err(fault(
                    "capture_geometry_unknown",
                    "AXSheet matches multiple displays; refusing ambiguous display-filtered capture.",
                ));
            }
            let local_x = (sheet_rect.x - d.x).clamp(0.0, d.w);
            let local_y = (sheet_rect.y - d.y).clamp(0.0, d.h);
            let local_w = sheet_rect.w.min(d.w - local_x);
            let local_h = sheet_rect.h.min(d.h - local_y);
            if local_w <= 0.0 || local_h <= 0.0 {
                return Err(fault(
                    "capture_geometry_unknown",
                    "AXSheet display-local sourceRect collapsed to zero area.",
                ));
            }
            matched = Some((
                idx,
                Rect {
                    x: local_x,
                    y: local_y,
                    w: local_w,
                    h: local_h,
                },
            ));
        }
    }
    matched.ok_or_else(|| {
        fault(
            "capture_geometry_unknown",
            "AXSheet does not lie strictly within one display; refusing display-filtered capture.",
        )
    })
}

/// Build `SCContentFilter(initWithDisplay:includingWindows:@[selected])` and verify
/// display bounds and pixel scale before returning `(filter, local_source_rect, scale)`.
pub(super) unsafe fn build_sheet_filter(
    content: *mut AnyObject,
    filter_class: &AnyClass,
    selected: *mut AnyObject,
    sheet_rect: Rect,
) -> Result<(Retained<AnyObject>, Rect, f32)> {
    unsafe {
        let displays_arr: *mut AnyObject = msg_send![content, displays];
        let count: usize = if displays_arr.is_null() {
            0
        } else {
            msg_send![displays_arr, count]
        };
        if count == 0 || count > MAX_SHAREABLE_DISPLAYS {
            return Err(fault(
                "capture_geometry_unknown",
                "Shareable display list is unavailable or out of bounds for AXSheet capture.",
            ));
        }
        let mut display_objs = Vec::with_capacity(count);
        let mut display_rects = Vec::with_capacity(count);
        for i in 0..count {
            let d: *mut AnyObject = msg_send![displays_arr, objectAtIndex: i];
            if d.is_null() {
                continue;
            }
            let f: NSRect = msg_send![d, frame];
            display_objs.push(d);
            display_rects.push(Rect {
                x: f.origin.x,
                y: f.origin.y,
                w: f.size.width,
                h: f.size.height,
            });
        }
        let (idx, source_rect) = sheet_display_source_rect(&display_rects, sheet_rect)?;
        let ns_array_class = AnyClass::get(c"NSArray").ok_or_else(|| {
            fault(
                "capture_api_unavailable",
                "NSArray runtime class is unavailable for AXSheet capture filter.",
            )
        })?;
        let included: Retained<AnyObject> = msg_send![ns_array_class, arrayWithObject: selected];
        let allocated: Allocated<AnyObject> = msg_send![filter_class, alloc];
        let filter: Retained<AnyObject> = msg_send![
            allocated,
            initWithDisplay: display_objs[idx],
            includingWindows: &*included
        ];
        let scale: f32 = msg_send![&*filter, pointPixelScale];
        let content_rect: NSRect = msg_send![&*filter, contentRect];
        if !scale.is_finite()
            || scale <= 0.0
            || (content_rect.size.width - display_rects[idx].w).abs() > 1.0
            || (content_rect.size.height - display_rects[idx].h).abs() > 1.0
        {
            return Err(fault(
                "capture_geometry_unknown",
                "Display-filtered AXSheet contentRect or pixel scale does not match selected SCDisplay.",
            ));
        }
        Ok((filter, source_rect, scale))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_role_and_display_local_source_rect_math_is_exact_and_fail_closed() {
        assert!(is_sheet_role(Some("AXSheet"), None));
        assert!(is_sheet_role(Some("AXWindow"), Some("AXSheet")));
        assert!(!is_sheet_role(Some("AXWindow"), Some("AXStandardWindow")));
        assert!(!is_sheet_role(None, None));

        let displays = [
            Rect {
                x: 0.0,
                y: 0.0,
                w: 1512.0,
                h: 982.0,
            },
            Rect {
                x: 1512.0,
                y: 0.0,
                w: 2560.0,
                h: 1440.0,
            },
        ];
        // Sheet on secondary display translates to display-local origin.
        let sheet = Rect {
            x: 1712.0,
            y: 120.0,
            w: 480.0,
            h: 320.0,
        };
        let (idx, local) = sheet_display_source_rect(&displays, sheet).unwrap();
        assert_eq!(idx, 1);
        assert_eq!(local.x, 200.0);
        assert_eq!(local.y, 120.0);
        assert_eq!(local.w, 480.0);
        assert_eq!(local.h, 320.0);

        // Sheet straddling two displays fails closed.
        let straddle = Rect {
            x: 1400.0,
            y: 100.0,
            w: 300.0,
            h: 200.0,
        };
        assert_eq!(
            sheet_display_source_rect(&displays, straddle)
                .unwrap_err()
                .code,
            "capture_geometry_unknown"
        );
    }
}

#[cfg(test)]
#[path = "sheet_filter_comprehensive_tests.rs"]
mod sheet_filter_comprehensive_tests;
