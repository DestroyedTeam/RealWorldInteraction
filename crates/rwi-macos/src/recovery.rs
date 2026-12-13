//! Explicit read-only resource reconciliation; never sends release events.
use crate::{ffi, session};
use rwi_core::{
    Result, fault,
    fault_class::{self, FaultClass},
    operation,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};

#[path = "recovery_policy.rs"]
mod policy;

// Core momentary modifiers (Shift, Control, Option, Command) always block.
const CORE_MOMENTARY_FLAGS: u64 = (1 << 17) | (1 << 18) | (1 << 19) | (1 << 20);
// CoreGraphics/WindowServer can latch SecondaryFn (bit 23) after synthetic
// arrow keys (123..=126) via CGEventPost(HID) even with keys=[] and buttons=[].
const SECONDARY_FN_FLAG: u64 = 1 << 23;
// Shift, Control, Option, Command and Fn are momentary; Caps Lock is not held.
const MOMENTARY_FLAGS: u64 = CORE_MOMENTARY_FLAGS | SECONDARY_FN_FLAG;

// Set only when this agent process cleanly completes a paired HID arrow-key
// post; cleared once readback observes bit 23 absent from both tables.
static OWN_ARROW_SECONDARY_FN_POSTED: AtomicBool = AtomicBool::new(false);
// Single ordinary HID keycode previously proven stale-latched by a raw >= 10s
// HID-idle sample; sentinel u16::MAX means none.
static PROVEN_STALE_HID_LATCH_KEY: AtomicU16 = AtomicU16::new(u16::MAX);

pub(crate) fn note_own_arrow_hid_post() {
    OWN_ARROW_SECONDARY_FN_POSTED.store(true, Ordering::Release);
}

#[derive(Debug)]
struct State {
    source: i32,
    keys: Vec<u16>,
    buttons: Vec<u32>,
    flags: u64,
}
#[derive(Debug, Default, PartialEq, Eq)]
struct ReleasedObservation {
    stale_secondary_fn_states: Vec<i32>,
    stale_hid_latched_keys: Vec<u16>,
}
#[cfg(test)]
fn require_released(states: &[State]) -> Result<()> {
    require_released_with_policy(states, false).map(|_| ())
}

#[cfg(test)]
fn require_released_with_policy(
    states: &[State],
    allow_own_arrow_secondary_fn: bool,
) -> Result<Vec<i32>> {
    require_released_with_idle(
        states,
        allow_own_arrow_secondary_fn,
        policy::HidIdleSample::default(),
    )
    .map(|obs| obs.stale_secondary_fn_states)
}

fn require_released_with_idle(
    states: &[State],
    allow_own_arrow_secondary_fn: bool,
    idle: policy::HidIdleSample,
) -> Result<ReleasedObservation> {
    // Legacy conservative reconciliation for potentially interrupted CGEvent
    // sequences, not a precondition for background input. These global tables
    // do not attribute a user's keys in another app to an RWI operation.
    // Native AX actions acquire no held key/button resources and must not
    // enter this recovery path merely because their business effect is unknown.
    // Preserve the existing policy: HID-system keys block unless proven to be
    // a single ordinary non-modifier key latched across >=10s of HID inactivity
    // with zero buttons and zero blocking modifiers; buttons and momentary
    // flags block from either table. Combined-session ordinary keys alone do
    // not block (historically observed session keycode 118).
    let any_button_or_core_modifier = states
        .iter()
        .any(|s| !s.buttons.is_empty() || s.flags & CORE_MOMENTARY_FLAGS != 0);
    let mut stale_secondary_fn_states = Vec::new();
    let any_blocking_secondary_fn = states.iter().any(|s| {
        if s.flags & SECONDARY_FN_FLAG == 0 {
            return false;
        }
        if allow_own_arrow_secondary_fn && matches!(s.source, 0 | 1) {
            stale_secondary_fn_states.push(s.source);
            false
        } else {
            true
        }
    });
    let hid_states: Vec<&State> = states.iter().filter(|s| s.source == 1).collect();
    let mut stale_hid_latched_keys = Vec::new();
    let hid_keys_blocked = if hid_states.iter().all(|s| s.keys.is_empty()) {
        false
    } else if any_button_or_core_modifier || any_blocking_secondary_fn || hid_states.len() != 1 {
        true
    } else if let Some(latched) = policy::stale_hid_latched_ordinary_key(&hid_states[0].keys, idle)
    {
        stale_hid_latched_keys.push(latched);
        false
    } else {
        true
    };
    if any_button_or_core_modifier || any_blocking_secondary_fn || hid_keys_blocked {
        let mut error = fault(
            "native_input_resources_held",
            "Transient input occupancy: keys, mouse buttons or modifiers are currently held in this session (likely by a human or another app). This is not an RWI policy denial. Wait about 1000ms for input to settle, then retry computer.recover_input; for input to a specific attached window (which does not require global HID recovery), use window-scoped computer.press_key / computer.type_text / computer.set_text. RWI never injects key/button release events or replays prior actions.",
        );
        error.diagnostic = Some(Box::new(held_resource_diagnostic(states, idle)));
        fault_class::annotate(&mut error, FaultClass::TransientInputHeld, None);
        return Err(error);
    }
    Ok(ReleasedObservation {
        stale_secondary_fn_states,
        stale_hid_latched_keys,
    })
}

