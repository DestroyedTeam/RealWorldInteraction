//! Read-only evidence for recovery of the native desktop input conflict domain.
use rwi_core::{
    Result, fault,
    fault_class::{self, FaultClass},
};
pub fn input_resources() -> Result<serde_json::Value> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let before = crate::agent_binding::current_session()?;
    let mut down = Vec::new();
    for key in 1..=254 {
        if (unsafe { GetAsyncKeyState(key) } as u16) & 0x8000 != 0 {
            down.push(key);
        }
    }
    before.require_same(&crate::agent_binding::current_session()?)?;
    if !down.is_empty() {
        let mut error = fault(
            "physical_input_active",
            "Transient input occupancy: physical keys or mouse buttons are currently held in this session. This is not an RWI policy denial. Wait about 1000ms for input to settle, then retry computer.recover_input. RWI never injects key/button release events or replays prior actions.",
        );
        error.diagnostic = Some(Box::new(serde_json::json!({
            "source": "GetAsyncKeyState/current_native_session",
            "pressed_keys_or_buttons": down,
            "context": before,
            "input_sent": false,
        })));
        fault_class::annotate(&mut error, FaultClass::TransientInputHeld, None);
        return Err(error);
    }
    Ok(
        serde_json::json!({"source":"GetAsyncKeyState/current_native_session","pressed_keys_or_buttons":down,"context":before,"input_sent":false,"business_effect_reconciled":false}),
    )
}
