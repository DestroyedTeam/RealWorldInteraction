//! Validation of system-hosted descendants, not permission to control a whole helper.
use super::*;
use core_foundation::{
    base::TCFType, dictionary::CFDictionary, number::CFNumber, string::CFString,
};
use std::ffi::c_void;
#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecGuestAttributePid: *const c_void;
    fn SecCodeCopyGuestWithAttributes(
        host: *const c_void,
        attributes: *const c_void,
        flags: u32,
        guest: *mut *const c_void,
    ) -> i32;
    fn SecRequirementCreateWithString(
        text: *const c_void,
        flags: u32,
        requirement: *mut *const c_void,
    ) -> i32;
    fn SecCodeCheckValidity(code: *const c_void, flags: u32, requirement: *const c_void) -> i32;
}
const PANEL_REQUIREMENT: &str =
    r#"anchor apple and identifier "com.apple.appkit.xpc.openAndSavePanelService""#;
// Called only on an object freshly found in the exact selected AX subtree.
// A signed process alone is never sufficient to select an object.
pub(super) fn validate_hosted_descendant(bound_pid: u32, actual_pid: u32) -> Result<String> {
    let epoch = process_epoch(actual_pid)?; // Native same-user + birth proof.
    if actual_pid == bound_pid {
        return Ok(epoch);
    }
    unsafe {
        let key = CFString::wrap_under_get_rule(kSecGuestAttributePid.cast());
        let attrs = CFDictionary::from_CFType_pairs(&[(
            key.as_CFType(),
            CFNumber::from(actual_pid as i32).as_CFType(),
        )]);
        let mut code = std::ptr::null();
        let status = SecCodeCopyGuestWithAttributes(
            std::ptr::null(),
            attrs.as_concrete_TypeRef().cast(),
            0,
            &mut code,
        );
        if status != 0 {
            return Err(fault(
                "delegate_code_unknown",
                &format!("Cannot obtain dynamic code for linked PID {actual_pid}: {status}"),
            ));
        }
        let code = Cf::owned(code)?;
        let requirement_text = CFString::new(PANEL_REQUIREMENT);
        let mut requirement = std::ptr::null();
        let status = SecRequirementCreateWithString(
            requirement_text.as_concrete_TypeRef().cast(),
            0,
            &mut requirement,
        );
        if status != 0 {
            return Err(fault(
                "delegate_requirement_failed",
                "Cannot construct system panel identity requirement.",
            ));
        }
        let requirement = Cf::owned(requirement)?;
        let status = SecCodeCheckValidity(code.0, 0, requirement.0);
        require_valid_delegate(status, &epoch, &process_epoch(actual_pid)?)?;
    }
    Ok(epoch)
}

/// Host-side AX roles that legitimately represent an `NSRemoteView` or sheet
/// container hosting an Apple-signed `openAndSavePanelService` XPC view
/// (`RWI-TICKET-20261214-002` BUG-2, tightened by `AUDIT-20261214-001` P1-5).
/// Bare `AXWindow` is ONLY allowed when the bound window itself is a dialog/sheet;
/// unrelated interactive host controls (`AXButton`, `AXTextField`, etc.) are rejected.
fn host_remote_view_role_allowed(role: Option<&str>, window_is_dialog_or_sheet: bool) -> bool {
    match role {
        Some(
            "AXGroup" | "AXUnknown" | "AXScrollArea" | "AXSplitGroup" | "AXSheet" | "AXDialog",
        ) => true,
        Some("AXWindow") => window_is_dialog_or_sheet,
        _ => false,
    }
}