/// Only format values already sampled by input_resources; never query or post.
fn held_resource_diagnostic(states: &[State], idle: policy::HidIdleSample) -> Value {
    let mut hid_keys = BTreeSet::new();
    let mut held_buttons = BTreeSet::new();
    let mut held_modifiers = BTreeSet::new();
    let rows = states.iter().take(2).map(|s| {
        let modifiers = [(1 << 17, "shift"), (1 << 18, "control"),
            (1 << 19, "option"), (1 << 20, "command"), (1 << 23, "fn")]
            .into_iter().filter_map(|(mask,name)| (s.flags & mask != 0).then_some(name)).collect::<Vec<_>>();
        if s.source == 1 {
            hid_keys.extend(s.keys.iter().take(256).copied());
        }
        held_buttons.extend(s.buttons.iter().take(32).copied());
        held_modifiers.extend(modifiers.iter().copied());
        json!({"state_id":s.source,
            "keys":s.keys.iter().take(256).copied().collect::<Vec<_>>(),
            "key_count":s.keys.len(),"keys_truncated":s.keys.len()>256,
            "buttons":s.buttons.iter().take(32).copied().collect::<Vec<_>>(),
            "button_count":s.buttons.len(),"buttons_truncated":s.buttons.len()>32,
            "flags":s.flags.to_string(),"momentary_flags":(s.flags & MOMENTARY_FLAGS).to_string(),
            "modifiers":modifiers,
            "blocking":{"keys":s.source==1 && !s.keys.is_empty(),"buttons":!s.buttons.is_empty(),"modifiers":s.flags & MOMENTARY_FLAGS != 0}})
    }).collect::<Vec<_>>();
    let hid_key_names: Vec<String> = hid_keys.iter().map(|&k| policy::keycode_name(k)).collect();
    json!({"scope":"current_input_resource_sample","atomic":false,
        "source":"CGEventSourceKeyState/ButtonState/FlagsState",
        "query_error_status":"not exposed by these native state queries",
        "input_ownership":"unknown","resource_probe_sent_input":false,
        "cleanup_authority":false,"replay_allowed":false,
        "momentary_modifier_mask":MOMENTARY_FLAGS.to_string(),
        "hid_idle_seconds":idle.effective_hid_idle_secs,
        "hid_key_down_idle_seconds":idle.raw_hid_key_down_secs,
        "stale_hid_latch_threshold_seconds":policy::STALE_HID_LATCH_IDLE_SECS,
        "held_summary":{
            "hid_keys":hid_keys.into_iter().collect::<Vec<_>>(),
            "hid_key_names":hid_key_names,
            "buttons":held_buttons.into_iter().collect::<Vec<_>>(),
            "modifiers":held_modifiers.into_iter().collect::<Vec<_>>(),
        },
        "state_count":states.len(),"states_truncated":states.len()>2,"states":rows})
}
/// The caller must also hold the agent domain gate and prove all native writers idle.
pub fn input_resources(uid: u32) -> Result<Value> {
    let before = session::identity_for_uid(uid)?;
    if !unsafe { ffi::CGPreflightListenEventAccess() } {
        let mut error = fault(
            "reconciliation_unavailable",
            "macOS Input Monitoring permission is not granted for reliable resource-state readback. This is an OS permission requirement, not an RWI policy denial; ask the user to grant Input Monitoring in System Settings, then retry.",
        );
        fault_class::annotate(&mut error, FaultClass::UserConsentDialogRequired, None);
        return Err(error);
    }
    let _call = operation::native_call("macos_input_resource_readback")?;
    let mut states = Vec::new();
    for source in [0, 1] {
        // CGEventSource.h: CombinedSessionState, HIDSystemState.
        let mut state = State {
            source,
            keys: vec![],
            buttons: vec![],
            flags: 0,
        };
        for key in 0..=255u16 {
            operation::checkpoint("macos_resource_key_state")?;
            if unsafe { ffi::CGEventSourceKeyState(source, key) } {
                state.keys.push(key);
            }
        }
        for button in 0..32u32 {
            if unsafe { ffi::CGEventSourceButtonState(source, button) } {
                state.buttons.push(button);
            }
        }
        state.flags = unsafe { ffi::CGEventSourceFlagsState(source) };
        states.push(state);
    }
    if before != session::identity_for_uid(uid)? || !unsafe { ffi::CGPreflightListenEventAccess() }
    {
        return Err(fault(
            "reconciliation_context_changed",
            "Native context or resource read permission changed; keep the input domain fenced.",
        ));
    }
    let allow_own_arrow_fn = OWN_ARROW_SECONDARY_FN_POSTED.load(Ordering::Acquire);
    let prior_proven_stale_key = match PROVEN_STALE_HID_LATCH_KEY.load(Ordering::Acquire) {
        u16::MAX => None,
        key => Some(key),
    };
    let idle = policy::HidIdleSample {
        effective_hid_idle_secs: crate::activity::seconds_since_hid_input(),
        raw_hid_key_down_secs: crate::activity::raw_seconds_since_hid_key_down(),
        prior_proven_stale_key,
    };
    let obs = match require_released_with_idle(&states, allow_own_arrow_fn, idle) {
        Ok(obs) => obs,
        Err(error) => {
            if idle
                .effective_hid_idle_secs
                .is_none_or(|s| !s.is_finite() || s < policy::STALE_HID_LATCH_IDLE_SECS)
            {
                PROVEN_STALE_HID_LATCH_KEY.store(u16::MAX, Ordering::Release);
            }
            return Err(error);
        }
    };
    if obs.stale_secondary_fn_states.is_empty() {
        OWN_ARROW_SECONDARY_FN_POSTED.store(false, Ordering::Release);
    }
    match obs.stale_hid_latched_keys.as_slice() {
        [key] => PROVEN_STALE_HID_LATCH_KEY.store(*key, Ordering::Release),
        _ => PROVEN_STALE_HID_LATCH_KEY.store(u16::MAX, Ordering::Release),
    }
    Ok(input_resources_receipt(before, &states, obs, idle))
}

