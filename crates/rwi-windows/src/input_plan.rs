//! Portable input planning and dispatch sequencing shared with native Windows.
//! A batch is one balanced gesture, never a whole text stream or retry queue.
mod keyboard;
#[cfg(test)]
use keyboard::chord;
use keyboard::chord_with_policy;
use rwi_core::{Intent, KeyModifier, Result, fault, operation::checkpoint, parse_click_value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Batch {
    Move,
    Click { right: bool, modifiers: Vec<u16> },
    Unicode(Vec<u16>),
    Chord(Vec<u16>),
    Wheel { delta_x: i32, delta_y: i32 },
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn chord_for_hotkey(value: &str, desktop_keys: bool) -> Result<Vec<u16>> {
    chord_with_policy(value, desktop_keys)
}

fn click_modifier_vks(modifiers: &[KeyModifier], desktop_keys: bool) -> Result<Vec<u16>> {
    let mut keys = Vec::with_capacity(modifiers.len());
    for modifier in modifiers {
        let vk = match modifier {
            KeyModifier::Control => 0x11,
            KeyModifier::Alt => 0x12,
            KeyModifier::Shift => 0x10,
            KeyModifier::Command if desktop_keys => 0x5b,
            KeyModifier::Command => {
                return Err(fault(
                    "unsupported_modifier",
                    "Win/Command click modifier requires desktop policy.",
                ));
            }
        };
        if !keys.contains(&vk) {
            keys.push(vk);
        }
    }
    Ok(keys)
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub batches: Vec<Batch>,
    pub keyboard: bool,
    pub text: bool,
    pub drag: Option<rwi_core::trajectory::DragPath>,
}

#[cfg(test)]
fn plan(intent: &Intent, value: Option<&str>) -> Result<Plan> {
    plan_with_policy(intent, value, false)
}

pub(crate) fn plan_with_policy(
    intent: &Intent,
    value: Option<&str>,
    desktop_keys: bool,
) -> Result<Plan> {
    intent.validate(value)?;
    let need_value = || value.ok_or_else(|| fault("value_required", "Supply the action value."));
    let mut keyboard = false;
    let mut text = false;
    let batches = match intent {
        Intent::DragBetween(_) => {
            return Err(fault(
                "capability_unavailable",
                "Native paired drag is not implemented on Windows; no ordinary/global input fallback.",
            ));
        }
        Intent::MovePointer => {
            if value.is_some() {
                return Err(fault(
                    "capability_unavailable",
                    "Checked pointer movement on Windows accepts no platform-specific delivery options.",
                ));
            }
            vec![Batch::Move]
        }
        Intent::Drag(path) => {
            return Ok(Plan {
                batches: vec![],
                keyboard: false,
                text: false,
                drag: Some(path.clone()),
            });
        }
        Intent::Click => {
            let (delivery, gesture) = parse_click_value(value)?;
            if delivery.is_some() {
                return Err(fault(
                    "capability_unavailable",
                    "Explicit macOS click delivery options are not implemented on Windows.",
                ));
            }
            match gesture {
                Some(options) => {
                    let modifiers = click_modifier_vks(&options.modifiers, desktop_keys)?;
                    vec![
                        Batch::Click {
                            right: false,
                            modifiers,
                        };
                        usize::from(options.click_count)
                    ]
                }
                None if value.is_some() => {
                    return Err(fault(
                        "invalid_input_value",
                        "Pointer clicks accept no plain string value; use advertised UIA actions or valid click gesture options.",
                    ));
                }
                None => vec![Batch::Click {
                    right: false,
                    modifiers: vec![],
                }],
            }
        }
        Intent::DoubleClick | Intent::ContextMenu => {
            if value.is_some() {
                return Err(fault(
                    "invalid_input_value",
                    "Pointer clicks take no value.",
                ));
            }
            vec![
                Batch::Click {
                    right: matches!(intent, Intent::ContextMenu),
                    modifiers: vec![],
                };
                if matches!(intent, Intent::DoubleClick) {
                    2
                } else {
                    1
                }
            ]
        }
        Intent::Text => {
            keyboard = true;
            text = true;
            let value = need_value()?;
            if value.is_empty()
                || value.encode_utf16().count() > 1024
                || value.chars().any(|c| c.is_control())
            {
                return Err(fault(
                    "invalid_text",
                    "Use 1..1024 UTF-16 units of plain text; send Enter/Tab separately as grounded key_chord actions.",
                ));
            }
            value
                .chars()
                .map(|c| Batch::Unicode(c.encode_utf16(&mut [0; 2]).to_vec()))
                .collect()
        }
        Intent::KeyChord => {
            keyboard = true;
            vec![Batch::Chord(chord_with_policy(
                need_value()?,
                desktop_keys,
            )?)]
        }
        Intent::Scroll => {
            let delta = rwi_core::ScrollDelta::parse(value, 1200)?;
            if delta.delta_x % 120 != 0 || delta.delta_y % 120 != 0 {
                return Err(fault(
                    "invalid_scroll",
                    "Windows scroll is signed wheel units, multiples of 120, bounded to +/-1200.",
                ));
            }
            vec![Batch::Wheel {
                delta_x: delta.delta_x,
                delta_y: delta.delta_y,
            }]
        }
    };
    Ok(Plan {
        batches,
        keyboard,
        text,
        drag: None,
    })
}

/// The native sink uses this same portable order. A blocking document read must
/// finish before exact UIA scope and final window/session/layout/user guards.
/// This is optimistic revalidation, not an OS-atomic compare-and-write.
pub(crate) trait GuardPhases {
    fn document_precondition(&mut self) -> Result<()>;
    fn exact_input_scope(&mut self) -> Result<()>;
    fn final_native_state(&mut self) -> Result<()>;
}
pub(crate) fn guard_before_batch(guard: &mut impl GuardPhases) -> Result<()> {
    checkpoint("windows_input_guard_begin")?;
    guard.document_precondition()?;
    checkpoint("windows_input_document_returned")?;
    guard.exact_input_scope()?;
    checkpoint("windows_input_exact_scope_returned")?;
    guard.final_native_state()?;
    // Includes the monotonic cooperative lease deadline after all native guards.
    checkpoint("windows_input_guard_ready")
}

pub(crate) trait Sink {
    fn guard(&mut self) -> Result<()>;
    fn send(&mut self, batch: &Batch) -> Result<()>;
    fn pause(&mut self) {}
}
pub(crate) fn execute(plan: &Plan, sink: &mut impl Sink) -> Result<()> {
    if plan.drag.is_some() {
        return Err(fault(
            "wrong_input_executor",
            "A drag requires the release-owning trajectory executor.",
        ));
    }
    for (index, batch) in plan.batches.iter().enumerate() {
        if index != 0 {
            sink.pause();
        }
        checkpoint("windows_input_batch")?;
        sink.guard()?;
        // Recheck cancellation after potentially blocking identity/UIA guards.
        checkpoint("windows_input_dispatch")?;
        sink.send(batch)?;
    }
    Ok(())
}

pub(crate) fn absolute_axis(value: f64, origin: i32, extent: i32) -> Result<i32> {
    if !value.is_finite() || extent <= 1 {
        return Err(fault(
            "invalid_input_coordinates",
            "Physical desktop coordinates unavailable.",
        ));
    }
    let pixel = value.round() - f64::from(origin);
    if pixel < 0.0 || pixel >= f64::from(extent) {
        return Err(fault(
            "invalid_input_coordinates",
            "Point is outside the physical virtual desktop.",
        ));
    }
    Ok((pixel * 65535.0 / f64::from(extent - 1)).round() as i32)
}

#[cfg(test)]
mod tests;
