//! Offline pinning, fixed-name and private-layout contract matrix.
use rustls::pki_types::CertificateDer;
use rwi_link_trust::{IdentityPaths, PeerPin, peer_sha, server_name, verify_peer};

#[test]
fn trust_pin_parse_valid_0() {
    let p =
        PeerPin::parse("0000000000000000000000000000000000000000000000000000000000000000").unwrap();
    assert_eq!(
        p.as_str(),
        "0000000000000000000000000000000000000000000000000000000000000000"
    );
}

#[test]
fn trust_pin_parse_spki_valid_0() {
    let raw = "spki:0000000000000000000000000000000000000000000000000000000000000000";
    let p = PeerPin::parse(raw).unwrap();
    assert_eq!(p.as_str(), raw);
}

#[test]
fn trust_pin_parse_valid_1() {
    let p =
        PeerPin::parse("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff").unwrap();
    assert_eq!(
        p.as_str(),
        "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
    );
}

#[test]
fn trust_pin_parse_spki_valid_1() {
    let raw = "spki:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
    let p = PeerPin::parse(raw).unwrap();
    assert_eq!(p.as_str(), raw);
}

#[test]
fn trust_pin_parse_valid_2() {
    let p =
        PeerPin::parse("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef").unwrap();
    assert_eq!(
        p.as_str(),
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    );
}

#[test]
fn trust_pin_parse_spki_valid_2() {
    let raw = "spki:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let p = PeerPin::parse(raw).unwrap();
    assert_eq!(p.as_str(), raw);
}

#[test]
fn trust_pin_parse_valid_3() {
    let p =
        PeerPin::parse("a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1").unwrap();
    assert_eq!(
        p.as_str(),
        "a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1"
    );
}

#[test]
fn trust_pin_parse_spki_valid_3() {
    let raw = "spki:a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";
    let p = PeerPin::parse(raw).unwrap();
    assert_eq!(p.as_str(), raw);
}

#[test]
fn trust_pin_parse_valid_4() {
    let p =
        PeerPin::parse("deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef").unwrap();
    assert_eq!(
        p.as_str(),
        "deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef"
    );
}

#[test]
fn trust_pin_parse_spki_valid_4() {
    let raw = "spki:deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef";
    let p = PeerPin::parse(raw).unwrap();
    assert_eq!(p.as_str(), raw);
}

#[test]
fn trust_pin_parse_invalid_0() {
    assert!(PeerPin::parse("").is_err());
}

#[test]
fn trust_pin_parse_invalid_1() {
    assert!(PeerPin::parse("0").is_err());
}

#[test]
fn trust_pin_parse_invalid_2() {
    assert!(
        PeerPin::parse("gggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggg").is_err()
    );
}

#[test]
fn trust_pin_parse_invalid_3() {
    assert!(
        PeerPin::parse("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA").is_err()
    );
}

#[test]
fn trust_pin_parse_invalid_4() {
    assert!(PeerPin::parse("spki:").is_err());
}

#[test]
fn trust_pin_parse_invalid_5() {
    assert!(
        PeerPin::parse("spki:gggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggggg")
            .is_err()
    );
}

