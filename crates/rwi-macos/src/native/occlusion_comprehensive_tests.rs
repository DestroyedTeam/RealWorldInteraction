use super::{
    InterruptionClass, OcclusionSummary, title_indicates_dismissible_sheet,
    title_indicates_security_auth,
};
use serde_json::json;

#[test]
fn macos_occlusion_none_security_title_is_false() {
    assert!(!title_indicates_security_auth(None));
}
#[test]
fn macos_occlusion_password_title_is_security() {
    assert!(title_indicates_security_auth(Some("Password Required")));
}
#[test]
fn macos_occlusion_localized_auth_title_is_security() {
    assert!(title_indicates_security_auth(Some("需要授权")));
}
#[test]
fn macos_occlusion_unrelated_title_is_not_security() {
    assert!(!title_indicates_security_auth(Some("Project Notes")));
}
#[test]
fn macos_occlusion_empty_sheet_title_is_false() {
    assert!(!title_indicates_dismissible_sheet(Some("   ")));
}
#[test]
fn macos_occlusion_save_sheet_is_dismissible() {
    assert!(title_indicates_dismissible_sheet(Some("Save As")));
}
#[test]
fn macos_occlusion_open_sheet_is_dismissible() {
    assert!(title_indicates_dismissible_sheet(Some("Open")));
}
#[test]
fn macos_occlusion_security_title_not_dismissible_sheet() {
    assert!(!title_indicates_dismissible_sheet(Some("Authentication")));
}
#[test]
fn macos_occlusion_protected_modal_requires_human() {
    assert!(InterruptionClass::ProtectedSecurityModal.requires_human_action());
}
#[test]
fn macos_occlusion_ordinary_modal_does_not_require_human() {
    assert!(!InterruptionClass::OrdinaryAppInterruption.requires_human_action());
}
#[test]
fn macos_occlusion_security_recommendation_is_wait() {
    assert_eq!(
        InterruptionClass::ProtectedSecurityModal.recommended_action(),
        "escalate_to_human_and_wait"
    );
}
#[test]
fn macos_occlusion_dismissible_recommendation_is_inspect() {
    assert_eq!(
        InterruptionClass::DismissibleOsDialog.recommended_action(),
        "inspect_or_dismiss_dialog"
    );
}
#[test]
fn macos_occlusion_ordinary_recommendation_is_reclaim() {
    assert_eq!(
        InterruptionClass::OrdinaryAppInterruption.recommended_action(),
        "inspect_dismiss_or_reclaim_foreground"
    );
}
#[test]
fn macos_occlusion_summary_without_occlusion_is_minimal() {
    let mut v = json!({"seed":true});
    OcclusionSummary {
        window_occluded: false,
        occluding_windows: vec![],
        total_occluding_windows: 0,
        system_modal_present: false,
        primary_interruption: None,
        primary_interrupter: None,
        owned_popups: vec![],
        desktop_system_modals: vec![],
    }
    .apply_to(&mut v);
    assert_eq!(v["window_occluded"], false);
    assert!(v.get("interruption").is_none());
    assert!(v.get("desktop_system_modals").is_none());
}
#[test]
fn macos_occlusion_summary_with_occlusion_preserves_total() {
    let mut v = json!({});
    OcclusionSummary {
        window_occluded: true,
        occluding_windows: vec![],
        total_occluding_windows: 3,
        system_modal_present: true,
        primary_interruption: Some(InterruptionClass::ProtectedSecurityModal),
        primary_interrupter: None,
        owned_popups: vec![],
        desktop_system_modals: vec![],
    }
    .apply_to(&mut v);
    assert_eq!(v["occluding_windows_total"], 3);
    assert_eq!(v["system_modal_present"], true);
}
#[test]
fn macos_occlusion_summary_emits_interruption_class() {
    let mut v = json!({});
    OcclusionSummary {
        window_occluded: true,
        occluding_windows: vec![],
        total_occluding_windows: 1,
        system_modal_present: false,
        primary_interruption: Some(InterruptionClass::OrdinaryAppInterruption),
        primary_interrupter: None,
        owned_popups: vec![],
        desktop_system_modals: vec![],
    }
    .apply_to(&mut v);
    assert_eq!(
        v["interruption"]["primary_class"],
        "ordinary_app_interruption"
    );
}
#[test]
fn macos_occlusion_summary_does_not_emit_empty_owned_popups() {
    let mut v = json!({});
    OcclusionSummary {
        window_occluded: true,
        occluding_windows: vec![],
        total_occluding_windows: 1,
        system_modal_present: false,
        primary_interruption: None,
        primary_interrupter: None,
        owned_popups: vec![],
        desktop_system_modals: vec![],
    }
    .apply_to(&mut v);
    assert!(v.get("owned_popups").is_none());
}
#[test]
fn macos_occlusion_summary_keeps_seed_nonobject_safe() {
    let mut v = json!(null);
    OcclusionSummary {
        window_occluded: true,
        occluding_windows: vec![],
        total_occluding_windows: 1,
        system_modal_present: true,
        primary_interruption: None,
        primary_interrupter: None,
        owned_popups: vec![],
        desktop_system_modals: vec![],
    }
    .apply_to(&mut v);
    assert!(v.is_null());
}
#[test]
fn macos_occlusion_summary_decouples_advisory_dismissible_modal_from_blocking_security_modal() {
    let mut advisory = json!({});
    OcclusionSummary {
        window_occluded: true,
        occluding_windows: vec![],
        total_occluding_windows: 1,
        system_modal_present: false,
        primary_interruption: Some(InterruptionClass::OrdinaryAppInterruption),
        primary_interrupter: None,
        owned_popups: vec![],
        desktop_system_modals: vec![super::DesktopSystemModal {
            window: "cgwindow:20".into(),
            pid: 500,
            owner_name: "CoreServicesUIAgent".into(),
            title: Some("Blender".into()),
            interruption_class: InterruptionClass::DismissibleOsDialog,
            requires_human_action: false,
            recommended_action: "inspect_or_dismiss_dialog",
            display: None,
            rectangle: Some([2000.0, 300.0, 420.0, 220.0]),
            semantic_only: true,
        }],
    }
    .apply_to(&mut advisory);
    assert_eq!(advisory["system_modal_present"], false);
    assert_eq!(
        advisory["desktop_system_modals"][0]["owner_name"],
        "CoreServicesUIAgent"
    );

    let mut blocking = json!({});
    OcclusionSummary {
        window_occluded: true,
        occluding_windows: vec![],
        total_occluding_windows: 1,
        system_modal_present: false,
        primary_interruption: Some(InterruptionClass::OrdinaryAppInterruption),
        primary_interrupter: None,
        owned_popups: vec![],
        desktop_system_modals: vec![super::DesktopSystemModal {
            window: "cgwindow:30".into(),
            pid: 600,
            owner_name: "SecurityAgent".into(),
            title: None,
            interruption_class: InterruptionClass::ProtectedSecurityModal,
            requires_human_action: true,
            recommended_action: "escalate_to_human_and_wait",
            display: None,
            rectangle: Some([600.0, 300.0, 440.0, 240.0]),
            semantic_only: false,
        }],
    }
    .apply_to(&mut blocking);
    assert_eq!(blocking["system_modal_present"], true);
    assert_eq!(
        blocking["desktop_system_modals"][0]["owner_name"],
        "SecurityAgent"
    );
}
