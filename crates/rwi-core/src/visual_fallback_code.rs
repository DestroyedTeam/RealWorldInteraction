//! Caller-facing error code for degraded visual-only observations.
//!
//! `missing_binding_fault` may surface the native AX error code recorded alongside a
//! visual-only frame, but never an authentication/lease/journal/cancellation policy code:
//! those carry side-effect or retry semantics that a degraded capture must not forge.
//! The raw `ax_error` object is still preserved inside the fault diagnostic.
use crate::fault_class::class_for_code;

fn is_valid_snake_case_error_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 || !bytes[0].is_ascii_lowercase() {
        return false;
    }
    let last = bytes[bytes.len() - 1];
    if !(last.is_ascii_lowercase() || last.is_ascii_digit()) {
        return false;
    }
    let mut prev_underscore = false;
    for &b in bytes {
        match b {
            b'a'..=b'z' | b'0'..=b'9' => prev_underscore = false,
            b'_' if !prev_underscore => prev_underscore = true,
            _ => return false,
        }
    }
    true
}

fn is_reserved_visual_fallback_code(code: &str) -> bool {
    // AUDIT-20261214-013 P1-2: reserve every classified fault (user_active, modal/disabled
    // targets, TCC/permission classes, policy denial, ...) and every batch hard-abort code,
    // not only `PolicyDenied`. `window_missing` and `ax_attribute_unavailable` are unclassified
    // and remain allowed to pass through.
    if class_for_code(code).is_some() {
        return true;
    }
    matches!(
        code,
        "unauthorized"
            | "unauthenticated"
            | "authentication_required"
            | "authentication_failed"
            | "forbidden"
            | "access_denied"
            | "policy_denied"
            | "lease_required"
            | "lease_error"
            | "lease_expired"
            | "lease_expired_during_dispatch"
            | "lease_conflict"
            | "desktop_busy"
            | "target_leased"
            | "invalid_lease_ttl"
            | "uncertain_journal"
            | "idempotency_conflict"
            | "receipt_error"
            | "journal_error"
            | "journal_corrupt"
            | "cancelled"
            | "canceled"
            | "operation_cancelled"
            | "operation_deadline"
            | "operation_finishing"
            | "operation_id_reused"
            | "operation_registry_unavailable"
            | "unknown_operation"
            | "invalid_operation_id"
            | "resource_release_uncertain"
            | "drag_interrupted_user_active"
            | "input_domain_fenced"
            | "batch_window_geometry_changed"
            | "session_mismatch"
            | "session_or_process_changed"
            | "window_epoch_changed"
            | "desktop_locked"
            | "screen_locked"
            | "target_excluded"
            | "excluded_application"
    ) || code.starts_with("auth_")
        || code.starts_with("authorization_")
        || code.starts_with("permission_")
        || code.starts_with("principal_")
        || code.starts_with("lease_")
        || code.starts_with("journal_")
        || code.starts_with("receipt_")
        || code.starts_with("idempotency_")
        || code.starts_with("operation_")
        || code.ends_with("_journal")
}

pub(crate) fn sanitize_visual_fallback_code(raw: Option<&str>) -> &str {
    raw.filter(|code| {
        is_valid_snake_case_error_code(code) && !is_reserved_visual_fallback_code(code)
    })
    .unwrap_or("ax_binding_unavailable")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legitimate_visual_fallback_codes_pass_through() {
        assert_eq!(
            sanitize_visual_fallback_code(Some("ax_attribute_unavailable")),
            "ax_attribute_unavailable"
        );
        assert_eq!(
            sanitize_visual_fallback_code(Some("window_missing")),
            "window_missing"
        );
    }

    #[test]
    fn every_classified_fault_and_batch_hard_abort_code_is_reserved() {
        // Complete FaultClass coverage through the classifier itself.
        for code in [
            "native_input_resources_held",
            "physical_input_active",
            "user_input_active",
            "user_active",
            "target_blocked",
            "window_blocked_by_modal",
            "window_disabled_or_modal_blocked",
            "blocked_by_modal_window",
            "blocked_by_owned_popup",
            "secure_event_input_active",
            "secure_event_input_enabled",
            "input_permission_missing",
            "accessibility_permission_missing",
            "screen_capture_permission_missing",
            "listen_event_permission_missing",
            "screen_capture_denied",
            "permission_denied",
            "principal_denied",
            "principal_permission_denied",
            "authorization_required",
            "existing_window_not_authorized",
            "sensitive_target_refused",
            "synthetic_native_forbidden",
            "unauthorized_display",
            "native_pin_denied",
            "browser_permission_denied",
            "browser_input_permission_denied",
            "browser_snapshot_permission_denied",
            "browser_policy_disabled",
            // batch::hard_abort_code and other reserved window/session/input fences.
            "drag_interrupted_user_active",
            "input_domain_fenced",
            "batch_window_geometry_changed",
            "session_mismatch",
            "session_or_process_changed",
            "window_epoch_changed",
            "desktop_locked",
            "screen_locked",
            "target_excluded",
            "excluded_application",
        ] {
            assert_eq!(
                sanitize_visual_fallback_code(Some(code)),
                "ax_binding_unavailable",
                "reserved code `{code}` must not surface"
            );
        }
    }
}
