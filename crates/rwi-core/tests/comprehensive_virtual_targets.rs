//! Offline contracts for nested VM, emulator and cross-host target identity.
use rwi_core::Identity;
use rwi_core::lifecycle::{
    ApplicationIdentity, LaunchPermission, LifecycleGrant, WindowEvidence, WindowIdentity,
    WindowPresentation, valid_windows_path,
};

fn identity() -> Identity {
    Identity {
        host: "mac-host".into(),
        guest: Some("debian-13-vm".into()),
        session: "session-a".into(),
        seat: "seat-1".into(),
        desktop: "desktop-a".into(),
    }
}

fn evidence(facts: Option<(bool, Option<bool>, bool, bool)>) -> WindowEvidence {
    WindowEvidence {
        key: WindowIdentity {
            window: "vm-window".into(),
            pid: 42,
            process_created: 7,
            native_epoch: "epoch-a".into(),
        },
        application: ApplicationIdentity {
            executable: r"C:\Nexusoid\Nexusoid.exe".into(),
            sha256: "a".repeat(64),
        },
        title: "Nexusoid Debugging".into(),
        foreground: true,
        candidate_facts: facts.map(|(visible, cloaked, owned, owner_chain_complete)| {
            rwi_core::lifecycle::WindowCandidateFacts {
                visible,
                cloaked,
                owned,
                owner_chain_complete,
            }
        }),
    }
}

fn launch() -> LaunchPermission {
    LaunchPermission {
        authorization_id: "launch-1".into(),
        application: ApplicationIdentity {
            executable: r"C:\Nexusoid\Nexusoid.exe".into(),
            sha256: "a".repeat(64),
        },
        arguments: vec!["--profile".into(), r"C:\Temp\rwi-profile".into()],
        allowed_files: vec![],
        observed_applications: vec![],
        observed_packages: vec![],
        allowed_existing_windows: vec![],
        application_startup_effects_authorized: true,
    }
}

fn grant() -> LifecycleGrant {
    LifecycleGrant {
        run_id: "run-1".into(),
        route_vm_id: String::new(),
        expected_identity: identity(),
        expires_unix_ms: 2_000,
        launches: vec![launch()],
        activations: vec![],
    }
}

#[test]
fn virtual_identity_key_changes_with_host() {
    let mut other = identity();
    other.host = "windows-host".into();
    assert_ne!(identity().key(), other.key());
}

#[test]
fn virtual_identity_key_changes_with_guest() {
    let mut other = identity();
    other.guest = Some("windows-macos-vm".into());
    assert_ne!(identity().key(), other.key());
}

#[test]
fn virtual_identity_key_changes_when_guest_is_absent() {
    let mut other = identity();
    other.guest = None;
    assert_ne!(identity().key(), other.key());
}

#[test]
fn virtual_identity_key_changes_with_session() {
    let mut other = identity();
    other.session = "session-b".into();
    assert_ne!(identity().key(), other.key());
}

#[test]
fn virtual_identity_key_changes_with_seat() {
    let mut other = identity();
    other.seat = "seat-2".into();
    assert_ne!(identity().key(), other.key());
}

#[test]
fn virtual_identity_key_changes_with_desktop() {
    let mut other = identity();
    other.desktop = "desktop-b".into();
    assert_ne!(identity().key(), other.key());
}

#[test]
fn virtual_identity_key_is_stable_for_same_nested_route() {
    assert_eq!(identity().key(), identity().key());
}

#[test]
fn virtual_identity_roundtrips_nested_route_fields() {
    let encoded = serde_json::to_value(identity()).unwrap();
    let decoded: Identity = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded, identity());
}

#[test]
fn virtual_window_without_candidate_facts_is_not_interactive() {
    assert!(!evidence(None).interactive_root());
}

#[test]
fn virtual_window_invisible_candidate_is_not_interactive() {
    assert!(!evidence(Some((false, Some(false), false, true))).interactive_root());
}

#[test]
fn virtual_window_unknown_cloak_is_not_interactive() {
    assert!(!evidence(Some((true, None, false, true))).interactive_root());
}

#[test]
fn virtual_window_cloaked_candidate_is_not_interactive() {
    assert!(!evidence(Some((true, Some(true), false, true))).interactive_root());
}

