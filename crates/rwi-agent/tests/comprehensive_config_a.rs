//! Offline agent principal, identity and platform-policy contract matrix.
use rwi_agent::config::{Config, DisplayPolicy, PlatformPolicy, Principal};
use rwi_link_trust::{IdentityPaths, PeerPin};
use std::net::SocketAddr;
use std::path::PathBuf;

fn pin(seed: &str) -> PeerPin {
    PeerPin::of_der(seed.as_bytes())
}
fn base(platform: PlatformPolicy) -> Config {
    let temp = std::env::temp_dir();
    Config {
        version: 1,
        device_id: "device-1".into(),
        bind: SocketAddr::from(([127, 0, 0, 1], 8822)),
        identity: IdentityPaths::in_profile(temp.join("rwi-agent-profile").as_path()),
        principals: vec![Principal {
            certificate: pin("controller"),
            journal_identity: None,
            observe: true,
            input: true,
        }],
        state_root: temp.join("rwi-agent-state"),
        platform,
    }
}

#[test]
fn agent_valid_platform_0() {
    let c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_valid_platform_1() {
    let c = base(PlatformPolicy::MacOs {
        user_uid: 502,
        authorized_display: Some(DisplayPolicy {
            built_in: false,
            id: Some(1),
            place_on_bind: false,
        }),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_valid_platform_2() {
    let c = base(PlatformPolicy::MacOs {
        user_uid: 0,
        authorized_display: Some(DisplayPolicy {
            built_in: true,
            id: None,
            place_on_bind: false,
        }),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_valid_platform_3() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "S-1-5-21".into(),
        privilege: "ordinary".into(),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_valid_platform_4() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "S-1-5-21-42".into(),
        privilege: "admin".into(),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_identity_prefers_persisted_journal_identity() {
    let cert = pin("current-certificate");
    let old = pin("persisted-journal");
    let p = Principal {
        certificate: cert.clone(),
        journal_identity: Some(old.clone()),
        observe: true,
        input: false,
    };
    assert_eq!(p.identity(), &old);
    let q = Principal {
        certificate: cert.clone(),
        journal_identity: None,
        observe: true,
        input: false,
    };
    assert_eq!(q.identity(), &cert);
}

#[test]
fn agent_invalid_scalar_0() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    c.version = 2;
    assert!(c.validate().is_err());
}

#[test]
fn agent_invalid_scalar_1() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    c.device_id = "".into();
    assert!(c.validate().is_err());
}

#[test]
fn agent_invalid_scalar_2() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    c.state_root = PathBuf::from("relative");
    assert!(c.validate().is_err());
}

#[test]
fn agent_unspecified_bind_is_allowed() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    c.bind = "0.0.0.0:8822".parse().unwrap();
    assert!(c.validate().is_ok());
}

#[test]
fn agent_invalid_scalar_4() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    c.principals.clear();
    assert!(c.validate().is_err());
}

#[test]
fn agent_input_requires_observe_0() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    c.principals[0].input = true;
    c.principals[0].observe = false;
    assert!(c.validate().is_err());
}
#[test]
fn agent_duplicate_principal_0() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    c.principals.push(c.principals[0].clone());
    assert!(c.validate().is_err());
}
