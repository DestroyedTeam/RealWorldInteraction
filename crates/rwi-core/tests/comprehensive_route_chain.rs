//! Offline route/grant contracts for nested and cyclic RWI control paths.
use rwi_core::Identity;
use rwi_core::lifecycle::{ApplicationIdentity, LaunchPermission, LifecycleGrant};

fn id(host: &str, guest: Option<&str>) -> Identity {
    Identity {
        host: host.into(),
        guest: guest.map(str::to_owned),
        session: "s1".into(),
        seat: "seat1".into(),
        desktop: "d1".into(),
    }
}

fn launch(number: usize) -> LaunchPermission {
    LaunchPermission {
        authorization_id: format!("launch-{number}"),
        application: ApplicationIdentity {
            executable: r"C:\Nexusoid\Nexusoid.exe".into(),
            sha256: "b".repeat(64),
        },
        arguments: vec![format!("--hop={number}")],
        allowed_files: vec![],
        observed_applications: vec![],
        observed_packages: vec![],
        allowed_existing_windows: vec![],
        application_startup_effects_authorized: true,
    }
}

fn grant(expected: Identity) -> LifecycleGrant {
    LifecycleGrant {
        run_id: "chain-run".into(),
        route_vm_id: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into(),
        expected_identity: expected,
        expires_unix_ms: 50_000,
        launches: vec![launch(0)],
        activations: vec![],
    }
}

#[test]
fn route_chain_three_hops_have_distinct_identity_keys() {
    let keys = [
        id("mac", Some("win11")),
        id("win11", Some("mac-vm")),
        id("mac-vm", Some("debian13")),
    ]
    .map(|value| value.key());
    assert!(keys[0] != keys[1] && keys[1] != keys[2] && keys[0] != keys[2]);
}

#[test]
fn route_chain_reverse_cycle_preserves_identity_set() {
    let forward = [id("mac", Some("win11")), id("win11", Some("mac"))];
    let reverse = [id("win11", Some("mac")), id("mac", Some("win11"))];
    assert_eq!(forward[0].key(), reverse[1].key());
    assert_eq!(forward[1].key(), reverse[0].key());
}

#[test]
fn route_chain_guest_transition_changes_key() {
    assert_ne!(
        id("mac", Some("sim-a")).key(),
        id("mac", Some("sim-b")).key()
    );
}

#[test]
fn route_chain_host_transition_changes_key() {
    assert_ne!(id("mac", Some("vm")).key(), id("windows", Some("vm")).key());
}

#[test]
fn route_chain_session_transition_changes_key() {
    let mut changed = id("mac", Some("vm"));
    changed.session = "s2".into();
    assert_ne!(id("mac", Some("vm")).key(), changed.key());
}

#[test]
fn route_chain_seat_transition_changes_key() {
    let mut changed = id("mac", Some("vm"));
    changed.seat = "seat2".into();
    assert_ne!(id("mac", Some("vm")).key(), changed.key());
}

#[test]
fn route_chain_desktop_transition_changes_key() {
    let mut changed = id("mac", Some("vm"));
    changed.desktop = "d2".into();
    assert_ne!(id("mac", Some("vm")).key(), changed.key());
}

#[test]
fn route_chain_matching_grant_validates_at_each_hop() {
    for route in [
        id("mac", Some("win11")),
        id("win11", Some("mac-vm")),
        id("mac-vm", Some("debian13")),
    ] {
        assert!(grant(route.clone()).validate(&route, 1_000).is_ok());
    }
}

#[test]
fn route_chain_host_mismatch_is_rejected() {
    let expected = id("mac", Some("win11"));
    assert_eq!(
        grant(expected)
            .validate(&id("windows", Some("win11")), 1_000)
            .unwrap_err()
            .code,
        "session_mismatch"
    );
}

#[test]
fn route_chain_guest_mismatch_is_rejected() {
    let expected = id("mac", Some("win11"));
    assert_eq!(
        grant(expected)
            .validate(&id("mac", Some("win10")), 1_000)
            .unwrap_err()
            .code,
        "session_mismatch"
    );
}

#[test]
fn route_chain_canonical_uuid_is_required() {
    assert!(
        grant(id("mac", Some("win11")))
            .validate(&id("mac", Some("win11")), 1_000)
            .is_ok()
    );
    let mut malformed = grant(id("mac", Some("win11")));
    malformed.route_vm_id = "{aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee}".into();
    assert_eq!(
        malformed
            .validate(&id("mac", Some("win11")), 1_000)
            .unwrap_err()
            .code,
        "invalid_lifecycle_grant"
    );
}

