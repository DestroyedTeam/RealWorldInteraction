//! Standard pointer click gesture options (`click_count: 1..=3` + `modifiers`).
//!
//! Kept strictly separate from experimental `ClickDeliveryOptions` (which
//! rejects `modifiers` and `click_count`) and from advertised native AX/UIA
//! actions (plain non-JSON strings). Default single/double clicks without
//! modifiers serialize to `None` so legacy wire encodings stay byte-identical.
use crate::{ClickDeliveryOptions, Result, fault};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

fn default_click_count() -> u8 {
    1
}

/// Canonical keyboard modifier for modifier+click gestures (`PROP-008`).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum KeyModifier {
    #[serde(alias = "cmd", alias = "meta", alias = "super")]
    Command,
    #[serde(alias = "ctrl")]
    Control,
    #[serde(alias = "option")]
    Alt,
    Shift,
}

/// Bounded pointer click gesture options serialized into `Intent::Click`'s
/// optional `value` ONLY when `click_count == 3` or `!modifiers.is_empty()`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClickGestureOptions {
    #[serde(default = "default_click_count")]
    pub click_count: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<KeyModifier>,
}

impl ClickGestureOptions {
    pub fn new(click_count: u8, mut modifiers: Vec<KeyModifier>) -> Result<Self> {
        if !(1..=3).contains(&click_count) {
            return Err(fault(
                "invalid_input_value",
                "click_count must be 1, 2, or 3.",
            ));
        }
        modifiers.sort_unstable();
        modifiers.dedup();
        Ok(Self {
            click_count,
            modifiers,
        })
    }

    pub fn is_legacy_default(&self) -> bool {
        self.modifiers.is_empty() && matches!(self.click_count, 1 | 2)
    }

    /// Encode for `Intent::Click`'s `value` field, returning `None` for legacy
    /// unmodified single/double clicks to preserve full backwards compatibility.
    pub fn to_click_value(&self) -> Result<Option<String>> {
        let normalized = Self::new(self.click_count, self.modifiers.clone())?;
        if normalized.is_legacy_default() {
            return Ok(None);
        }
        serde_json::to_string(&normalized).map(Some).map_err(|_| {
            fault(
                "invalid_input_value",
                "Cannot encode pointer click gesture options.",
            )
        })
    }

    /// Parse only non-delivery JSON click gesture options. Returns `Ok(None)` for
    /// `None`, plain native AX action strings, or JSON objects with `"delivery"`.
    pub fn from_click_value(value: Option<&str>) -> Result<Option<Self>> {
        let Some(raw) = value else {
            return Ok(None);
        };
        if ClickDeliveryOptions::native_action_value(Some(raw)).is_some() {
            return Ok(None);
        }
        if is_delivery_json(raw) {
            return Ok(None);
        }
        if raw.len() > 1024 {
            return Err(fault(
                "invalid_input_value",
                "Bound pointer click gesture options to 1024 bytes.",
            ));
        }
        let parsed: Self = serde_json::from_str(raw).map_err(|_| {
            fault(
                "invalid_input_value",
                "Use valid click gesture options (click_count 1..=3 and modifiers) or explicit click delivery.",
            )
        })?;
        Self::new(parsed.click_count, parsed.modifiers).map(Some)
    }
}

fn is_delivery_json(raw: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .and_then(|v| v.as_object().map(|m| m.contains_key("delivery")))
        .unwrap_or(false)
}

/// Classify an `Intent::Click` optional value into mutually exclusive
/// `(ClickDeliveryOptions, ClickGestureOptions)`. Plain non-JSON strings
/// return `Ok((None, None))` and continue through advertised native-action checks.
pub fn parse_click_value(
    value: Option<&str>,
) -> Result<(Option<ClickDeliveryOptions>, Option<ClickGestureOptions>)> {
    let Some(raw) = value else {
        return Ok((None, None));
    };
    if ClickDeliveryOptions::native_action_value(Some(raw)).is_some() {
        return Ok((None, None));
    }
    if is_delivery_json(raw) {
        return Ok((ClickDeliveryOptions::from_click_value(Some(raw))?, None));
    }
    Ok((None, ClickGestureOptions::from_click_value(Some(raw))?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_modifiers_and_preserves_legacy_wire_format() {
        let single = ClickGestureOptions::new(1, vec![]).unwrap();
        assert_eq!(single.to_click_value().unwrap(), None);
        let double = ClickGestureOptions::new(2, vec![]).unwrap();
        assert_eq!(double.to_click_value().unwrap(), None);

        let triple = ClickGestureOptions::new(3, vec![]).unwrap();
        let encoded = triple.to_click_value().unwrap().unwrap();
        assert_eq!(encoded, r#"{"click_count":3}"#);
        let (delivery, gesture) = parse_click_value(Some(&encoded)).unwrap();
        assert!(delivery.is_none());
        assert_eq!(gesture.unwrap().click_count, 3);

        let modded = ClickGestureOptions::new(
            1,
            vec![KeyModifier::Shift, KeyModifier::Command, KeyModifier::Shift],
        )
        .unwrap();
        assert_eq!(
            modded.modifiers,
            vec![KeyModifier::Command, KeyModifier::Shift]
        );
        let mod_json = modded.to_click_value().unwrap().unwrap();
        assert_eq!(
            mod_json,
            r#"{"click_count":1,"modifiers":["command","shift"]}"#
        );
    }

    #[test]
    fn parses_aliases_and_keeps_delivery_and_ax_actions_disjoint() {
        let raw = r#"{"click_count":2,"modifiers":["cmd","ctrl","option","shift"]}"#;
        let (delivery, gesture) = parse_click_value(Some(raw)).unwrap();
        assert!(delivery.is_none());
        let g = gesture.unwrap();
        assert_eq!(g.click_count, 2);
        assert_eq!(
            g.modifiers,
            vec![
                KeyModifier::Command,
                KeyModifier::Control,
                KeyModifier::Alt,
                KeyModifier::Shift
            ]
        );
        // Plain AX action string passes through untouched.
        assert_eq!(parse_click_value(Some("AXPress")).unwrap(), (None, None));
        // Experimental delivery stays isolated and still rejects modifiers.
        let exp = r#"{"delivery":"background_skylight_experimental"}"#;
        let (del, ges) = parse_click_value(Some(exp)).unwrap();
        assert!(del.is_some());
        assert!(ges.is_none());
        assert!(
            parse_click_value(Some(
                r#"{"delivery":"background_skylight_experimental","modifiers":["shift"]}"#
            ))
            .is_err()
        );
        // Out-of-range click_count is rejected.
        assert!(parse_click_value(Some(r#"{"click_count":4}"#)).is_err());
        assert!(parse_click_value(Some(r#"{"click_count":0}"#)).is_err());
    }
}
