//! Offline agent principal, identity and platform-policy contract matrix.
use rwi_agent::config::{Config, DisplayPolicy, PlatformPolicy, Principal};
use rwi_link_trust::{IdentityPaths, PeerPin};
use std::net::SocketAddr;
use std::path::PathBuf;

fn pin(seed: &str) -> PeerPin {
    PeerPin::of_der(seed.as_bytes())
}
fn base(platform: PlatformPolicy) -> Config {
    Config {
        version: 1,
        device_id: "device-1".into(),
        bind: SocketAddr::from(([127, 0, 0, 1], 8822)),
        identity: IdentityPaths::in_profile(PathBuf::from("/tmp/rwi-agent-profile").as_path()),
        principals: vec![Principal {
            certificate: pin("controller"),
            journal_identity: None,
            observe: true,
            input: true,
        }],
        state_root: PathBuf::from("/tmp/rwi-agent-state"),
        platform,
    }
}
#[test]
fn agent_windows_policy_0() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "S-1-5-18".into(),
        privilege: "ordinary".into(),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_windows_policy_1() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "S-1-5-18".into(),
        privilege: "admin".into(),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_windows_policy_2() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "X-1-5-18".into(),
        privilege: "admin".into(),
    });
    assert!(c.validate().is_err());
}

#[test]
fn agent_windows_policy_3() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "".into(),
        privilege: "ordinary".into(),
    });
    assert!(c.validate().is_err());
}

#[test]
fn agent_windows_policy_4() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "S-1-".into(),
        privilege: "ordinary".into(),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_windows_policy_5() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "S-1-5".into(),
        privilege: "ordinary".into(),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_windows_policy_6() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "S-1-5-21".into(),
        privilege: "admin".into(),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_windows_policy_7() {
    let c = base(PlatformPolicy::Windows {
        user_sid: "S-1-5-21".into(),
        privilege: "root".into(),
    });
    assert!(c.validate().is_err());
}

#[test]
fn agent_macos_policy_0() {
    let c = base(PlatformPolicy::MacOs {
        user_uid: 501,
        authorized_display: None,
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_macos_policy_1() {
    let c = base(PlatformPolicy::MacOs {
        user_uid: 4294967295,
        authorized_display: None,
    });
    assert!(c.validate().is_err());
}

#[test]
fn agent_macos_policy_2() {
    let c = base(PlatformPolicy::MacOs {
        user_uid: 501,
        authorized_display: Some(DisplayPolicy {
            built_in: true,
            id: None,
            place_on_bind: false,
        }),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_macos_policy_3() {
    let c = base(PlatformPolicy::MacOs {
        user_uid: 501,
        authorized_display: Some(DisplayPolicy {
            built_in: false,
            id: Some(2),
            place_on_bind: true,
        }),
    });
    assert!(c.validate().is_ok());
}

#[test]
fn agent_macos_policy_4() {
    let c = base(PlatformPolicy::MacOs {
        user_uid: 501,
        authorized_display: Some(DisplayPolicy {
            built_in: false,
            id: None,
            place_on_bind: false,
        }),
    });
    assert!(c.validate().is_err());
}

#[test]
fn agent_principal_capacity_0() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    for n in 0..1 {
        c.principals.push(Principal {
            certificate: pin(&format!("extra-{n}-{n}")),
            journal_identity: None,
            observe: true,
            input: false,
        });
    }
    assert!(c.validate().is_ok());
}

#[test]
fn agent_principal_capacity_1() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    for n in 0..2 {
        c.principals.push(Principal {
            certificate: pin(&format!("extra-{n}-{n}")),
            journal_identity: None,
            observe: true,
            input: false,
        });
    }
    assert!(c.validate().is_ok());
}

#[test]
fn agent_principal_capacity_2() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    for n in 0..3 {
        c.principals.push(Principal {
            certificate: pin(&format!("extra-{n}-{n}")),
            journal_identity: None,
            observe: true,
            input: false,
        });
    }
    assert!(c.validate().is_ok());
}

#[test]
fn agent_principal_capacity_3() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    for n in 0..4 {
        c.principals.push(Principal {
            certificate: pin(&format!("extra-{n}-{n}")),
            journal_identity: None,
            observe: true,
            input: false,
        });
    }
    assert!(c.validate().is_ok());
}

#[test]
fn agent_principal_capacity_4() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    for n in 0..5 {
        c.principals.push(Principal {
            certificate: pin(&format!("extra-{n}-{n}")),
            journal_identity: None,
            observe: true,
            input: false,
        });
    }
    assert!(c.validate().is_ok());
}

#[test]
fn agent_principal_capacity_5() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    for n in 0..6 {
        c.principals.push(Principal {
            certificate: pin(&format!("extra-{n}-{n}")),
            journal_identity: None,
            observe: true,
            input: false,
        });
    }
    assert!(c.validate().is_ok());
}

#[test]
fn agent_principal_capacity_6() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    for n in 0..7 {
        c.principals.push(Principal {
            certificate: pin(&format!("extra-{n}-{n}")),
            journal_identity: None,
            observe: true,
            input: false,
        });
    }
    assert!(c.validate().is_ok());
}

#[test]
fn agent_principal_capacity_7() {
    let mut c = base(PlatformPolicy::Unsupported {
        platform: "test".into(),
    });
    for n in 0..8 {
        c.principals.push(Principal {
            certificate: pin(&format!("extra-{n}-{n}")),
            journal_identity: None,
            observe: true,
            input: false,
        });
    }
    assert!(c.validate().is_err());
}