fn input_resources_receipt(
    before: rwi_core::Identity,
    states: &[State],
    obs: ReleasedObservation,
    idle: policy::HidIdleSample,
) -> Value {
    let stale_hid_latched_key_names: Vec<String> = obs
        .stale_hid_latched_keys
        .iter()
        .map(|&k| policy::keycode_name(k))
        .collect();
    json!({
        "source":"CoreGraphics.CGEventSourceKeyState/ButtonState/FlagsState",
        "evidence":"native_api_observed","identity":before,"input_sent":false,
        "listen_event_preflight":true,"pressed_keys":0,"pressed_buttons":0,
        "waived_stale_hid_key_count":obs.stale_hid_latched_keys.len(),
        "stale_session_keys":states.iter().filter(|s|s.source==0).flat_map(|s|s.keys.clone()).collect::<Vec<_>>(),
        "stale_arrow_secondary_fn_states":obs.stale_secondary_fn_states,
        "stale_hid_latched_keys":obs.stale_hid_latched_keys,
        "stale_hid_latched_key_names":stale_hid_latched_key_names,
        "hid_idle_seconds":idle.effective_hid_idle_secs,
        "hid_key_down_idle_seconds":idle.raw_hid_key_down_secs,
        "states":states.iter().map(|s|json!({"state_id":s.source,"flags":s.flags.to_string()})).collect::<Vec<_>>(),
        "keycode_range":[0,255],"button_range":[0,31],"momentary_modifier_mask":MOMENTARY_FLAGS.to_string(),
        "coverage":"bounded HID and combined-session samples, non-atomic; not proof that every OS event queue is empty or that no human will input next",
        "automatic_release_events":false,"old_operations_replayable":false
    })
}

