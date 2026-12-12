//! Comprehensive offline contract matrix for core identity, input and lease boundaries.
use rwi_core::device::catalog;

#[test]
fn core_catalog_policy_case_0() {
    let cached = catalog::cached_read("computer.artifact");
    let executable = catalog::executable("computer.artifact");
    assert!(!(cached && executable));
}
