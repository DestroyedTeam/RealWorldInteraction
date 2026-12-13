//! Explicit drag delivery selection; never promote background drags implicitly.
use crate::{ForegroundState, Result, fault};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "delivery", rename_all = "snake_case", deny_unknown_fields)]
pub enum DragDeliveryOptions {
    /// Non-stealing window-addressed background drag (`CGEventPostToPid` on macOS).
    BackgroundWindow {},
    /// Explicit macOS WindowServer HID drag (`CGEventPost(HID)`) that updates
    /// global `+[NSEvent pressedMouseButtons]` for Chromium/Electron web DnD,
    /// sliders, and canvas controls (`hush#486`). Requires the exact observed
    /// `expected_foreground` tuple; never activates or falls back to background.
    ForegroundSystem {
        expected_foreground: ForegroundState,
    },
}

impl DragDeliveryOptions {
    pub fn parse(value: Option<&str>) -> Result<Self> {
        let Some(value) = value else {
            return Ok(Self::BackgroundWindow {});
        };
        if value.len() > 4096 {
            return Err(fault(
                "invalid_input_value",
                "Bound drag delivery options to 4096 bytes.",
            ));
        }
        let options: Self = serde_json::from_str(value).map_err(|_| {
            fault(
                "invalid_input_value",
                "Drag carries a typed path plus optional explicit drag delivery options, never arbitrary text.",
            )
        })?;
        if let Self::ForegroundSystem {
            expected_foreground,
        } = &options
        {
            expected_foreground.validate()?;
        }
        Ok(options)
    }

    pub fn requires_foreground(&self) -> bool {
        matches!(self, Self::ForegroundSystem { .. })
    }

    pub fn require_capability(&self, capabilities: &serde_json::Value) -> Result<()> {
        match self {
            Self::BackgroundWindow {} => {
                if capabilities["pointer_drag"]["implemented"] != true
                    || capabilities["pointer_drag"]["default_delivery"] != "background_window"
                {
                    return Err(fault(
                        "capability_unavailable",
                        "This backend does not advertise explicit window-addressed background drag delivery; no fallback.",
                    ));
                }
            }
            Self::ForegroundSystem { .. } => {
                if capabilities["pointer_drag"]["implemented"] != true
                    || capabilities["pointer_drag"]["foreground_system"]["implemented"] != true
                {
                    return Err(fault(
                        "capability_unavailable",
                        "This backend does not advertise explicit foreground HID drag delivery; no activation or background fallback.",
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_foreground() -> ForegroundState {
        ForegroundState {
            pid: 42,
            window: "cgwindow:7".into(),
            process_start: "42:1:2".into(),
            native_epoch: "a".repeat(64),
        }
    }

    #[test]
    fn omitted_drag_delivery_defaults_to_background_and_rejects_plain_text() {
        assert_eq!(
            DragDeliveryOptions::parse(None).unwrap(),
            DragDeliveryOptions::BackgroundWindow {}
        );
        for bad in [
            "plain text",
            "{}",
            r#"{"delivery":"unknown"}"#,
            r#"{"delivery":"background_window","extra":true}"#,
            r#"{"delivery":"foreground_system"}"#,
        ] {
            let err = DragDeliveryOptions::parse(Some(bad)).unwrap_err();
            assert_eq!(err.code, "invalid_input_value", "input: {bad}");
        }
        let bad_tuple = r#"{"delivery":"foreground_system","expected_foreground":{"pid":0,"window":"cgwindow:7","process_start":"42:1:2","native_epoch":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}"#;
        assert_eq!(
            DragDeliveryOptions::parse(Some(bad_tuple))
                .unwrap_err()
                .code,
            "invalid_foreground_tuple"
        );
    }

    #[test]
    fn explicit_foreground_drag_delivery_parses_and_checks_capabilities() {
        let opts = DragDeliveryOptions::ForegroundSystem {
            expected_foreground: sample_foreground(),
        };
        assert!(opts.requires_foreground());
        let encoded = serde_json::to_string(&opts).unwrap();
        assert_eq!(DragDeliveryOptions::parse(Some(&encoded)).unwrap(), opts);

        // Windows/older backend lacking foreground_system capability must fail closed.
        let win_caps = json!({"pointer_drag": {"implemented": true}});
        assert_eq!(
            opts.require_capability(&win_caps).unwrap_err().code,
            "capability_unavailable"
        );
        assert_eq!(
            DragDeliveryOptions::BackgroundWindow {}
                .require_capability(&win_caps)
                .unwrap_err()
                .code,
            "capability_unavailable"
        );

        // Top-level pointer_drag.implemented must ALSO be true even if nested foreground_system is set.
        let unimplemented_top = json!({
            "pointer_drag": {
                "implemented": false,
                "foreground_system": {"implemented": true}
            }
        });
        assert_eq!(
            opts.require_capability(&unimplemented_top)
                .unwrap_err()
                .code,
            "capability_unavailable"
        );

        let mac_caps = json!({
            "pointer_drag": {
                "implemented": true,
                "default_delivery": "background_window",
                "foreground_system": {"implemented": true}
            }
        });
        assert!(opts.require_capability(&mac_caps).is_ok());
        assert!(
            DragDeliveryOptions::BackgroundWindow {}
                .require_capability(&mac_caps)
                .is_ok()
        );
    }
}