#[test]
fn trust_pin_parse_invalid_6() {
    assert!(
        PeerPin::parse("spki:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .is_err()
    );
}

#[test]
fn trust_pin_parse_invalid_7() {
    assert!(
        PeerPin::parse("spki:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .is_err()
    );
}

#[test]
fn trust_pin_parse_invalid_8() {
    assert!(
        PeerPin::parse("000000000000000000000000000000000000000000000000000000000000000").is_err()
    );
}

#[test]
fn trust_pin_parse_invalid_9() {
    assert!(
        PeerPin::parse("00000000000000000000000000000000000000000000000000000000000000000")
            .is_err()
    );
}

#[test]
fn trust_pin_parse_invalid_10() {
    assert!(
        PeerPin::parse("sha256:0000000000000000000000000000000000000000000000000000000000000000")
            .is_err()
    );
}

#[test]
fn trust_pin_parse_invalid_11() {
    assert!(
        PeerPin::parse("  0000000000000000000000000000000000000000000000000000000000000000")
            .is_err()
    );
}

#[test]
fn trust_peer_match_and_mismatch_0() {
    let bytes = b"alpha";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_1() {
    let bytes = b"beta";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_2() {
    let bytes = b"gamma";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_3() {
    let bytes = b"rotation-a";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_4() {
    let bytes = b"rotation-b";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_5() {
    let bytes = b"frame-tail";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_6() {
    let bytes = b"cert-0";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_7() {
    let bytes = b"cert-1";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_8() {
    let bytes = b"cert-2";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_peer_match_and_mismatch_9() {
    let bytes = b"cert-3";
    let pin = PeerPin::of_der(bytes);
    assert!(pin.matches(bytes).unwrap());
    assert!(!pin.matches(b"different-certificate").unwrap());
}

#[test]
fn trust_server_name_case_0() {
    let out = server_name("rcu-agent.local");
    assert!(out.is_ok());
}

#[test]
fn trust_server_name_case_1() {
    let out = server_name("");
    assert!(out.is_err());
}

#[test]
fn trust_server_name_case_2() {
    let out = server_name("rcu-agent.local.");
    assert!(out.is_err());
}

#[test]
fn trust_server_name_case_3() {
    let out = server_name("RCU-AGENT.LOCAL");
    assert!(out.is_err());
}

#[test]
fn trust_server_name_case_4() {
    let out = server_name("rcu-controller.local");
    assert!(out.is_err());
}

#[test]
fn trust_server_name_case_5() {
    let out = server_name("localhost");
    assert!(out.is_err());
}

#[test]
fn trust_server_name_case_6() {
    let out = server_name("rcu-agent.local:443");
    assert!(out.is_err());
}

#[test]
fn trust_server_name_case_7() {
    let out = server_name("rcu-agent.local\n");
    assert!(out.is_err());
}

#[test]
fn trust_peer_sha_case_0() {
    let bytes = b"cert-0";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let p = peer_sha(Some(&list)).unwrap();
    assert_eq!(p, PeerPin::of_der(bytes));
    assert!(peer_sha(None).is_err());
}

#[test]
fn trust_peer_sha_case_1() {
    let bytes = b"cert-1";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let p = peer_sha(Some(&list)).unwrap();
    assert_eq!(p, PeerPin::of_der(bytes));
    assert!(peer_sha(None).is_err());
}

#[test]
fn trust_peer_sha_case_2() {
    let bytes = b"cert-2";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let p = peer_sha(Some(&list)).unwrap();
    assert_eq!(p, PeerPin::of_der(bytes));
    assert!(peer_sha(None).is_err());
}

#[test]
fn trust_peer_sha_case_3() {
    let bytes = b"cert-3";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let p = peer_sha(Some(&list)).unwrap();
    assert_eq!(p, PeerPin::of_der(bytes));
    assert!(peer_sha(None).is_err());
}

#[test]
fn trust_peer_sha_case_4() {
    let bytes = b"cert-4";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let p = peer_sha(Some(&list)).unwrap();
    assert_eq!(p, PeerPin::of_der(bytes));
    assert!(peer_sha(None).is_err());
}

#[test]
fn trust_peer_sha_case_5() {
    let bytes = b"cert-5";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let p = peer_sha(Some(&list)).unwrap();
    assert_eq!(p, PeerPin::of_der(bytes));
    assert!(peer_sha(None).is_err());
}

#[test]
fn trust_peer_sha_case_6() {
    let bytes = b"cert-6";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let p = peer_sha(Some(&list)).unwrap();
    assert_eq!(p, PeerPin::of_der(bytes));
    assert!(peer_sha(None).is_err());
}

#[test]
fn trust_peer_sha_case_7() {
    let bytes = b"cert-7";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert.clone()];
    let p = peer_sha(Some(&list)).unwrap();
    assert_eq!(p, PeerPin::of_der(bytes));
    assert!(peer_sha(None).is_err());
}

#[test]
fn trust_verify_peer_case_0() {
    let bytes = b"verify-0";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert];
    let pin = PeerPin::of_der(bytes);
    assert!(verify_peer(Some(&list), &pin).is_ok());
    assert!(verify_peer(None, &pin).is_err());
}

#[test]
fn trust_verify_peer_case_1() {
    let bytes = b"verify-1";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert];
    let pin = PeerPin::of_der(bytes);
    assert!(verify_peer(Some(&list), &pin).is_ok());
    assert!(verify_peer(None, &pin).is_err());
}

#[test]
fn trust_verify_peer_case_2() {
    let bytes = b"verify-2";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert];
    let pin = PeerPin::of_der(bytes);
    assert!(verify_peer(Some(&list), &pin).is_ok());
    assert!(verify_peer(None, &pin).is_err());
}

#[test]
fn trust_verify_peer_case_3() {
    let bytes = b"verify-3";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert];
    let pin = PeerPin::of_der(bytes);
    assert!(verify_peer(Some(&list), &pin).is_ok());
    assert!(verify_peer(None, &pin).is_err());
}

#[test]
fn trust_verify_peer_case_4() {
    let bytes = b"verify-4";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert];
    let pin = PeerPin::of_der(bytes);
    assert!(verify_peer(Some(&list), &pin).is_ok());
    assert!(verify_peer(None, &pin).is_err());
}

#[test]
fn trust_verify_peer_case_5() {
    let bytes = b"verify-5";
    let cert = CertificateDer::from(bytes.to_vec());
    let list = vec![cert];
    let pin = PeerPin::of_der(bytes);
    assert!(verify_peer(Some(&list), &pin).is_ok());
    assert!(verify_peer(None, &pin).is_err());
}

#[test]
fn trust_identity_layout_case_0() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-0");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_identity_layout_case_1() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-1");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_identity_layout_case_2() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-2");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_identity_layout_case_3() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-3");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}

#[test]
fn trust_identity_layout_case_4() {
    let profile = std::path::Path::new("/tmp/rwi-trust-profile-4");
    let paths = IdentityPaths::in_profile(profile);
    let err = paths
        .load_with(|_, _| Ok(Vec::new()))
        .err()
        .expect("invalid empty identity");
    assert!(!err.to_string().is_empty());
}
