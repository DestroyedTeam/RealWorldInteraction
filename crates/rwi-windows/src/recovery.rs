//! Read-only evidence for recovery of the native desktop input conflict domain.
use crate::recovery_policy::{HeldKeysDecision, STALE_VK_LATCH_IDLE_SECS, virtual_key_name};
use rwi_core::{
    Result, fault,
    fault_class::{self, FaultClass},
    operation,
};
pub fn input_resources() -> Result<serde_json::Value> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    operation::checkpoint("windows_recovery_input_resources")?;
    let before = crate::agent_binding::current_session()?;
    let mut down = Vec::new();
    for key in 1..=254 {
        if (unsafe { GetAsyncKeyState(key) } as u16) & 0x8000 != 0 {
            down.push(key);
        }
    }
    before.require_same(&crate::agent_binding::current_session()?)?;
    let (decision, idle) = crate::desktop::activity::evaluate_held_virtual_keys(&down);
    let stale_latched_virtual_keys = match decision {
        HeldKeysDecision::Clear => Vec::new(),
        HeldKeysDecision::StaleLatched(vk) => vec![vk],
        HeldKeysDecision::Blocked { .. } => {
            let pressed_key_names: Vec<String> =
                down.iter().map(|&k| virtual_key_name(k)).collect();
            let mut error = fault(
                "physical_input_active",
                "Transient input occupancy: physical keys or mouse buttons are currently held in this session. This is not an RWI policy denial. Wait about 1000ms for input to settle, then retry computer.recover_input. RWI never injects key/button release events or replays prior actions.",
            );
            error.diagnostic = Some(Box::new(serde_json::json!({
                "source": "GetAsyncKeyState/current_native_session",
                "pressed_keys_or_buttons": down,
                "pressed_key_names": pressed_key_names,
                "idle_seconds": idle.raw_idle_secs,
                "last_input_matches_own_send_input": idle.last_input_matches_own_send_input,
                "stale_vk_latch_threshold_seconds": STALE_VK_LATCH_IDLE_SECS,
                "context": before,
                "input_sent": false,
            })));
            fault_class::annotate(&mut error, FaultClass::TransientInputHeld, None);
            return Err(error);
        }
    };
    let stale_latched_virtual_key_names: Vec<String> = stale_latched_virtual_keys
        .iter()
        .map(|&k| virtual_key_name(k))
        .collect();
    Ok(serde_json::json!({
        "source": "GetAsyncKeyState/current_native_session",
        "pressed_keys_or_buttons": Vec::<i32>::new(),
        "waived_stale_virtual_key_count": stale_latched_virtual_keys.len(),
        "stale_latched_virtual_keys": stale_latched_virtual_keys,
        "stale_latched_virtual_key_names": stale_latched_virtual_key_names,
        "idle_seconds": idle.raw_idle_secs,
        "last_input_matches_own_send_input": idle.last_input_matches_own_send_input,
        "stale_vk_latch_threshold_seconds": STALE_VK_LATCH_IDLE_SECS,
        "context": before,
        "input_sent": false,
        "automatic_release_events": false,
        "business_effect_reconciled": false,
    }))
}
