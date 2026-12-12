use super::{CORE_MOMENTARY_FLAGS, SECONDARY_FN_FLAG, State, require_released_with_policy};

fn state(source: i32, keys: Vec<u16>, buttons: Vec<u32>, flags: u64) -> State {
    State {
        source,
        keys,
        buttons,
        flags,
    }
}
fn code(result: rwi_core::Result<Vec<i32>>) -> String {
    result.unwrap_err().code
}

#[test]
fn macos_recovery_all_resources_released() {
    assert!(
        require_released_with_policy(
            &[state(0, vec![], vec![], 0), state(1, vec![], vec![], 0)],
            false
        )
        .is_ok()
    );
}
#[test]
fn macos_recovery_combined_session_key_is_not_authority() {
    assert!(require_released_with_policy(&[state(0, vec![42], vec![], 0)], false).is_ok());
}
#[test]
fn macos_recovery_hid_key_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(1, vec![42], vec![], 0)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_left_button_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(0, vec![], vec![0], 0)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_right_button_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(1, vec![], vec![1], 0)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_shift_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(0, vec![], vec![], 1 << 17)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_control_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(0, vec![], vec![], 1 << 18)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_option_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(0, vec![], vec![], 1 << 19)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_command_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(0, vec![], vec![], 1 << 20)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_secondary_fn_blocks_without_ownership() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(0, vec![], vec![], SECONDARY_FN_FLAG)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_owned_secondary_fn_is_reported_stale() {
    assert_eq!(
        require_released_with_policy(&[state(0, vec![], vec![], SECONDARY_FN_FLAG)], true).unwrap(),
        vec![0]
    );
}
#[test]
fn macos_recovery_owned_hid_secondary_fn_is_reported() {
    assert_eq!(
        require_released_with_policy(&[state(1, vec![], vec![], SECONDARY_FN_FLAG)], true).unwrap(),
        vec![1]
    );
}
#[test]
fn macos_recovery_unknown_source_secondary_fn_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(2, vec![], vec![], SECONDARY_FN_FLAG)],
            true
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_mixed_clean_and_hid_key_blocks() {
    assert_eq!(
        code(require_released_with_policy(
            &[state(0, vec![], vec![], 0), state(1, vec![7], vec![], 0)],
            false
        )),
        "native_input_resources_held"
    );
}
#[test]
fn macos_recovery_diagnostic_preserves_source_and_counts() {
    let e = require_released_with_policy(
        &[state(1, vec![1, 2], vec![3], CORE_MOMENTARY_FLAGS)],
        false,
    )
    .unwrap_err();
    let d = e.diagnostic.unwrap();
    assert_eq!(d["state_count"], 1);
    assert_eq!(d["states"][0]["state_id"], 1);
    assert_eq!(d["states"][0]["key_count"], 2);
    assert_eq!(d["states"][0]["button_count"], 1);
}
#[test]
fn macos_recovery_diagnostic_truncates_keys() {
    let e = require_released_with_policy(
        &[state(1, (0..300).map(|x| x as u16).collect(), vec![], 0)],
        false,
    )
    .unwrap_err();
    let d = e.diagnostic.unwrap();
    assert_eq!(d["states"][0]["keys_truncated"], true);
    assert_eq!(d["states"][0]["key_count"], 300);
}
#[test]
fn macos_recovery_diagnostic_truncates_buttons() {
    let e =
        require_released_with_policy(&[state(0, vec![], (0..40).collect(), 0)], false).unwrap_err();
    let d = e.diagnostic.unwrap();
    assert_eq!(d["states"][0]["buttons_truncated"], true);
    assert_eq!(d["states"][0]["button_count"], 40);
}
#[test]
fn macos_recovery_diagnostic_truncates_state_rows() {
    let states = (0..4)
        .map(|x| state(x, vec![1], vec![], 0))
        .collect::<Vec<_>>();
    let e = require_released_with_policy(&states, false).unwrap_err();
    let d = e.diagnostic.unwrap();
    assert_eq!(d["states_truncated"], true);
    assert_eq!(d["state_count"], 4);
}
#[test]
fn macos_recovery_foreign_key_does_not_get_cleaned() {
    assert!(require_released_with_policy(&[state(0, vec![118], vec![], 0)], false).is_ok());
}
#[test]
fn macos_recovery_owned_secondary_fn_does_not_hide_core_modifier() {
    let e = require_released_with_policy(
        &[state(0, vec![], vec![], SECONDARY_FN_FLAG | (1 << 17))],
        true,
    )
    .unwrap_err();
    assert_eq!(e.code, "native_input_resources_held");
}
