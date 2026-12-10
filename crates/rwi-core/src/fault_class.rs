//! Shared, model-facing fault classification.
//!
//! A refusal must say *why* it happened so a caller does not mistake a
//! transient desktop condition for a permanent RWI safety ban. Three families:
//!
//! 1. `transient_input_held` / `user_active`: something (a human, another app)
//!    is using keyboard/mouse right now. Recoverable: wait `retry_after_ms`,
//!    re-observe, retry with a fresh `request_id`.
//! 2. `external_modal_detected` / `user_consent_dialog_required`: another
//!    application's or the OS's dialog (TCC/privacy, SecurityAgent,
//!    UserNotificationCenter, UAC, ...) is in the way or an OS permission is
//!    missing. Not an RWI ban: re-observe, ask the human to answer the OS
//!    dialog, or handle an ordinary dialog when authorized.
//! 3. `policy_denied`: a genuine RWI policy/authorization refusal.
//!
//! Classification is written into the existing `Fault::diagnostic` object, so
//! the wire schema stays backward compatible. It never grants authority,
//! never authorizes replay and never changes the safety decision itself.
use crate::Fault;
use serde_json::{Map, Value, json};

/// Diagnostic field names (kept stable for skills/docs).
pub const CLASSIFICATION: &str = "classification";
pub const RECOVERABLE: &str = "recoverable";
pub const RETRY_AFTER_MS: &str = "retry_after_ms";
pub const RWI_POLICY_DENIAL: &str = "rwi_policy_denial";
pub const MODEL_GUIDANCE: &str = "model_guidance";

/// Default wait before retrying when a key/button/modifier is held.
pub const TRANSIENT_INPUT_HELD_RETRY_AFTER_MS: u64 = 1_000;
/// Default wait before retrying after sustained foreground session activity.
pub const USER_ACTIVE_RETRY_AFTER_MS: u64 = 2_000;
/// Default wait before re-observing an external modal/dialog.
pub const EXTERNAL_MODAL_RETRY_AFTER_MS: u64 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultClass {
    TransientInputHeld,
    UserActive,
    ExternalModalDetected,
    UserConsentDialogRequired,
    PolicyDenied,
}

impl FaultClass {
    pub const ALL: [Self; 5] = [
        Self::TransientInputHeld,
        Self::UserActive,
        Self::ExternalModalDetected,
        Self::UserConsentDialogRequired,
        Self::PolicyDenied,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TransientInputHeld => "transient_input_held",
            Self::UserActive => "user_active",
            Self::ExternalModalDetected => "external_modal_detected",
            Self::UserConsentDialogRequired => "user_consent_dialog_required",
            Self::PolicyDenied => "policy_denied",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.as_str() == value)
    }

    /// Only a genuine RWI policy refusal is non-recoverable by waiting or by
    /// a human answering an OS prompt.
    pub fn recoverable(self) -> bool {
        !matches!(self, Self::PolicyDenied)
    }

    pub fn rwi_policy_denial(self) -> bool {
        matches!(self, Self::PolicyDenied)
    }

    /// `None` when waiting alone cannot resolve it (human or policy change).
    pub fn default_retry_after_ms(self) -> Option<u64> {
        match self {
            Self::TransientInputHeld => Some(TRANSIENT_INPUT_HELD_RETRY_AFTER_MS),
            Self::UserActive => Some(USER_ACTIVE_RETRY_AFTER_MS),
            Self::ExternalModalDetected => Some(EXTERNAL_MODAL_RETRY_AFTER_MS),
            Self::UserConsentDialogRequired | Self::PolicyDenied => None,
        }
    }

    pub fn guidance(self) -> &'static str {
        match self {
            Self::TransientInputHeld => {
                "Transient: a key, mouse button or modifier is currently held in this session (likely a human or another app). This is not an RWI policy denial. Wait about retry_after_ms, re-observe, then retry with a fresh request_id. RWI never injects release events or replays input."
            }
            Self::UserActive => {
                "Transient: the session had sustained recent clicks/keystrokes on the same foreground resource, so RWI yielded instead of competing. This is not an RWI policy denial. Wait about retry_after_ms, re-observe, then retry with a fresh request_id; if a human keeps working there, ask them before continuing."
            }
            Self::ExternalModalDetected => {
                "Another application's or the OS's dialog/modal is blocking or covering the target. This is not an RWI ban. Re-observe (computer.snapshot), then handle the dialog if you are authorized to, or tell the user which dialog needs attention and retry afterwards."
            }
            Self::UserConsentDialogRequired => {
                "An OS permission, privacy (TCC/UAC) or security prompt needs a human, or an OS permission is not granted. This is not an RWI ban. Tell the user exactly which system dialog or permission needs their click, wait for them, re-observe and retry."
            }
            Self::PolicyDenied => {
                "Genuine RWI policy/authorization refusal. Do not retry the same request unchanged; report it, or request the missing authorization through the documented flow."
            }
        }
    }
}

