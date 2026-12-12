use super::*;
use std::time::Duration;

#[test]
fn catalog_ttl_boundaries_use_strict_greater_than_matching_macos_and_windows() {
    assert_eq!(CATALOG_TTL_MS, 90_000);
    assert_eq!(ACTIVATION_CATALOG_TTL_MS, 30_000);

    // Pre-activation freshness gate: 30.000s is fresh, 30.001s is expired.
    assert!(!is_activation_catalog_expired(Duration::from_millis(
        29_999
    )));
    assert!(!is_activation_catalog_expired(Duration::from_millis(
        30_000
    )));
    assert!(is_activation_catalog_expired(Duration::from_millis(30_001)));

    // Read-only discovery catalog TTL: 90.000s is fresh, 90.001s is expired.
    assert!(!is_read_catalog_expired(Duration::from_millis(89_999)));
    assert!(!is_read_catalog_expired(Duration::from_millis(90_000)));
    assert!(is_read_catalog_expired(Duration::from_millis(90_001)));
}
