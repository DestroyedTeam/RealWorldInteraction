use super::is_sheet_role;

#[test]
fn macos_sheet_role_primary_role_matches() {
    assert!(is_sheet_role(Some("AXSheet"), None));
}
#[test]
fn macos_sheet_role_subrole_matches() {
    assert!(is_sheet_role(Some("AXWindow"), Some("AXSheet")));
}
#[test]
fn macos_sheet_role_standard_window_does_not_match() {
    assert!(!is_sheet_role(Some("AXWindow"), Some("AXStandardWindow")));
}
#[test]
fn macos_sheet_role_missing_values_do_not_match() {
    assert!(!is_sheet_role(None, None));
}
#[test]
fn macos_sheet_role_unrelated_primary_does_not_match() {
    assert!(!is_sheet_role(Some("AXDialog"), None));
}
#[test]
fn macos_sheet_role_unrelated_subrole_does_not_match() {
    assert!(!is_sheet_role(Some("AXWindow"), Some("AXDialog")));
}
