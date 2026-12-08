//! Bounded two-axis scroll payload (`PROP-009`: `delta_x` + `delta_y`).
//!
//! When `delta_x == 0`, encodes as the legacy scalar integer string (`"-600"`)
//! so older Agents and vertical-only paths stay byte-identical. When `delta_x != 0`,
//! encodes as compact JSON `{"delta_x":...,"delta_y":...}`.
use crate::{Result, fault};
use serde::{Deserialize, Serialize};

/// Canonical native semantic scroll action advertised by Windows UIA
/// `IUIAutomationScrollPattern` elements (`RWI-PROP-20261209-002`).
/// Always requires `Intent::Scroll` with a valid signed `ScrollDelta` (never `Intent::Click`).
pub const NATIVE_SCROLL_ACTION: &str = "UIAScroll";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScrollDelta {
    #[serde(default)]
    pub delta_x: i32,
    #[serde(default)]
    pub delta_y: i32,
}

impl ScrollDelta {
    pub fn new(delta_x: i32, delta_y: i32, max_abs: i32) -> Result<Self> {
        if (delta_x == 0 && delta_y == 0)
            || delta_x.unsigned_abs() > max_abs.unsigned_abs()
            || delta_y.unsigned_abs() > max_abs.unsigned_abs()
        {
            return Err(fault(
                "invalid_scroll",
                &format!(
                    "Scroll requires nonzero delta_x or delta_y bounded to +/-{max_abs} units."
                ),
            ));
        }
        Ok(Self { delta_x, delta_y })
    }

    pub fn parse(value: Option<&str>, max_abs: i32) -> Result<Self> {
        let raw = value.ok_or_else(|| {
            fault(
                "value_required",
                "Scroll value requires nonzero signed delta_x or delta_y.",
            )
        })?;
        let trimmed = raw.trim_start();
        if trimmed.starts_with('{') {
            if raw.len() > 256 {
                return Err(fault("invalid_scroll", "Scroll payload exceeds 256 bytes."));
            }
            let parsed: Self = serde_json::from_str(trimmed).map_err(|_| {
                fault(
                    "invalid_scroll",
                    "Expected signed integer delta_y or {\"delta_x\",\"delta_y\"} object.",
                )
            })?;
            Self::new(parsed.delta_x, parsed.delta_y, max_abs)
        } else {
            let delta_y: i32 = raw
                .trim()
                .parse()
                .map_err(|_| fault("invalid_scroll", "Expected signed integer scroll units."))?;
            Self::new(0, delta_y, max_abs)
        }
    }

    pub fn encode_wire(&self) -> String {
        if self.delta_x == 0 {
            self.delta_y.to_string()
        } else {
            serde_json::to_string(self).expect("scroll delta")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_only_uses_legacy_scalar_and_horizontal_uses_json() {
        let v = ScrollDelta::new(0, -240, 2000).unwrap();
        assert_eq!(v.encode_wire(), "-240");
        assert_eq!(ScrollDelta::parse(Some("-240"), 2000).unwrap(), v);
        assert_eq!(ScrollDelta::parse(Some("  -240 \n"), 2000).unwrap(), v);

        let h = ScrollDelta::new(120, 0, 2000).unwrap();
        assert_eq!(h.encode_wire(), r#"{"delta_x":120,"delta_y":0}"#);
        assert_eq!(ScrollDelta::parse(Some(&h.encode_wire()), 2000).unwrap(), h);

        let both = ScrollDelta::new(-120, 240, 2000).unwrap();
        assert_eq!(
            ScrollDelta::parse(Some(&both.encode_wire()), 2000).unwrap(),
            both
        );

        assert_eq!(
            ScrollDelta::new(0, 0, 2000).unwrap_err().code,
            "invalid_scroll"
        );
        assert_eq!(
            ScrollDelta::parse(Some(r#"{"delta_x":2001,"delta_y":0}"#), 2000)
                .unwrap_err()
                .code,
            "invalid_scroll"
        );
        assert_eq!(
            ScrollDelta::parse(Some(r#"{"delta_x":120,"extra":1}"#), 2000)
                .unwrap_err()
                .code,
            "invalid_scroll"
        );
    }
}