/// Strictly require `xpc_rect` to be valid, contain `point`, and lie geometrically within
/// both `host_rect` and `window_rect` (within 1 pt compositor rounding tolerance;
/// `AUDIT-20261214-001` P1-5).
fn hosted_panel_geometry_enclosed(
    window_rect: Rect,
    host_rect: Rect,
    xpc_rect: Rect,
    point: [f64; 2],
) -> bool {
    if !window_rect.valid() || !host_rect.valid() || !xpc_rect.valid() {
        return false;
    }
    if !window_rect.contains(point) || !host_rect.contains(point) || !xpc_rect.contains(point) {
        return false;
    }
    let enclosed_in = |inner: Rect, outer: Rect| {
        inner.x >= outer.x - 1.0
            && inner.y >= outer.y - 1.0
            && (inner.x + inner.w) <= (outer.x + outer.w) + 1.0
            && (inner.y + inner.h) <= (outer.y + outer.h) + 1.0
    };
    enclosed_in(xpc_rect, host_rect) && enclosed_in(xpc_rect, window_rect)
}

/// Verified hosted-panel hit result (`AUDIT-20261214-003` P1-R3,
/// decoupled in `AUDIT-20261214-004` P1-R3-NEW-1):
/// - `hosted_panel_verified`: `true` whenever signature, host-window unoccluded
///   containment, XPC geometry enclosure, and one of the 3 valid macOS AppKit
///   ViewBridge window topologies succeeded (`DedicatedXpcWindow`, `HostBridgedWindow`,
///   or `ExactCrossPidParent`).
/// - `verified_label_window`: `Some(xpc_window)` ONLY when `xpc_window` is a
///   dedicated XPC-owned window (`pid == node_pid`); `None` for host-bridged
///   `AXWindow` (`CFEqual(xpc_window, host_window)`) or cross-PID exact parent
///   so `label_window_for_hit` retains the bound host window without discarding `xpc_hit`.
pub(super) struct HostedPanelHit {
    pub(super) hit: Cf,
    pub(super) hosted_panel_verified: bool,
    pub(super) verified_label_window: Option<Cf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum XpcPanelWindowTopology {
    DedicatedXpcWindow,
    HostBridgedWindow,
    ExactCrossPidParent,
    Rejected,
}

/// Classify macOS ViewBridge `openAndSavePanelService` XPC `AXWindow` ownership
/// after signature, host-window containment, and geometry enclosure have passed
/// (`AUDIT-20261214-004` P1-R3-NEW-1).
fn classify_xpc_panel_window_topology(
    xpc_window_pid: Option<u32>,
    matches_host_window: bool,
    exact_node_match: bool,
    node_pid: u32,
) -> XpcPanelWindowTopology {
    if xpc_window_pid == Some(node_pid) {
        XpcPanelWindowTopology::DedicatedXpcWindow
    } else if matches_host_window {
        XpcPanelWindowTopology::HostBridgedWindow
    } else if xpc_window_pid.is_none() && exact_node_match {
        XpcPanelWindowTopology::ExactCrossPidParent
    } else {
        XpcPanelWindowTopology::Rejected
    }
}

/// Select the owning window reference to pass to `label_hit::equivalent`:
/// verified dedicated XPC panel window when present, otherwise the bound host
/// window (`AUDIT-20261214-003` P1-R3, `AUDIT-20261214-004` P1-R3-NEW-1).
pub(super) fn label_window_for_hit<'a, K>(
    host_window: &'a K,
    verified_label_window: Option<&'a K>,
) -> &'a K {
    verified_label_window.unwrap_or(host_window)
}

/// Compute remaining XPC AX messaging timeout directly from an absolute `deadline`
/// immediately before `AXUIElementSetMessagingTimeout` (`AUDIT-20261214-003` P2-R2),
/// failing closed when `< 1ms` remains instead of inflating to 5ms.
fn remaining_xpc_timeout_secs(now: Instant, deadline: Instant) -> Result<f32> {
    let remaining = deadline.saturating_duration_since(now);
    checked_xpc_timeout_secs(remaining)
}