#[cfg(test)]
mod dump_tests {
    use super::*;
    #[test]
    #[ignore = "Explicit live resource-state dump; read-only, no input"]
    fn dump_input_resource_state_diagnostic() {
        for source in [0, 1] {
            let keys: Vec<u16> = (0..=255u16)
                .filter(|key| unsafe { ffi::CGEventSourceKeyState(source, *key) })
                .collect();
            let buttons: Vec<u32> = (0..32u32)
                .filter(|button| unsafe { ffi::CGEventSourceButtonState(source, *button) })
                .collect();
            let flags = unsafe { ffi::CGEventSourceFlagsState(source) };
            println!("state_id={source} keys={keys:?} buttons={buttons:?} flags=0x{flags:016x}");
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f408_resource_diagnostic_retains_exact_values_without_ownership() {
        let error = require_released(&[
            State {
                source: 0,
                keys: vec![124],
                buttons: vec![0],
                flags: 1 << 20,
            },
            State {
                source: 1,
                keys: vec![123],
                buttons: vec![],
                flags: 0,
            },
        ])
        .unwrap_err();
        assert_eq!(error.code, "native_input_resources_held");
        let d = error.diagnostic.unwrap();
        assert_eq!(d["states"][0]["keys"], json!([124]));
        assert_eq!(d["states"][0]["buttons"], json!([0]));
        assert_eq!(d["states"][0]["flags"], "1048576");
        assert_eq!(d["states"][0]["modifiers"], json!(["command"]));
        assert_eq!(
            d["states"][0]["blocking"],
            json!({"keys":false,"buttons":true,"modifiers":true})
        );
        assert_eq!(d["states"][1]["state_id"], 1);
        assert_eq!(d["states"][1]["blocking"]["keys"], true);
        assert_eq!(d["held_summary"]["hid_keys"], json!([123]));
        assert_eq!(d["held_summary"]["buttons"], json!([0]));
        assert_eq!(d["held_summary"]["modifiers"], json!(["command"]));
        assert_eq!(d["classification"], "transient_input_held");
        assert_eq!(d["recoverable"], true);
        assert_eq!(
            d["retry_after_ms"],
            fault_class::TRANSIENT_INPUT_HELD_RETRY_AFTER_MS
        );
        assert_eq!(d["rwi_policy_denial"], false);
        assert_eq!(d["input_ownership"], "unknown");
        for key in [
            "resource_probe_sent_input",
            "cleanup_authority",
            "replay_allowed",
            "atomic",
        ] {
            assert_eq!(d[key], false);
        }
    }

    #[test]
    fn f408_resource_diagnostic_keeps_existing_policy_matrix() {
        for source in [0, 1, 9] {
            for keys in [vec![], vec![124]] {
                for buttons in [vec![], vec![0]] {
                    for flags in [0, 1 << 16, 1 << 20, 1 << 23, 1 << 15] {
                        let blocked = !buttons.is_empty()
                            || flags & MOMENTARY_FLAGS != 0
                            || (source == 1 && !keys.is_empty());
                        let result = require_released(&[State {
                            source,
                            keys: keys.clone(),
                            buttons: buttons.clone(),
                            flags,
                        }]);
                        assert_eq!(result.is_err(), blocked);
                        if let Err(error) = result {
                            assert_eq!(error.code, "native_input_resources_held");
                            assert!(
                                error.next_step.contains("not an RWI policy denial")
                                    && error.next_step.contains("never injects"),
                                "unexpected next_step: {}",
                                error.next_step
                            );
                            let diag = error.diagnostic.as_ref().expect("diagnostic");
                            assert_eq!(diag["classification"], "transient_input_held");
                            assert_eq!(diag["recoverable"], true);
                            assert_eq!(diag["rwi_policy_denial"], false);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn f408_resource_diagnostic_bounds_rows_arrays_and_full_width_flags() {
        let state = || State {
            source: 1,
            keys: (0..300).collect(),
            buttons: (0..40).collect(),
            flags: u64::MAX,
        };
        let d = require_released(&[state(), state(), state()])
            .unwrap_err()
            .diagnostic
            .unwrap();
        assert_eq!(d["state_count"], 3);
        assert_eq!(d["states_truncated"], true);
        assert_eq!(d["states"].as_array().unwrap().len(), 2);
        assert_eq!(d["states"][0]["keys"].as_array().unwrap().len(), 256);
        assert_eq!(d["states"][0]["key_count"], 300);
        assert_eq!(d["states"][0]["keys_truncated"], true);
        assert_eq!(d["states"][0]["buttons"].as_array().unwrap().len(), 32);
        assert_eq!(d["states"][0]["buttons_truncated"], true);
        assert_eq!(d["states"][0]["flags"], u64::MAX.to_string());
        assert!(serde_json::to_vec(&d).unwrap().len() < 8192);
    }
    #[test]
    fn hardware_keys_buttons_and_momentary_modifiers_block_but_stale_session_keys_do_not() {
        let state = |source: i32, keys: Vec<u16>, buttons: Vec<u32>, flags: u64| State {
            source,
            keys,
            buttons,
            flags,
        };
        // Hardware-source keys block.
        assert!(require_released(&[state(1, vec![36], vec![], 0)]).is_err());
        // Buttons block from either source: they can be an in-flight drag of ours.
        for source in [0, 1] {
            assert!(require_released(&[state(source, vec![], vec![0], 0)]).is_err());
        }
        // Momentary modifiers block from either source.
        for source in [0, 1] {
            assert!(require_released(&[state(source, vec![], vec![], 1 << 20)]).is_err());
        }
        // A key that only the combined-session state still reports is residue:
        // our injected events are process-targeted, so it cannot be ours and it
        // must not deadlock recovery (observed live: keycode 118).
        assert!(require_released(&[state(0, vec![118], vec![], 0)]).is_ok());
        assert!(
            require_released(&[state(0, vec![], vec![], 0), state(1, vec![], vec![], 0)]).is_ok()
        );
    }
    #[test]
    fn caps_lock_is_not_reported_as_a_held_modifier() {
        assert!(
            require_released(&[State {
                source: 0,
                keys: vec![],
                buttons: vec![],
                flags: 1 << 16
            }])
            .is_ok()
        );
    }

    #[test]
    fn causal_arrow_secondary_fn_residue_allows_only_clean_fn_bit_on_session_and_hid() {
        // Exact observed macOS WindowServer residue after synthetic arrow HID post:
        // 0x20800000 = (1 << 29) | SecondaryFn(1 << 23), keys=[], buttons=[].
        let arrow_residue = vec![
            State {
                source: 0,
                keys: vec![],
                buttons: vec![],
                flags: 0x2080_0000,
            },
            State {
                source: 1,
                keys: vec![],
                buttons: vec![],
                flags: 0x2080_0000,
            },
        ];
        // Unattributed SecondaryFn still fails closed.
        assert_eq!(
            require_released_with_policy(&arrow_residue, false)
                .unwrap_err()
                .code,
            "native_input_resources_held"
        );
        // Causally attributed after own arrow-key HID post passes and reports states.
        assert_eq!(
            require_released_with_policy(&arrow_residue, true).unwrap(),
            vec![0, 1]
        );
        // Physical Fn key (keycode 63) or any HID key still blocks.
        let physical_fn = vec![
            State {
                source: 0,
                keys: vec![],
                buttons: vec![],
                flags: 0x2080_0000,
            },
            State {
                source: 1,
                keys: vec![63],
                buttons: vec![],
                flags: 0x2080_0000,
            },
        ];
        assert!(require_released_with_policy(&physical_fn, true).is_err());
        // Any core modifier or mouse button still blocks even when residue is active.
        for core_flag in [1 << 17, 1 << 18, 1 << 19, 1 << 20] {
            assert!(
                require_released_with_policy(
                    &[State {
                        source: 0,
                        keys: vec![],
                        buttons: vec![],
                        flags: 0x2080_0000 | core_flag,
                    }],
                    true
                )
                .is_err()
            );
        }
        assert!(
            require_released_with_policy(
                &[State {
                    source: 0,
                    keys: vec![],
                    buttons: vec![0],
                    flags: 0x2080_0000,
                }],
                true
            )
            .is_err()
        );
        // Unknown state_id never matches arrow residue.
        assert!(
            require_released_with_policy(
                &[State {
                    source: 9,
                    keys: vec![],
                    buttons: vec![],
                    flags: 0x2080_0000,
                }],
                true
            )
            .is_err()
        );
        // Clean flags return empty stale list.
        assert!(
            require_released_with_policy(
                &[
                    State {
                        source: 0,
                        keys: vec![],
                        buttons: vec![],
                        flags: 0,
                    },
                    State {
                        source: 1,
                        keys: vec![],
                        buttons: vec![],
                        flags: 0,
                    },
                ],
                true
            )
            .unwrap()
            .is_empty()
        );
    }
}

#[cfg(test)]
#[path = "recovery_comprehensive_tests.rs"]
mod recovery_comprehensive_tests;