#[test]
fn route_chain_urn_uuid_is_rejected_as_ambiguous() {
    let mut malformed = grant(id("mac", Some("win11")));
    malformed.route_vm_id = "urn:uuid:aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into();
    assert_eq!(
        malformed
            .validate(&id("mac", Some("win11")), 1_000)
            .unwrap_err()
            .code,
        "invalid_lifecycle_grant"
    );
}

#[test]
fn route_chain_run_id_cannot_be_blank() {
    let mut malformed = grant(id("mac", Some("win11")));
    malformed.run_id = " ".into();
    assert_eq!(
        malformed
            .validate(&id("mac", Some("win11")), 1_000)
            .unwrap_err()
            .code,
        "invalid_lifecycle_grant"
    );
}

#[test]
fn route_chain_run_id_cannot_exceed_identifier_limit() {
    let mut malformed = grant(id("mac", Some("win11")));
    malformed.run_id = "r".repeat(129);
    assert_eq!(
        malformed
            .validate(&id("mac", Some("win11")), 1_000)
            .unwrap_err()
            .code,
        "invalid_lifecycle_grant"
    );
}

#[test]
fn route_chain_expiry_is_monotonic_and_bounded() {
    let mut expired = grant(id("mac", Some("win11")));
    expired.expires_unix_ms = 1_000;
    assert_eq!(
        expired
            .validate(&id("mac", Some("win11")), 1_000)
            .unwrap_err()
            .code,
        "lifecycle_grant_expired"
    );
    let mut too_far = grant(id("mac", Some("win11")));
    too_far.expires_unix_ms = 3_601_001;
    assert_eq!(
        too_far
            .validate(&id("mac", Some("win11")), 1_000)
            .unwrap_err()
            .code,
        "lifecycle_grant_expired"
    );
}

#[test]
fn route_chain_duplicate_authorization_is_rejected() {
    let expected = id("mac", Some("win11"));
    let mut malformed = grant(expected.clone());
    malformed.launches.push(launch(0));
    assert_eq!(
        malformed.validate(&expected, 1_000).unwrap_err().code,
        "invalid_launch_permission"
    );
}

#[test]
fn route_chain_startup_effects_need_explicit_authorization() {
    let expected = id("mac", Some("win11"));
    let mut malformed = grant(expected.clone());
    malformed.launches[0].application_startup_effects_authorized = false;
    assert_eq!(
        malformed.validate(&expected, 1_000).unwrap_err().code,
        "invalid_launch_permission"
    );
}

#[test]
fn route_chain_more_than_eight_launches_is_rejected() {
    let expected = id("mac", Some("win11"));
    let mut malformed = grant(expected.clone());
    malformed.launches = (0..9).map(launch).collect();
    assert_eq!(
        malformed.validate(&expected, 1_000).unwrap_err().code,
        "invalid_lifecycle_grant"
    );
}

#[test]
fn route_chain_argument_budget_is_enforced() {
    let expected = id("mac", Some("win11"));
    let mut malformed = grant(expected.clone());
    malformed.launches[0].arguments = vec!["x".repeat(8_193)];
    assert_eq!(
        malformed.validate(&expected, 1_000).unwrap_err().code,
        "invalid_launch_permission"
    );
}

#[test]
fn route_chain_nul_argument_is_rejected() {
    let expected = id("mac", Some("win11"));
    let mut malformed = grant(expected.clone());
    malformed.launches[0].arguments = vec!["--label\0bad".into()];
    assert_eq!(
        malformed.validate(&expected, 1_000).unwrap_err().code,
        "invalid_launch_permission"
    );
}

#[test]
fn route_chain_grant_serialization_retains_guest_and_route() {
    let expected = id("mac", Some("win11"));
    let value = serde_json::to_value(grant(expected)).unwrap();
    assert_eq!(value["route_vm_id"], "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee");
    assert_eq!(value["expected_identity"]["guest"], "win11");
}

#[test]
fn route_chain_guest_absence_is_not_guest_correlation() {
    let host_only = id("mac", None);
    let guest_bound = id("mac", Some("win11"));
    assert_ne!(host_only.key(), guest_bound.key());
}

#[test]
fn route_chain_same_guest_on_distinct_desktops_does_not_merge() {
    let mut other = id("mac", Some("win11"));
    other.desktop = "d2".into();
    assert_ne!(id("mac", Some("win11")).key(), other.key());
}