#[test]
fn virtual_window_owned_popup_is_not_interactive_root() {
    assert!(!evidence(Some((true, Some(false), true, true))).interactive_root());
}

#[test]
fn virtual_window_incomplete_owner_chain_is_not_interactive() {
    assert!(!evidence(Some((true, Some(false), false, false))).interactive_root());
}

#[test]
fn virtual_window_visible_unowned_complete_root_is_interactive() {
    assert!(evidence(Some((true, Some(false), false, true))).interactive_root());
}

#[test]
fn virtual_window_owned_and_incomplete_fails_closed() {
    assert!(!evidence(Some((true, Some(false), true, false))).interactive_root());
}

#[test]
fn virtual_presentation_hidden_cannot_restore() {
    let p = WindowPresentation {
        visible: false,
        minimized: true,
        cloaked: Some(false),
        usable_geometry: true,
    };
    assert!(!p.restore_eligible());
}

#[test]
fn virtual_presentation_unminimized_cannot_restore() {
    let p = WindowPresentation {
        visible: true,
        minimized: false,
        cloaked: Some(false),
        usable_geometry: true,
    };
    assert!(!p.restore_eligible());
}

#[test]
fn virtual_presentation_unknown_cloak_cannot_restore() {
    let p = WindowPresentation {
        visible: true,
        minimized: true,
        cloaked: None,
        usable_geometry: true,
    };
    assert!(!p.restore_eligible());
}

#[test]
fn virtual_presentation_cloaked_window_cannot_restore() {
    let p = WindowPresentation {
        visible: true,
        minimized: true,
        cloaked: Some(true),
        usable_geometry: true,
    };
    assert!(!p.restore_eligible());
}

#[test]
fn virtual_presentation_minimized_visible_window_can_restore() {
    let p = WindowPresentation {
        visible: true,
        minimized: true,
        cloaked: Some(false),
        usable_geometry: false,
    };
    assert!(p.restore_eligible());
}

#[test]
fn virtual_presentation_hidden_is_not_presented() {
    let p = WindowPresentation {
        visible: false,
        minimized: false,
        cloaked: Some(false),
        usable_geometry: true,
    };
    assert!(!p.presented());
}

#[test]
fn virtual_presentation_minimized_is_not_presented() {
    let p = WindowPresentation {
        visible: true,
        minimized: true,
        cloaked: Some(false),
        usable_geometry: true,
    };
    assert!(!p.presented());
}

#[test]
fn virtual_presentation_unknown_cloak_is_not_presented() {
    let p = WindowPresentation {
        visible: true,
        minimized: false,
        cloaked: None,
        usable_geometry: true,
    };
    assert!(!p.presented());
}

#[test]
fn virtual_presentation_without_geometry_is_not_presented() {
    let p = WindowPresentation {
        visible: true,
        minimized: false,
        cloaked: Some(false),
        usable_geometry: false,
    };
    assert!(!p.presented());
}

#[test]
fn virtual_presentation_visible_unminimized_uncloaked_with_geometry_is_presented() {
    let p = WindowPresentation {
        visible: true,
        minimized: false,
        cloaked: Some(false),
        usable_geometry: true,
    };
    assert!(p.presented());
}

#[test]
fn virtual_windows_path_accepts_normal_temp_path() {
    assert!(valid_windows_path(r"C:\Temp\Nexusoid\fixture.txt"));
}

#[test]
fn virtual_windows_path_accepts_extended_prefix() {
    assert!(valid_windows_path(r"\\?\C:\Temp\Nexusoid\fixture.txt"));
}

#[test]
fn virtual_windows_path_rejects_relative_path() {
    assert!(!valid_windows_path(r"Temp\fixture.txt"));
}

#[test]
fn virtual_windows_path_rejects_forward_slash() {
    assert!(!valid_windows_path(r"C:\Temp/Nexusoid"));
}

#[test]
fn virtual_windows_path_rejects_embedded_drive_separator() {
    assert!(!valid_windows_path(r"C:\Temp:bad"));
}

#[test]
fn virtual_windows_path_rejects_dot_segments() {
    assert!(!valid_windows_path(r"C:\Temp\..\fixture.txt"));
}