/// Codes whose meaning is fully known from the code alone.
pub fn class_for_code(code: &str) -> Option<FaultClass> {
    Some(match code {
        "native_input_resources_held" | "physical_input_active" | "user_input_active" => {
            FaultClass::TransientInputHeld
        }
        "user_active" => FaultClass::UserActive,
        "target_blocked"
        | "window_blocked_by_modal"
        | "window_disabled_or_modal_blocked"
        | "blocked_by_modal_window"
        | "blocked_by_owned_popup" => FaultClass::ExternalModalDetected,
        "secure_event_input_active"
        | "secure_event_input_enabled"
        | "input_permission_missing"
        | "accessibility_permission_missing"
        | "screen_capture_permission_missing"
        | "listen_event_permission_missing"
        | "screen_capture_denied" => FaultClass::UserConsentDialogRequired,
        "permission_denied"
        | "principal_denied"
        | "principal_permission_denied"
        | "authorization_required"
        | "existing_window_not_authorized"
        | "sensitive_target_refused"
        | "synthetic_native_forbidden"
        | "unauthorized_display"
        | "native_pin_denied"
        | "browser_permission_denied"
        | "browser_input_permission_denied"
        | "browser_snapshot_permission_denied"
        | "browser_policy_disabled" => FaultClass::PolicyDenied,
        _ => return None,
    })
}

/// Codes for which read-only on-screen modal evidence explains the failure.
fn modal_evidence_applies(code: &str) -> bool {
    matches!(
        code,
        "foreground_changed"
            | "foreground_identity_unavailable"
            | "foreground_identity_unknown"
            | "native_foreground_changed"
            | "target_blocked"
            | "window_blocked_by_modal"
            | "window_disabled_or_modal_blocked"
            | "user_active"
            | "focus_application_custody_unknown"
            | "window_local_custody_changed"
            | "activation_not_observed"
            | "activation_yielded"
    )
}

fn class_for_interruption(value: &str) -> Option<FaultClass> {
    match value {
        "protected_security_modal" | "elevated_uipi_modal" | "os_privacy_consent_dialog" => {
            Some(FaultClass::UserConsentDialogRequired)
        }
        "dismissible_os_dialog" => Some(FaultClass::ExternalModalDetected),
        _ => None,
    }
}

fn row_class(row: &Value) -> Option<FaultClass> {
    let class = row
        .get("interruption_class")
        .or_else(|| row.get("primary_class"))
        .and_then(Value::as_str)
        .and_then(class_for_interruption);
    if class.is_some() {
        return class;
    }
    if row.get("requires_human_action") == Some(&Value::Bool(true)) {
        return Some(FaultClass::UserConsentDialogRequired);
    }
    (row.get("system_modal_likely") == Some(&Value::Bool(true)))
        .then_some(FaultClass::ExternalModalDetected)
}

fn stronger(a: Option<FaultClass>, b: Option<FaultClass>) -> Option<FaultClass> {
    let rank = |c: Option<FaultClass>| match c {
        Some(FaultClass::UserConsentDialogRequired) => 2,
        Some(FaultClass::ExternalModalDetected) => 1,
        _ => 0,
    };
    if rank(b) > rank(a) { b } else { a }
}

/// Pure: derive an external-modal class from already-sampled, read-only
/// window evidence (`top_on_screen_windows`, `occluding_windows`,
/// `interruption`, `system_modal_present`). Never probes anything.
pub fn class_from_modal_evidence(evidence: &Value) -> Option<FaultClass> {
    let mut best = None;
    for key in [
        "top_on_screen_windows",
        "occluding_windows",
        "popups",
        "modal_windows",
    ] {
        if let Some(rows) = evidence.get(key).and_then(Value::as_array) {
            for row in rows.iter().take(64) {
                best = stronger(best, row_class(row));
            }
        }
    }
    if let Some(interruption) = evidence.get("interruption") {
        best = stronger(best, row_class(interruption));
        if let Some(top) = interruption.get("top_interrupter") {
            best = stronger(best, row_class(top));
        }
    }
    for nested in ["foreground_diagnostics", "modal_evidence"] {
        if let Some(inner) = evidence.get(nested).filter(|v| v.is_object()) {
            best = stronger(best, class_from_modal_evidence(inner));
        }
    }
    if best.is_none() && evidence.get("system_modal_present") == Some(&Value::Bool(true)) {
        best = Some(FaultClass::ExternalModalDetected);
    }
    best
}

