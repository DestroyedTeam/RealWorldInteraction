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
/// (`RWI-TICKET-20261214-002` BUG-2). Rejects unrelated interactive host controls
/// (`AXButton`, `AXTextField`, `AXSecureTextField`, etc.).
fn host_remote_view_role_allowed(role: Option<&str>) -> bool {
    matches!(
        role,
        Some("AXGroup" | "AXUnknown" | "AXScrollArea" | "AXSheet" | "AXDialog" | "AXWindow")
    )
}

/// When `node` is an exact descendant hosted inside an Apple-signed
/// `com.apple.appkit.xpc.openAndSavePanelService` XPC process (`node_pid != bound_pid`),
/// host-side `AXUIElementCopyElementAtPosition(application, point)` stops at `NSRemoteView`.
/// This helper first verifies the host window is unoccluded at `point` (and hits a passive
/// host container/remote-view role on exact `window`), then performs a bounded hit test on
/// the validated XPC process so exact XPC controls resolve cleanly (`BUG-2`).
/// Returns `None` for normal same-PID elements or unvalidated foreign PIDs.
pub(super) fn hosted_panel_hit_test(
    application: &Cf,
    window: &Cf,
    node: &Cf,
    point: [f64; 2],
    timeout: std::time::Duration,
) -> Option<Result<(Cf, bool)>> {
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
    let host_same_window = host_hit.pid().ok() == Some(bound_pid)
        && metadata::same_owning_window(&host_hit, window, bound_pid) == Some(true)
        && ax_rect(&host_hit).ok().is_some_and(|r| r.contains(point));
    let host_role = host_hit.attr("AXRole").ok().and_then(|v| v.string().ok());
    if !host_same_window || !host_remote_view_role_allowed(host_role.as_deref()) {
        return Some(Ok((host_hit, false)));
    }
    let xpc_app = match unsafe { Cf::owned(ffi::AXUIElementCreateApplication(node_pid as i32)) } {
        Ok(app) => app,
        Err(err) => return Some(Err(err)),
    };
    let timeout_secs = timeout
        .min(std::time::Duration::from_millis(50))
        .as_secs_f32()
        .max(0.005);
    unsafe {
        ffi::AXUIElementSetMessagingTimeout(xpc_app.0, timeout_secs);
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
    Some(Ok((xpc_hit, true)))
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
    fn host_remote_view_role_gate_accepts_remote_containers_and_rejects_interactive_controls() {
        for allowed in [
            Some("AXGroup"),
            Some("AXUnknown"),
            Some("AXScrollArea"),
            Some("AXSheet"),
            Some("AXDialog"),
            Some("AXWindow"),
        ] {
            assert!(
                host_remote_view_role_allowed(allowed),
                "expected allowed host remote-view role {allowed:?}"
            );
        }
        for rejected in [
            None,
            Some("AXButton"),
            Some("AXTextField"),
            Some("AXSecureTextField"),
            Some("AXMenu"),
            Some("AXMenuItem"),
        ] {
            assert!(
                !host_remote_view_role_allowed(rejected),
                "interactive/unknown host role {rejected:?} must not bridge to XPC hit test"
            );
        }
    }
}