#[test]
fn virtual_windows_path_rejects_trailing_space() {
    assert!(!valid_windows_path(r"C:\Temp\fixture.txt "));
}

#[test]
fn virtual_windows_path_rejects_trailing_dot() {
    assert!(!valid_windows_path(r"C:\Temp\fixture.txt."));
}

#[test]
fn virtual_windows_path_rejects_nul() {
    assert!(!valid_windows_path("C:\\Temp\\bad\0fixture"));
}

#[test]
fn virtual_window_identity_roundtrips_native_epoch() {
    let window = evidence(None).key;
    let encoded = serde_json::to_value(&window).unwrap();
    let decoded: WindowIdentity = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.native_epoch, "epoch-a");
    assert_eq!(decoded.pid, 42);
}

#[test]
fn virtual_application_identity_keeps_digest_opaque() {
    let app = evidence(None).application;
    assert_eq!(app.sha256.len(), 64);
    assert_eq!(app.executable, r"C:\Nexusoid\Nexusoid.exe");
}

#[test]
fn virtual_lifecycle_grant_accepts_matching_guest_route() {
    assert!(grant().validate(&identity(), 1_000).is_ok());
}

#[test]
fn virtual_lifecycle_grant_accepts_canonical_vm_uuid() {
    let mut g = grant();
    g.route_vm_id = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into();
    assert!(g.validate(&identity(), 1_000).is_ok());
}

#[test]
fn virtual_lifecycle_grant_rejects_noncanonical_vm_uuid() {
    let mut g = grant();
    g.route_vm_id = "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE".into();
    assert_eq!(
        g.validate(&identity(), 1_000).unwrap_err().code,
        "invalid_lifecycle_grant"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_unknown_vm_route() {
    let mut g = grant();
    g.route_vm_id = "vm-not-a-uuid".into();
    assert_eq!(
        g.validate(&identity(), 1_000).unwrap_err().code,
        "invalid_lifecycle_grant"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_host_mismatch() {
    let mut other = identity();
    other.host = "other-host".into();
    assert_eq!(
        grant().validate(&other, 1_000).unwrap_err().code,
        "session_mismatch"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_guest_mismatch() {
    let mut other = identity();
    other.guest = Some("other-vm".into());
    assert_eq!(
        grant().validate(&other, 1_000).unwrap_err().code,
        "session_mismatch"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_session_mismatch() {
    let mut other = identity();
    other.session = "other-session".into();
    assert_eq!(
        grant().validate(&other, 1_000).unwrap_err().code,
        "session_mismatch"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_expired_reservation() {
    assert_eq!(
        grant().validate(&identity(), 2_000).unwrap_err().code,
        "lifecycle_grant_expired"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_expiry_over_one_hour() {
    let mut g = grant();
    g.expires_unix_ms = 3_601_001;
    assert_eq!(
        g.validate(&identity(), 1_000).unwrap_err().code,
        "lifecycle_grant_expired"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_empty_permission_set() {
    let mut g = grant();
    g.launches.clear();
    assert_eq!(
        g.validate(&identity(), 1_000).unwrap_err().code,
        "invalid_lifecycle_grant"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_duplicate_authorizations() {
    let mut g = grant();
    g.launches.push(launch());
    assert_eq!(
        g.validate(&identity(), 1_000).unwrap_err().code,
        "invalid_launch_permission"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_bad_application_digest() {
    let mut g = grant();
    g.launches[0].application.sha256 = "not-a-sha".into();
    assert_eq!(
        g.validate(&identity(), 1_000).unwrap_err().code,
        "invalid_launch_permission"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_relative_application_path() {
    let mut g = grant();
    g.launches[0].application.executable = "Nexusoid.exe".into();
    assert_eq!(
        g.validate(&identity(), 1_000).unwrap_err().code,
        "invalid_launch_permission"
    );
}

#[test]
fn virtual_lifecycle_grant_rejects_nul_in_guest_arguments() {
    let mut g = grant();
    g.launches[0].arguments.push("bad\0arg".into());
    assert_eq!(
        g.validate(&identity(), 1_000).unwrap_err().code,
        "invalid_launch_permission"
    );
}
