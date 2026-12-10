//! Offline pinning, fixed-name and private-layout contract matrix.
use rustls::pki_types::CertificateDer;
use rwi_link_trust::{IdentityPaths, PeerPin, authenticated_peer_pin};

#[test]
fn trust_identity_layout_case_5() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-5");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_identity_layout_case_6() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-6");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_identity_layout_case_7() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-7");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_identity_layout_case_8() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-8");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_identity_layout_case_9() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-9");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_authenticated_peer_case_0() {
    let bytes = b"auth-0";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let pin = PeerPin::of_der(bytes);
    assert_eq!(
        authenticated_peer_pin(Some(&list), std::slice::from_ref(&pin)).unwrap(),
        pin
    );
    assert!(authenticated_peer_pin(Some(&list), &[]).is_err());
    assert!(authenticated_peer_pin(None, &[pin]).is_err());
}

#[test]
fn trust_authenticated_peer_case_1() {
    let bytes = b"auth-1";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let pin = PeerPin::of_der(bytes);
    assert_eq!(
        authenticated_peer_pin(Some(&list), std::slice::from_ref(&pin)).unwrap(),
        pin
    );
    assert!(authenticated_peer_pin(Some(&list), &[]).is_err());
    assert!(authenticated_peer_pin(None, &[pin]).is_err());
}

#[test]
fn trust_authenticated_peer_case_2() {
    let bytes = b"auth-2";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let pin = PeerPin::of_der(bytes);
    assert_eq!(
        authenticated_peer_pin(Some(&list), std::slice::from_ref(&pin)).unwrap(),
        pin
    );
    assert!(authenticated_peer_pin(Some(&list), &[]).is_err());
    assert!(authenticated_peer_pin(None, &[pin]).is_err());
}

#[test]
fn trust_authenticated_peer_case_3() {
    let bytes = b"auth-3";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let pin = PeerPin::of_der(bytes);
    assert_eq!(
        authenticated_peer_pin(Some(&list), std::slice::from_ref(&pin)).unwrap(),
        pin
    );
    assert!(authenticated_peer_pin(Some(&list), &[]).is_err());
    assert!(authenticated_peer_pin(None, &[pin]).is_err());
}

#[test]
fn trust_authenticated_peer_case_4() {
    let bytes = b"auth-4";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let pin = PeerPin::of_der(bytes);
    assert_eq!(
        authenticated_peer_pin(Some(&list), std::slice::from_ref(&pin)).unwrap(),
        pin
    );
    assert!(authenticated_peer_pin(Some(&list), &[]).is_err());
    assert!(authenticated_peer_pin(None, &[pin]).is_err());
}

#[test]
fn trust_authenticated_peer_case_5() {
    let bytes = b"auth-5";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let pin = PeerPin::of_der(bytes);
    assert_eq!(
        authenticated_peer_pin(Some(&list), std::slice::from_ref(&pin)).unwrap(),
        pin
    );
    assert!(authenticated_peer_pin(Some(&list), &[]).is_err());
    assert!(authenticated_peer_pin(None, &[pin]).is_err());
}

#[test]
fn trust_authenticated_peer_case_6() {
    let bytes = b"auth-6";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let pin = PeerPin::of_der(bytes);
    assert_eq!(
        authenticated_peer_pin(Some(&list), std::slice::from_ref(&pin)).unwrap(),
        pin
    );
    assert!(authenticated_peer_pin(Some(&list), &[]).is_err());
    assert!(authenticated_peer_pin(None, &[pin]).is_err());
}

#[test]
fn trust_authenticated_peer_case_7() {
    let bytes = b"auth-7";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let pin = PeerPin::of_der(bytes);
    assert_eq!(
        authenticated_peer_pin(Some(&list), std::slice::from_ref(&pin)).unwrap(),
        pin
    );
    assert!(authenticated_peer_pin(Some(&list), &[]).is_err());
    assert!(authenticated_peer_pin(None, &[pin]).is_err());
}
