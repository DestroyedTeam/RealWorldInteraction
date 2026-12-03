//! Bounded native owning-window resolution for macOS Accessibility elements.
//!
//! Prefers the direct `AXWindow` attribute (standard AppKit/SwiftUI/WebKit/Chromium).
//! Only when `AXWindow` is absent/unsupported (e.g. Qt5/Qt6 `QCocoaAccessibility`
//! widgets), walks at most 16 bounded same-PID `AXParent` hops until an ancestor
//! with a window/dialog/sheet/popover role is reached. Never crosses PID boundaries
//! and never substitutes an unrelated window.
use super::super::{Cf, ffi};
use rwi_core::{Result, fault};

const MAX_PARENT_HOPS: usize = 16;

fn is_window_container_role(role: Option<&str>) -> bool {
    matches!(
        role,
        Some("AXWindow" | "AXSheet" | "AXDialog" | "AXPopover")
    )
}

/// Resolve the owning native AX window container of `element`.
pub(in crate::native) fn owning_window(element: &Cf, expected_pid: u32) -> Result<Cf> {
    if let Ok(owner) = element.attr("AXWindow") {
        return Ok(owner);
    }
    let mut current = element.retained();
    for _ in 0..MAX_PARENT_HOPS {
        let parent = current.attr("AXParent")?;
        if parent.pid().ok() != Some(expected_pid) {
            return Err(fault(
                "ax_parent_pid_mismatch",
                "AXParent crossed PID boundary while resolving owning window.",
            ));
        }
        let role = parent.attr("AXRole").ok().and_then(|v| v.string().ok());
        if is_window_container_role(role.as_deref()) {
            return Ok(parent);
        }
        if role.as_deref() == Some("AXApplication") {
            break;
        }
        current = parent;
    }
    Err(fault(
        "ax_window_missing",
        "Element exposes neither AXWindow nor a same-PID AXWindow ancestor.",
    ))
}

/// Check whether `element` belongs to exact native `window`.
/// Returns `Some(true)` on exact CFEqual match, `Some(false)` when it belongs to
/// a different window container, and `None` when ownership cannot be proven.
pub(in crate::native) fn same_owning_window(
    element: &Cf,
    window: &Cf,
    expected_pid: u32,
) -> Option<bool> {
    if unsafe { ffi::CFEqual(element.0, window.0) != 0 } {
        return Some(true);
    }
    owning_window(element, expected_pid)
        .ok()
        .map(|owner| unsafe { ffi::CFEqual(owner.0, window.0) != 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_standard_macos_window_container_roles() {
        for role in ["AXWindow", "AXSheet", "AXDialog", "AXPopover"] {
            assert!(is_window_container_role(Some(role)));
        }
        for other in ["AXButton", "AXGroup", "AXApplication", "AXTextField", ""] {
            assert!(!is_window_container_role(Some(other)));
        }
        assert!(!is_window_container_role(None));
    }
}
