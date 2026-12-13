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

#[test]
fn macos_recovery_long_idle_single_ordinary_hid_latch_unblocks_safely_while_real_holds_still_block()
{
    use super::{ReleasedObservation, policy::HidIdleSample, require_released_with_idle};
    let nexus_droid_latch = [state(0, vec![], vec![], 0), state(1, vec![0], vec![], 0)];
    let idle_540s = HidIdleSample {
        effective_hid_idle_secs: Some(540.0),
        raw_hid_key_down_secs: Some(540.0),
        prior_proven_stale_key: None,
    };
    assert_eq!(
        require_released_with_idle(&nexus_droid_latch, false, idle_540s).unwrap(),
        ReleasedObservation {
            stale_secondary_fn_states: vec![],
            stale_hid_latched_keys: vec![0],
        }
    );

    // Recent HID activity (< 10s) still blocks and exposes key name + press_key hint.
    let recent = HidIdleSample {
        effective_hid_idle_secs: Some(2.0),
        raw_hid_key_down_secs: Some(2.0),
        prior_proven_stale_key: None,
    };
    let err = require_released_with_idle(&nexus_droid_latch, false, recent).unwrap_err();
    assert_eq!(err.code, "native_input_resources_held");
    assert!(err.next_step.contains("computer.press_key"));
    let diag = err.diagnostic.unwrap();
    assert_eq!(
        diag["held_summary"]["hid_key_names"],
        serde_json::json!(["a"])
    );
    assert_eq!(diag["hid_idle_seconds"], serde_json::json!(2.0));

    // Buttons, core modifiers, unattributed Fn, multi-key holds, modifier keycodes, and duplicate
    // state_id=1 rows ALWAYS fail closed even after 540s idle.
    for blocked_states in [
        vec![state(0, vec![], vec![0], 0), state(1, vec![0], vec![], 0)],
        vec![
            state(0, vec![], vec![], 1 << 20),
            state(1, vec![0], vec![], 0),
        ],
        vec![
            state(0, vec![], vec![], SECONDARY_FN_FLAG),
            state(1, vec![0], vec![], 0),
        ],
        vec![state(0, vec![], vec![], 0), state(1, vec![0, 1], vec![], 0)],
        vec![state(0, vec![], vec![], 0), state(1, vec![63], vec![], 0)],
        vec![state(1, vec![0], vec![], 0), state(1, vec![0], vec![], 0)],
    ] {
        assert_eq!(
            require_released_with_idle(&blocked_states, false, idle_540s)
                .unwrap_err()
                .code,
            "native_input_resources_held"
        );
    }

    // Attributed own arrow SecondaryFn + idle single ordinary HID key passes and reports both.
    let combined = [
        state(0, vec![], vec![], SECONDARY_FN_FLAG),
        state(1, vec![0], vec![], SECONDARY_FN_FLAG),
    ];
    assert_eq!(
        require_released_with_idle(&combined, true, idle_540s).unwrap(),
        ReleasedObservation {
            stale_secondary_fn_states: vec![0, 1],
            stale_hid_latched_keys: vec![0],
        }
    );

    // Receipt serialization exposes waived_stale_hid_key_count alongside pressed_keys: 0 (P3-3).
    let identity = rwi_core::Identity {
        host: "mac-host".into(),
        guest: None,
        session: "s1".into(),
        seat: "seat0".into(),
        desktop: "default".into(),
    };
    let clean_receipt = super::input_resources_receipt(
        identity.clone(),
        &[state(0, vec![], vec![], 0), state(1, vec![], vec![], 0)],
        ReleasedObservation::default(),
        idle_540s,
    );
    assert_eq!(clean_receipt["pressed_keys"], 0);
    assert_eq!(clean_receipt["waived_stale_hid_key_count"], 0);
    assert_eq!(
        clean_receipt["stale_hid_latched_keys"],
        serde_json::json!([])
    );

    let latched_receipt = super::input_resources_receipt(
        identity,
        &nexus_droid_latch,
        ReleasedObservation {
            stale_secondary_fn_states: vec![],
            stale_hid_latched_keys: vec![0],
        },
        idle_540s,
    );
    assert_eq!(latched_receipt["pressed_keys"], 0);
    assert_eq!(latched_receipt["waived_stale_hid_key_count"], 1);
    assert_eq!(
        latched_receipt["stale_hid_latched_keys"],
        serde_json::json!([0])
    );
    assert_eq!(
        latched_receipt["stale_hid_latched_key_names"],
        serde_json::json!(["a"])
    );
    assert_eq!(latched_receipt["automatic_release_events"], false);
}
