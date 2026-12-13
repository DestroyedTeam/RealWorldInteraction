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

    // Supported catalog TTLs allow current 90s and transitional 30s Windows agents only.
    assert!(is_supported_catalog_ttl_ms(CATALOG_TTL_MS));
    assert!(is_supported_catalog_ttl_ms(LEGACY_CATALOG_TTL_MS));
    assert!(!is_supported_catalog_ttl_ms(0));
    assert!(!is_supported_catalog_ttl_ms(60_000));
    assert!(!is_supported_catalog_ttl_ms(90_001));
}