/// Pure: full classification for an error code plus its optional diagnostic.
/// Genuine RWI policy denials (`PolicyDenied`) can never be downgraded by any
/// diagnostic field. Otherwise an explicit `diagnostic.classification` set at
/// the source wins over inferred modal evidence.
pub fn classify(code: &str, diagnostic: Option<&Value>) -> Option<FaultClass> {
    let by_code = class_for_code(code);
    if by_code == Some(FaultClass::PolicyDenied) {
        return by_code;
    }
    if let Some(explicit) = diagnostic
        .and_then(|d| d.get(CLASSIFICATION))
        .and_then(Value::as_str)
        .and_then(FaultClass::parse)
    {
        return Some(explicit);
    }
    if modal_evidence_applies(code)
        && let Some(modal) = diagnostic.and_then(class_from_modal_evidence)
    {
        return Some(modal);
    }
    by_code
}

fn object(diagnostic: &mut Value) -> &mut Map<String, Value> {
    if !diagnostic.is_object() {
        let previous = std::mem::take(diagnostic);
        *diagnostic = if previous.is_null() {
            json!({})
        } else {
            json!({ "detail": previous })
        };
    }
    diagnostic.as_object_mut().expect("diagnostic object")
}

/// Write the classification fields into a diagnostic value (object-wrapped
/// when needed). `retry_after_ms` falls back to the class default.
pub fn annotate_value(diagnostic: &mut Value, class: FaultClass, retry_after_ms: Option<u64>) {
    let map = object(diagnostic);
    map.insert(CLASSIFICATION.into(), json!(class.as_str()));
    map.insert(RECOVERABLE.into(), json!(class.recoverable()));
    match (class != FaultClass::PolicyDenied)
        .then(|| retry_after_ms.or_else(|| class.default_retry_after_ms()))
        .flatten()
    {
        Some(ms) => {
            map.insert(RETRY_AFTER_MS.into(), json!(ms));
        }
        None => {
            map.remove(RETRY_AFTER_MS);
        }
    }
    map.insert(RWI_POLICY_DENIAL.into(), json!(class.rwi_policy_denial()));
    map.insert(MODEL_GUIDANCE.into(), json!(class.guidance()));
}

/// Attach a classification to a fault at its source.
pub fn annotate(fault: &mut Fault, class: FaultClass, retry_after_ms: Option<u64>) {
    let mut diagnostic = fault
        .diagnostic
        .take()
        .map(|boxed| *boxed)
        .unwrap_or(Value::Null);
    annotate_value(&mut diagnostic, class, retry_after_ms);
    fault.diagnostic = Some(Box::new(diagnostic));
}

/// Builder form of [`annotate`].
pub fn classified(mut fault: Fault, class: FaultClass, retry_after_ms: Option<u64>) -> Fault {
    annotate(&mut fault, class, retry_after_ms);
    fault
}

/// Classify a fault from its own code/diagnostic when no source set one.
pub fn annotate_fault(fault: &mut Fault) -> Option<FaultClass> {
    let class = classify(&fault.code, fault.diagnostic.as_deref())?;
    let retry = fault
        .diagnostic
        .as_deref()
        .and_then(|d| d.get(RETRY_AFTER_MS))
        .and_then(Value::as_u64);
    annotate(fault, class, retry);
    Some(class)
}

/// Classify a device/gateway error payload (`{"code", "message", "diagnostic"?}`)
/// in place. Unknown codes without modal evidence are left untouched.
pub fn annotate_error_data(data: &mut Value) -> Option<FaultClass> {
    let code = data.get("code").and_then(Value::as_str)?.to_owned();
    let class = classify(&code, data.get("diagnostic"))?;
    let retry = data
        .get("diagnostic")
        .and_then(|d| d.get(RETRY_AFTER_MS))
        .and_then(Value::as_u64);
    let map = data.as_object_mut()?;
    let diagnostic = map.entry("diagnostic").or_insert(Value::Null);
    annotate_value(diagnostic, class, retry);
    Some(class)
}

/// Compact summary for aggregate results (e.g. a batch's first error).
pub fn summary(class: FaultClass, retry_after_ms: Option<u64>) -> Value {
    let mut value = Value::Null;
    annotate_value(&mut value, class, retry_after_ms);
    value
}

#[cfg(test)]
#[path = "fault_class_tests.rs"]
mod tests;
