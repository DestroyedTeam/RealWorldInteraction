//! Portable Windows UIA `IUIAutomationScrollPattern` (`UIAScroll`) planning
//! and axis-scrollability checks (`RWI-PROP-20261209-002`).
use rwi_core::{Result, ScrollDelta, fault};

pub const UIA_SCROLL_MAX_ABS_UNITS: i32 = 1200;
pub const UIA_SCROLL_WHEEL_UNIT: i32 = 120;
/// Magnitudes `>= 360` wheel units (3+ notches) use UIA `Large*` scroll amounts;
/// smaller non-zero multiples (`120`, `240`) use `Small*` so every `UIAScroll`
/// remains one single atomic COM `Scroll(horiz, vert)` invocation.
pub const UIA_SCROLL_LARGE_THRESHOLD: i32 = 360;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiaScrollAmount {
    NoAmount,
    SmallIncrement,
    SmallDecrement,
    LargeIncrement,
    LargeDecrement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiaScrollPlan {
    pub delta_x: i32,
    pub delta_y: i32,
    pub horizontal: UiaScrollAmount,
    pub vertical: UiaScrollAmount,
}

fn axis_amount(delta: i32, positive_increments: bool) -> UiaScrollAmount {
    if delta == 0 {
        return UiaScrollAmount::NoAmount;
    }
    let large = delta.unsigned_abs() >= UIA_SCROLL_LARGE_THRESHOLD as u32;
    let increment = if positive_increments {
        delta > 0
    } else {
        delta < 0
    };
    match (increment, large) {
        (true, false) => UiaScrollAmount::SmallIncrement,
        (true, true) => UiaScrollAmount::LargeIncrement,
        (false, false) => UiaScrollAmount::SmallDecrement,
        (false, true) => UiaScrollAmount::LargeDecrement,
    }
}

/// Parse and validate a signed Windows `ScrollDelta` (multiples of 120, bounded
/// to +/-1200) and map it to one atomic `IUIAutomationScrollPattern::Scroll`
/// `(horizontal, vertical)` step.
///
/// Sign convention matches Win32 `MOUSEEVENTF_WHEEL` / `MOUSEEVENTF_HWHEEL`:
/// - `delta_y < 0` scrolls DOWN (`SmallIncrement` / `LargeIncrement`);
/// - `delta_y > 0` scrolls UP (`SmallDecrement` / `LargeDecrement`);
/// - `delta_x > 0` scrolls RIGHT (`SmallIncrement` / `LargeIncrement`);
/// - `delta_x < 0` scrolls LEFT (`SmallDecrement` / `LargeDecrement`).
pub fn plan_uia_scroll(value: Option<&str>) -> Result<UiaScrollPlan> {
    let delta = ScrollDelta::parse(value, UIA_SCROLL_MAX_ABS_UNITS)?;
    if delta.delta_x % UIA_SCROLL_WHEEL_UNIT != 0 || delta.delta_y % UIA_SCROLL_WHEEL_UNIT != 0 {
        return Err(fault(
            "invalid_scroll",
            "Windows UIAScroll requires signed wheel units in multiples of 120, bounded to +/-1200.",
        ));
    }
    Ok(UiaScrollPlan {
        delta_x: delta.delta_x,
        delta_y: delta.delta_y,
        horizontal: axis_amount(delta.delta_x, true),
        vertical: axis_amount(delta.delta_y, false),
    })
}

/// Fail closed before dispatch when any requested non-zero scroll axis is not
/// currently scrollable on the target `IUIAutomationScrollPattern`.
pub fn validate_scrollable_axes(
    plan: UiaScrollPlan,
    horizontally_scrollable: bool,
    vertically_scrollable: bool,
) -> Result<()> {
    if plan.delta_x != 0 && !horizontally_scrollable {
        return Err(fault(
            "uia_scroll_axis_unavailable",
            "Target element is not horizontally scrollable via UIA ScrollPattern; no SendInput fallback.",
        ));
    }
    if plan.delta_y != 0 && !vertically_scrollable {
        return Err(fault(
            "uia_scroll_axis_unavailable",
            "Target element is not vertically scrollable via UIA ScrollPattern; no SendInput fallback.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_signed_wheel_deltas_to_uia_scroll_amounts() {
        assert_eq!(
            plan_uia_scroll(Some("-120")).unwrap(),
            UiaScrollPlan {
                delta_x: 0,
                delta_y: -120,
                horizontal: UiaScrollAmount::NoAmount,
                vertical: UiaScrollAmount::SmallIncrement,
            }
        );
        assert_eq!(
            plan_uia_scroll(Some("-600")).unwrap(),
            UiaScrollPlan {
                delta_x: 0,
                delta_y: -600,
                horizontal: UiaScrollAmount::NoAmount,
                vertical: UiaScrollAmount::LargeIncrement,
            }
        );
        assert_eq!(
            plan_uia_scroll(Some("240")).unwrap(),
            UiaScrollPlan {
                delta_x: 0,
                delta_y: 240,
                horizontal: UiaScrollAmount::NoAmount,
                vertical: UiaScrollAmount::SmallDecrement,
            }
        );
        assert_eq!(
            plan_uia_scroll(Some("360")).unwrap(),
            UiaScrollPlan {
                delta_x: 0,
                delta_y: 360,
                horizontal: UiaScrollAmount::NoAmount,
                vertical: UiaScrollAmount::LargeDecrement,
            }
        );
        assert_eq!(
            plan_uia_scroll(Some(r#"{"delta_x":120,"delta_y":-480}"#)).unwrap(),
            UiaScrollPlan {
                delta_x: 120,
                delta_y: -480,
                horizontal: UiaScrollAmount::SmallIncrement,
                vertical: UiaScrollAmount::LargeIncrement,
            }
        );
        assert_eq!(
            plan_uia_scroll(Some(r#"{"delta_x":-360,"delta_y":0}"#)).unwrap(),
            UiaScrollPlan {
                delta_x: -360,
                delta_y: 0,
                horizontal: UiaScrollAmount::LargeDecrement,
                vertical: UiaScrollAmount::NoAmount,
            }
        );
    }

    #[test]
    fn rejects_invalid_scroll_units_and_unscrollable_axes_before_dispatch() {
        assert_eq!(plan_uia_scroll(None).unwrap_err().code, "value_required");
        for bad in ["0", "100", "-1320", r#"{"delta_x":60,"delta_y":0}"#] {
            assert_eq!(
                plan_uia_scroll(Some(bad)).unwrap_err().code,
                "invalid_scroll",
                "{bad}"
            );
        }

        let vert_only = plan_uia_scroll(Some("-120")).unwrap();
        assert!(validate_scrollable_axes(vert_only, false, true).is_ok());
        assert_eq!(
            validate_scrollable_axes(vert_only, true, false)
                .unwrap_err()
                .code,
            "uia_scroll_axis_unavailable"
        );

        let both = plan_uia_scroll(Some(r#"{"delta_x":120,"delta_y":-120}"#)).unwrap();
        assert!(validate_scrollable_axes(both, true, true).is_ok());
        assert_eq!(
            validate_scrollable_axes(both, false, true)
                .unwrap_err()
                .code,
            "uia_scroll_axis_unavailable"
        );
        assert_eq!(
            validate_scrollable_axes(both, true, false)
                .unwrap_err()
                .code,
            "uia_scroll_axis_unavailable"
        );
    }
}