/// Bound XPC AX messaging timeout strictly to remaining budget without inflating
/// (`AUDIT-20261214-001` P2-3): fails closed when `< 1ms` remains instead of `.max(0.005)`.
fn checked_xpc_timeout_secs(timeout: std::time::Duration) -> Result<f32> {
    let clamped = timeout.min(std::time::Duration::from_millis(50));
    if clamped < std::time::Duration::from_millis(1) {
        return Err(fault(
            "ax_hit_settle_deadline",
            "Insufficient remaining budget for hosted panel XPC hit test; no input.",
        ));
    }
    Ok(clamped.as_secs_f32())
}

/// When `node` is an exact descendant hosted inside an Apple-signed
/// `com.apple.appkit.xpc.openAndSavePanelService` XPC process (`node_pid != bound_pid`),
/// host-side `AXUIElementCopyElementAtPosition(application, point)` stops at `NSRemoteView`.
/// This helper verifies the host window is unoccluded at `point` (matching a tight
/// remote-view/sheet host container), recomputes remaining budget from `deadline`
/// immediately before `AXUIElementSetMessagingTimeout`, confirms `xpc_hit` is geometrically
/// valid, contains `point`, and is enclosed within both `host_hit` and `window`, and
/// returns the verified XPC owning window (`BUG-2`, `AUDIT-20261214-003` P1-R3 & P2-R2).
/// Returns `None` for normal same-PID elements or unvalidated foreign PIDs.
pub(super) fn hosted_panel_hit_test(
    application: &Cf,
    window: &Cf,
    node: &Cf,
    point: [f64; 2],
    deadline: Instant,
) -> Option<Result<HostedPanelHit>> {
    let bound_pid = application.pid().ok()?;
    let node_pid = node.pid().ok()?;
    if node_pid == bound_pid {
        return None;
    }
    let epoch = validate_hosted_descendant(bound_pid, node_pid).ok()?;
    let host_hit = match hit_test(application, point) {
        Ok(h) => h,
        Err(err) => return Some(Err(err)),
    };
    let Ok(window_rect) = ax_rect(window) else {
        return Some(Ok(HostedPanelHit {
            hit: host_hit,
            hosted_panel_verified: false,
            verified_label_window: None,
        }));
    };
    let Ok(host_rect) = ax_rect(&host_hit) else {
        return Some(Ok(HostedPanelHit {
            hit: host_hit,
            hosted_panel_verified: false,
            verified_label_window: None,
        }));
    };
    let host_same_window = host_hit.pid().ok() == Some(bound_pid)
        && metadata::same_owning_window(&host_hit, window, bound_pid) == Some(true)
        && host_rect.valid()
        && host_rect.contains(point);
    let host_role = host_hit.attr("AXRole").ok().and_then(|v| v.string().ok());
    let window_is_dialog = metadata::dialog_subrole(window);
    if !host_same_window || !host_remote_view_role_allowed(host_role.as_deref(), window_is_dialog) {
        return Some(Ok(HostedPanelHit {
            hit: host_hit,
            hosted_panel_verified: false,
            verified_label_window: None,
        }));
    }
    // Recompute remaining budget AFTER signature validation & host hit_test (`P2-R2`).
    let timeout_secs = match remaining_xpc_timeout_secs(Instant::now(), deadline) {
        Ok(secs) => secs,
        Err(err) => return Some(Err(err)),
    };
    let xpc_app = match unsafe { Cf::owned(ffi::AXUIElementCreateApplication(node_pid as i32)) } {
        Ok(app) => app,
        Err(err) => return Some(Err(err)),
    };
    let timeout_code = unsafe { ffi::AXUIElementSetMessagingTimeout(xpc_app.0, timeout_secs) };
    if timeout_code != 0 {
        return Some(Err(fault(
            "ax_hit_probe_timeout_configuration",
            "Cannot bound hosted panel XPC hit read; no input.",
        )));
    }
    let xpc_hit = match hit_test(&xpc_app, point) {
        Ok(h) => h,
        Err(err) => return Some(Err(err)),
    };
    if xpc_hit.pid().ok() != Some(node_pid)
        || process_epoch(node_pid).ok().as_deref() != Some(epoch.as_str())
    {
        return Some(Err(fault(
            "delegate_process_changed",
            "Hosted panel XPC provider changed during hit test; no input.",
        )));
    }
    let Ok(xpc_rect) = ax_rect(&xpc_hit) else {
        return Some(Ok(HostedPanelHit {
            hit: host_hit,
            hosted_panel_verified: false,
            verified_label_window: None,
        }));
    };
    if !hosted_panel_geometry_enclosed(window_rect, host_rect, xpc_rect, point) {
        return Some(Ok(HostedPanelHit {
            hit: host_hit,
            hosted_panel_verified: false,
            verified_label_window: None,
        }));
    }
    let xpc_window = metadata::owning_window(&xpc_hit, node_pid).ok();
    let xpc_window_pid = xpc_window.as_ref().and_then(|w| w.pid().ok());
    let matches_host_window = xpc_window
        .as_ref()
        .is_some_and(|w| unsafe { ffi::CFEqual(w.0, window.0) != 0 });
    let exact_node_match = unsafe { ffi::CFEqual(xpc_hit.0, node.0) != 0 };
    match classify_xpc_panel_window_topology(
        xpc_window_pid,
        matches_host_window,
        exact_node_match,
        node_pid,
    ) {
        XpcPanelWindowTopology::DedicatedXpcWindow => Some(Ok(HostedPanelHit {
            hit: xpc_hit,
            hosted_panel_verified: true,
            verified_label_window: xpc_window,
        })),
        XpcPanelWindowTopology::HostBridgedWindow | XpcPanelWindowTopology::ExactCrossPidParent => {
            Some(Ok(HostedPanelHit {
                hit: xpc_hit,
                hosted_panel_verified: true,
                verified_label_window: None,
            }))
        }
        XpcPanelWindowTopology::Rejected => Some(Ok(HostedPanelHit {
            hit: host_hit,
            hosted_panel_verified: false,
            verified_label_window: None,
        })),
    }
}
fn require_valid_delegate(status: i32, before: &str, after: &str) -> Result<()> {
    if status != 0 {
        return Err(fault(
            "delegate_identity_rejected",
            &format!(
                "Linked provider does not satisfy the supported system panel signature requirement: {status}. Explicitly select other applications; do not widen automatically."
            ),
        ));
    }
    if before != after {
        return Err(fault(
            "delegate_process_changed",
            "Hosted process changed during validation; no input.",
        ));
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_signature_and_changed_birth_never_authorize_delegation() {
        assert!(require_valid_delegate(0, "p:1", "p:1").is_ok());
        for code in [-67050, -1, 1] {
            assert!(require_valid_delegate(code, "p:1", "p:1").is_err());
        }
        assert!(require_valid_delegate(0, "p:1", "p:2").is_err());
    }

    #[test]
    fn host_remote_view_role_gate_and_geometry_enclosure_fail_closed() {
        for allowed in [
            Some("AXGroup"),
            Some("AXUnknown"),
            Some("AXScrollArea"),
            Some("AXSplitGroup"),
            Some("AXSheet"),
            Some("AXDialog"),
        ] {
            assert!(
                host_remote_view_role_allowed(allowed, false),
                "expected allowed host remote-view role {allowed:?}"
            );
        }
        // Bare AXWindow requires bound window to be a sheet/dialog (`AUDIT-20261214-001` P1-5).
        assert!(!host_remote_view_role_allowed(Some("AXWindow"), false));
        assert!(host_remote_view_role_allowed(Some("AXWindow"), true));

        for rejected in [
            None,
            Some("AXButton"),
            Some("AXTextField"),
            Some("AXSecureTextField"),
            Some("AXMenu"),
            Some("AXMenuItem"),
        ] {
            assert!(
                !host_remote_view_role_allowed(rejected, true),
                "interactive/unknown host role {rejected:?} must not bridge to XPC hit test"
            );
        }

        // Geometry enclosure positive & negative cases (`AUDIT-20261214-001` P1-5).
        let window_rect = Rect {
            x: 100.0,
            y: 100.0,
            w: 600.0,
            h: 400.0,
        };
        let host_rect = Rect {
            x: 110.0,
            y: 140.0,
            w: 580.0,
            h: 350.0,
        };
        let xpc_inside = Rect {
            x: 500.0,
            y: 440.0,
            w: 90.0,
            h: 28.0,
        };
        assert!(hosted_panel_geometry_enclosed(
            window_rect,
            host_rect,
            xpc_inside,
            [540.0, 452.0]
        ));
        // Point outside xpc_rect -> false.
        assert!(!hosted_panel_geometry_enclosed(
            window_rect,
            host_rect,
            xpc_inside,
            [200.0, 200.0]
        ));
        // XPC hit extending outside host_rect (unrelated floating XPC panel) -> false.
        let xpc_outside = Rect {
            x: 650.0,
            y: 440.0,
            w: 90.0,
            h: 28.0,
        };
        assert!(!hosted_panel_geometry_enclosed(
            window_rect,
            host_rect,
            xpc_outside,
            [680.0, 452.0]
        ));

        // Checked timeout rejects zero / sub-ms remaining budget without 5ms inflation (`P2-3`).
        assert_eq!(
            checked_xpc_timeout_secs(std::time::Duration::ZERO)
                .unwrap_err()
                .code,
            "ax_hit_settle_deadline"
        );
        assert_eq!(
            checked_xpc_timeout_secs(std::time::Duration::from_micros(500))
                .unwrap_err()
                .code,
            "ax_hit_settle_deadline"
        );
        let secs = checked_xpc_timeout_secs(std::time::Duration::from_millis(3)).unwrap();
        assert!((secs - 0.003).abs() < 1e-6);
        let capped = checked_xpc_timeout_secs(std::time::Duration::from_millis(200)).unwrap();
        assert!((capped - 0.050).abs() < 1e-6);

        // P2-R2: Absolute deadline exhausted during host probe fails closed before XPC call.
        let now = Instant::now();
        assert_eq!(
            remaining_xpc_timeout_secs(now, now).unwrap_err().code,
            "ax_hit_settle_deadline"
        );
        assert_eq!(
            remaining_xpc_timeout_secs(
                now + std::time::Duration::from_millis(45),
                now + std::time::Duration::from_millis(40),
            )
            .unwrap_err()
            .code,
            "ax_hit_settle_deadline"
        );
        let rem = remaining_xpc_timeout_secs(
            now + std::time::Duration::from_millis(30),
            now + std::time::Duration::from_millis(40),
        )
        .unwrap();
        assert!((rem - 0.010).abs() < 1e-6);

        // P1-R3: Verified XPC window selection threads XPC window into label equivalence.
        assert_eq!(*label_window_for_hit(&10u32, Some(&20u32)), 20);
        assert_eq!(*label_window_for_hit(&10u32, None), 10);

        // P1-R3-NEW-1: All 3 AppKit ViewBridge openAndSavePanelService window topologies
        // verify `xpc_hit` without discarding it, while unrelated foreign windows fail closed.
        assert_eq!(
            classify_xpc_panel_window_topology(Some(42), false, false, 42),
            XpcPanelWindowTopology::DedicatedXpcWindow
        );
        assert_eq!(
            classify_xpc_panel_window_topology(Some(10), true, false, 42),
            XpcPanelWindowTopology::HostBridgedWindow
        );
        assert_eq!(
            classify_xpc_panel_window_topology(None, false, true, 42),
            XpcPanelWindowTopology::ExactCrossPidParent
        );
        // Unverified missing AXWindow without exact CFEqual match -> Rejected.
        assert_eq!(
            classify_xpc_panel_window_topology(None, false, false, 42),
            XpcPanelWindowTopology::Rejected
        );
        // Foreign AXWindow not matching host window (even if node matches) -> Rejected.
        assert_eq!(
            classify_xpc_panel_window_topology(Some(999), false, true, 42),
            XpcPanelWindowTopology::Rejected
        );
    }
}
