//! Offline transport, framing and paired-device boundary matrix.
use rwi_link_trust::{IdentityPaths, PeerPin};
use rwi_native_link::device::{AdapterProfile, CompanionLiveConfig, PairedDevice};
use rwi_native_link::sha;
use std::net::SocketAddr;

#[test]
fn native_sha_case_0() {
    let a = sha("".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, sha("".as_bytes()));
}

#[test]
fn native_sha_case_1() {
    let a = sha("a".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, sha("a".as_bytes()));
}

#[test]
fn native_sha_case_2() {
    let a = sha("frame".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, sha("frame".as_bytes()));
}

#[test]
fn native_sha_case_3() {
    let a = sha("unicode-中文".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, sha("unicode-中文".as_bytes()));
}

#[test]
fn native_sha_case_4() {
    let a=sha("0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a,sha("0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000".as_bytes()));
}

#[test]
fn native_sha_case_5() {
    let a = sha("\0".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, sha("\0".as_bytes()));
}

#[test]
fn native_sha_case_6() {
    let a = sha("transport-v2".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, sha("transport-v2".as_bytes()));
}

#[test]
fn native_sha_case_7() {
    let a = sha("retry-never".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, sha("retry-never".as_bytes()));
}

#[test]
fn native_sha_case_8() {
    let a=sha("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a,sha("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".as_bytes()));
}

#[test]
fn native_sha_case_9() {
    let a = sha("尾字节".as_bytes());
    assert_eq!(a.len(), 64);
    assert_eq!(a, sha("尾字节".as_bytes()));
}

#[test]
fn native_companion_boundary_0() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 5000,
        display_id: None,
        max_edge: None,
        interval_ms: None,
        presenter_device_id: None,
    };
    assert!(c.validate().is_ok());
}
#[test]
fn native_companion_boundary_2() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 600000,
        display_id: None,
        max_edge: None,
        interval_ms: None,
        presenter_device_id: None,
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_companion_boundary_3() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 4999,
        display_id: None,
        max_edge: None,
        interval_ms: None,
        presenter_device_id: None,
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_boundary_4() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 600001,
        display_id: None,
        max_edge: None,
        interval_ms: None,
        presenter_device_id: None,
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_boundary_5() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 0,
        display_id: None,
        max_edge: None,
        interval_ms: None,
        presenter_device_id: None,
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_boundary_6() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 5000,
        display_id: None,
        max_edge: None,
        interval_ms: Some(250),
        presenter_device_id: None,
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_companion_boundary_7() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 5000,
        display_id: None,
        max_edge: None,
        interval_ms: Some(2000),
        presenter_device_id: None,
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_companion_boundary_8() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 5000,
        display_id: None,
        max_edge: None,
        interval_ms: Some(249),
        presenter_device_id: None,
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_boundary_9() {
    let c = CompanionLiveConfig {
        enabled: true,
        idle_complete_ms: 5000,
        display_id: None,
        max_edge: None,
        interval_ms: Some(2001),
        presenter_device_id: None,
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_max_edge_0() {
    let c = CompanionLiveConfig {
        max_edge: Some(64),
        ..Default::default()
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_companion_max_edge_1() {
    let c = CompanionLiveConfig {
        max_edge: Some(65),
        ..Default::default()
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_companion_max_edge_2() {
    let c = CompanionLiveConfig {
        max_edge: Some(2048),
        ..Default::default()
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_companion_max_edge_3() {
    let c = CompanionLiveConfig {
        max_edge: Some(63),
        ..Default::default()
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_max_edge_4() {
    let c = CompanionLiveConfig {
        max_edge: Some(2049),
        ..Default::default()
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_max_edge_5() {
    let c = CompanionLiveConfig {
        max_edge: Some(0),
        ..Default::default()
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_max_edge_6() {
    let c = CompanionLiveConfig {
        max_edge: Some(4096),
        ..Default::default()
    };
    assert!(c.validate().is_err());
}

#[test]
fn native_companion_max_edge_7() {
    let c = CompanionLiveConfig {
        max_edge: Some(128),
        ..Default::default()
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_companion_max_edge_8() {
    let c = CompanionLiveConfig {
        max_edge: Some(512),
        ..Default::default()
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_companion_max_edge_9() {
    let c = CompanionLiveConfig {
        max_edge: Some(1024),
        ..Default::default()
    };
    assert!(c.validate().is_ok());
}

#[test]
fn native_profile_endpoint_0() {
    let d = PairedDevice {
        device_id: "device-0".into(),
        endpoint: SocketAddr::from(([192, 0, 2, 1], 1)),
        identity: IdentityPaths::in_profile(std::path::Path::new("/tmp/rwi-id-0")),
        agent_pin: PeerPin::parse(&"a".repeat(64)).unwrap(),
    };
    let p = AdapterProfile {
        devices: vec![d],
        ..Default::default()
    };
    assert!(p.validate().is_ok());
}

#[test]
fn native_profile_endpoint_1() {
    let d = PairedDevice {
        device_id: "device-1".into(),
        endpoint: SocketAddr::from(([192, 0, 2, 2], 80)),
        identity: IdentityPaths::in_profile(std::path::Path::new("/tmp/rwi-id-1")),
        agent_pin: PeerPin::parse(&"a".repeat(64)).unwrap(),
    };
    let p = AdapterProfile {
        devices: vec![d],
        ..Default::default()
    };
    assert!(p.validate().is_ok());
}

#[test]
fn native_profile_endpoint_2() {
    let d = PairedDevice {
        device_id: "device-2".into(),
        endpoint: SocketAddr::from(([192, 0, 2, 3], 443)),
        identity: IdentityPaths::in_profile(std::path::Path::new("/tmp/rwi-id-2")),
        agent_pin: PeerPin::parse(&"a".repeat(64)).unwrap(),
    };
    let p = AdapterProfile {
        devices: vec![d],
        ..Default::default()
    };
    assert!(p.validate().is_ok());
}

#[test]
fn native_profile_endpoint_3() {
    let d = PairedDevice {
        device_id: "device-3".into(),
        endpoint: SocketAddr::from(([192, 0, 2, 4], 65535)),
        identity: IdentityPaths::in_profile(std::path::Path::new("/tmp/rwi-id-3")),
        agent_pin: PeerPin::parse(&"a".repeat(64)).unwrap(),
    };
    let p = AdapterProfile {
        devices: vec![d],
        ..Default::default()
    };
    assert!(p.validate().is_ok());
}

#[test]
fn native_profile_endpoint_4() {
    let d = PairedDevice {
        device_id: "device-4".into(),
        endpoint: SocketAddr::from(([192, 0, 2, 5], 0)),
        identity: IdentityPaths::in_profile(std::path::Path::new("/tmp/rwi-id-4")),
        agent_pin: PeerPin::parse(&"a".repeat(64)).unwrap(),
    };
    let p = AdapterProfile {
        devices: vec![d],
        ..Default::default()
    };
    assert!(p.validate().is_err());
}

#[test]
fn native_profile_duplicate_0() {
    let d = PairedDevice {
        device_id: "duplicate".into(),
        endpoint: SocketAddr::from(([192, 0, 2, 10], 443)),
        identity: IdentityPaths::in_profile(std::path::Path::new("/tmp/rwi-dup")),
        agent_pin: PeerPin::parse(&"a".repeat(64)).unwrap(),
    };
    let p = AdapterProfile {
        devices: vec![d.clone(), d],
        ..Default::default()
    };
    assert!(p.validate().is_err());
}
