use super::*;
use crate::{ForegroundState, KeyModifier};
use serde_json::json;

fn valid_foreground() -> ForegroundState {
    ForegroundState {
        pid: 4242,
        window: "cgwindow:777".into(),
        process_start: "4242:1700000000:123456".into(),
        native_epoch: "a".repeat(64),
    }
}

#[test]
fn foreground_system_click_parses_normalizes_and_validates_foreground_and_gestures() {
    let raw = json!({
        "delivery": "foreground_system",
        "expected_foreground": valid_foreground(),
    })
    .to_string();
    let parsed = ClickDeliveryOptions::parse(Some(&raw)).unwrap().unwrap();
    assert!(parsed.requires_foreground());
    assert_eq!(parsed.delivery_name(), "foreground_system");
    assert_eq!(parsed.click_count(), 1);
    assert!(parsed.modifiers().is_empty());

    let gesture_raw = json!({
        "delivery": "foreground_system",
        "expected_foreground": valid_foreground(),
        "click_count": 3,
        "modifiers": ["shift", "cmd", "shift"],
    })
    .to_string();
    let parsed = ClickDeliveryOptions::parse(Some(&gesture_raw))
        .unwrap()
        .unwrap();
    assert_eq!(parsed.click_count(), 3);
    assert_eq!(
        parsed.modifiers(),
        &[KeyModifier::Command, KeyModifier::Shift]
    );

    // Missing expected_foreground fails with invalid_input_value.
    assert_eq!(
        ClickDeliveryOptions::parse(Some(r#"{"delivery":"foreground_system"}"#))
            .unwrap_err()
            .code,
        "invalid_input_value"
    );

    // Bad foreground tuple fails with invalid_foreground_tuple.
    let bad_fg = json!({
        "delivery": "foreground_system",
        "expected_foreground": {
            "pid": 0,
            "window": "cgwindow:777",
            "process_start": "0:1:2",
            "native_epoch": "a".repeat(64),
        },
    })
    .to_string();
    assert_eq!(
        ClickDeliveryOptions::parse(Some(&bad_fg)).unwrap_err().code,
        "invalid_foreground_tuple"
    );

    // Out-of-range click_count fails closed.
    for bad_count in [0u8, 4u8] {
        let bad = json!({
            "delivery": "foreground_system",
            "expected_foreground": valid_foreground(),
            "click_count": bad_count,
        })
        .to_string();
        assert_eq!(
            ClickDeliveryOptions::parse(Some(&bad)).unwrap_err().code,
            "invalid_input_value"
        );
    }

    // Unknown fields rejected by deny_unknown_fields.
    let extra = json!({
        "delivery": "foreground_system",
        "expected_foreground": valid_foreground(),
        "fallback": true,
    })
    .to_string();
    assert_eq!(
        ClickDeliveryOptions::parse(Some(&extra)).unwrap_err().code,
        "invalid_input_value"
    );
}

#[test]
fn foreground_system_click_capability_gate_fails_closed_on_windows_or_unready_mac() {
    let opts = ClickDeliveryOptions::ForegroundSystem {
        expected_foreground: valid_foreground(),
        click_count: 2,
        modifiers: vec![KeyModifier::Command],
    };
    // Windows / older backends advertise no pointer_click.foreground_system.
    for unsupported in [
        json!({}),
        json!({"pointer_drag":{"foreground_system":{"implemented":true}}}),
        json!({"pointer_click":{"foreground_system":{"implemented":true,"available":false}}}),
        json!({"pointer_click":{"foreground_system":{"implemented":false,"available":true}}}),
    ] {
        assert_eq!(
            opts.require_capability(&unsupported).unwrap_err().code,
            "capability_unavailable"
        );
    }
    let ready = json!({
        "pointer_click": {
            "foreground_system": {
                "implemented": true,
                "available": true
            }
        }
    });
    assert!(opts.require_capability(&ready).is_ok());
}
