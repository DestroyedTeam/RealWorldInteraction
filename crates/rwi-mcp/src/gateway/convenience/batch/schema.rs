//! Typed arguments and pre-lease validation for `computer.batch`.
use super::*;

pub(super) const MAX_BATCH_ACTIONS: usize = 24;
const MAX_BATCH_WAIT_MS: u64 = 2_000;
const MAX_BATCH_TIME_BUDGET_MS: u64 = 25_000;

fn default_true() -> bool {
    true
}
fn batch_snapshot_edge() -> u32 {
    1280
}
fn batch_single_click() -> u8 {
    1
}
fn batch_drag_duration() -> u64 {
    500
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::gateway::convenience) enum BatchAction {
    /// Single, double, or triple pointer click (with optional modifiers) at delivered-view coordinates.
    Click {
        x: f64,
        y: f64,
        #[serde(default = "batch_single_click")]
        click_count: u8,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        modifiers: Vec<rwi_core::KeyModifier>,
    },
    /// Drag along 2 points (`from`/`to`) or a 2..=128 point curve (`points`) in delivered-view coordinates.
    Drag {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        points: Option<Vec<[f64; 2]>>,
        #[serde(default = "batch_drag_duration")]
        duration_ms: u64,
    },
    /// Move pointer without button press to delivered-view coordinates.
    Hover { x: f64, y: f64 },
    /// Vertical and/or horizontal scroll at delivered-view coordinates (nonzero native units, +/-2000).
    Scroll {
        x: f64,
        y: f64,
        #[serde(default)]
        delta_x: i32,
        #[serde(default)]
        delta_y: i32,
    },
    /// Type text into an exact or currently focused editable element.
    TypeText {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        element: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<String>,
    },
    /// Press one physical key or shortcut on an exact or currently focused element.
    PressKey {
        /// Physical key or chord: a-z, 0-9, backspace, enter/return, tab, space, escape/esc,
        /// delete/del, insert/ins (Windows), home, end, page_up/page_down, up/down/left/right,
        /// f1..f20 (f21..f24 Windows), plus (keypad); modifiers: cmd/ctrl/shift/alt/win (Windows).
        key: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        element: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preparation: Option<rwi_core::KeyPreparation>,
    },
    /// Replace the entire value of one exact editable element.
    SetText {
        element: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<String>,
    },
    /// Bounded cancellation-aware pause between steps (1..=2000 ms).
    Wait { ms: u64 },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway::convenience) struct BatchArgs {
    /// Exact bound window target handle.
    pub(in crate::gateway::convenience) target: String,
    /// Stable caller request ID (1..=120 safe ASCII chars). Step i uses "{request_id}:s{i}".
    pub(in crate::gateway::convenience) request_id: String,
    /// Delivered view_id from computer.snapshot (required whenever any step uses view coordinates).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::gateway::convenience) view_id: Option<String>,
    /// Shared semantic frame for text/key steps; coordinate steps still use view_id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::gateway::convenience) frame: Option<String>,
    /// Ordered bounded sequence of 1..=24 actions on this exact window.
    pub(in crate::gateway::convenience) actions: Vec<BatchAction>,
    /// Abort remaining steps after the first step failure (default true).
    #[serde(default = "default_true")]
    pub(in crate::gateway::convenience) stop_on_error: bool,
    /// Capture one fresh read-only snapshot after releasing the lease (default true).
    #[serde(default = "default_true")]
    pub(in crate::gateway::convenience) snapshot_after: bool,
    /// Preview max_edge (64..=2048, default 1280) when snapshot_after=true.
    #[serde(default = "batch_snapshot_edge")]
    pub(in crate::gateway::convenience) max_edge: u32,
    /// Optional inter-step settle pause (0..=2000 ms, default 0) before subsequent
    /// coordinate steps on delayed-paint canvases (e.g. Qt/Krita).
    #[serde(default)]
    pub(in crate::gateway::convenience) step_settle_ms: u64,
    /// Optional base `observation_ref` from a prior `computer.snapshot` or
    /// `computer.batch` to return an inline semantic diff under `snapshot.diff`.
    /// Requires `snapshot_after=true` (1..=128 bytes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::gateway::convenience) diff_from: Option<String>,
    /// Maximum compact controls projected into `snapshot.elements` when
    /// `snapshot_after=true` (1..=128, default 64, matching `computer.snapshot`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::gateway::convenience) snapshot_limit: Option<usize>,
}

impl BatchAction {
    pub(super) fn kind_name(&self) -> &'static str {
        match self {
            Self::Click { .. } => "click",
            Self::Drag { .. } => "drag",
            Self::Hover { .. } => "hover",
            Self::Scroll { .. } => "scroll",
            Self::TypeText { .. } => "type_text",
            Self::PressKey { .. } => "press_key",
            Self::SetText { .. } => "set_text",
            Self::Wait { .. } => "wait",
        }
    }
    pub(super) fn needs_view(&self) -> bool {
        matches!(
            self,
            Self::Click { .. } | Self::Drag { .. } | Self::Hover { .. } | Self::Scroll { .. }
        )
    }
    pub(super) fn needs_lease(&self) -> bool {
        !matches!(self, Self::Wait { .. })
    }
}

pub(super) fn validate_batch(args: &BatchArgs) -> Result<bool, DeviceResult> {
    if args.target.is_empty() || !device::valid_id(&args.request_id) || args.request_id.len() > 120
    {
        return Err(invalid(
            "Supply exact target and stable request_id (1..=120 safe ASCII characters).",
        ));
    }
    if !(1..=MAX_BATCH_ACTIONS).contains(&args.actions.len()) {
        return Err(invalid("actions must contain 1..=24 steps."));
    }
    if !(64..=2048).contains(&args.max_edge) {
        return Err(invalid("max_edge must be 64..=2048."));
    }
    if args.step_settle_ms > MAX_BATCH_WAIT_MS {
        return Err(invalid("step_settle_ms must be 0..=2000."));
    }
    if !valid_optional_bound(&args.frame) {
        return Err(invalid(
            "frame must be nonempty and at most 512 bytes when supplied.",
        ));
    }
    if let Some(diff_from) = args.diff_from.as_deref() {
        if !args.snapshot_after {
            return Err(invalid("diff_from requires snapshot_after=true."));
        }
        if diff_from.trim().is_empty() || diff_from.len() > 128 {
            return Err(invalid("diff_from must be nonempty and at most 128 bytes."));
        }
    }
    if let Some(limit) = args.snapshot_limit {
        if !args.snapshot_after {
            return Err(invalid("snapshot_limit requires snapshot_after=true."));
        }
        if !(1..=128).contains(&limit) {
            return Err(invalid("snapshot_limit must be 1..=128."));
        }
    }
    let mut needs_view = false;
    let mut total_time_ms: u64 = 0;
    let mut had_mutation = false;
    for action in &args.actions {
        if action.needs_view() && had_mutation && args.step_settle_ms > 0 {
            total_time_ms = total_time_ms.saturating_add(args.step_settle_ms);
        }
        if action.needs_lease() {
            had_mutation = true;
        }
        match action {
            BatchAction::Click {
                x, y, click_count, ..
            } => {
                needs_view = true;
                if !x.is_finite() || !y.is_finite() || !(1..=3).contains(click_count) {
                    return Err(invalid(
                        "Batch click requires finite view x/y and click_count 1..=3.",
                    ));
                }
            }
            BatchAction::Drag {
                from,
                to,
                points,
                duration_ms,
            } => {
                needs_view = true;
                extract_drag_points(*from, *to, points.clone(), *duration_ms)?;
                total_time_ms = total_time_ms.saturating_add(*duration_ms);
            }
            BatchAction::Hover { x, y } => {
                needs_view = true;
                if !x.is_finite() || !y.is_finite() {
                    return Err(invalid("Batch hover requires finite view x/y."));
                }
            }
            BatchAction::Scroll {
                x,
                y,
                delta_x,
                delta_y,
            } => {
                needs_view = true;
                if !x.is_finite()
                    || !y.is_finite()
                    || rwi_core::ScrollDelta::new(*delta_x, *delta_y, 2000).is_err()
                {
                    return Err(invalid(
                        "Batch scroll requires finite view x/y and nonzero delta_x/delta_y within +/-2000.",
                    ));
                }
            }
            BatchAction::TypeText {
                text,
                element,
                frame,
            } => {
                if text.is_empty() || text.len() > 4096 {
                    return Err(invalid("type_text must contain 1..=4096 UTF-8 bytes."));
                }
                if !valid_optional_bound(element) || !valid_optional_bound(frame) {
                    return Err(invalid(
                        "type_text element/frame must be nonempty and at most 512 bytes.",
                    ));
                }
            }
            BatchAction::PressKey {
                key,
                element,
                frame,
                preparation,
            } => {
                if key.is_empty() || key.len() > 128 || key.contains('\0') {
                    return Err(invalid(
                        "press_key key must contain 1..=128 bytes without NUL.",
                    ));
                }
                let encoded = rwi_core::KeyChordPayload::encode(key.clone(), *preparation)
                    .map_err(|e| invalid(&e.to_string()))?;
                if encoded.len() > 512
                    || !valid_optional_bound(element)
                    || !valid_optional_bound(frame)
                {
                    return Err(invalid(
                        "press_key key envelope must be at most 512 bytes and element/frame must be bounded.",
                    ));
                }
            }
            BatchAction::SetText {
                element,
                text,
                frame,
            } => {
                if element.trim().is_empty() || element.len() > 512 {
                    return Err(invalid(
                        "set_text element must be nonempty and at most 512 bytes.",
                    ));
                }
                if text.len() > 4096 || text.contains('\0') {
                    return Err(invalid(
                        "set_text must contain 0..=4096 UTF-8 bytes without NUL.",
                    ));
                }
                if !valid_optional_bound(frame) {
                    return Err(invalid(
                        "set_text frame must be nonempty and at most 512 bytes.",
                    ));
                }
            }
            BatchAction::Wait { ms } => {
                if !(1..=MAX_BATCH_WAIT_MS).contains(ms) {
                    return Err(invalid("Batch wait ms must be 1..=2000."));
                }
                total_time_ms = total_time_ms.saturating_add(*ms);
            }
        }
    }
    if total_time_ms > MAX_BATCH_TIME_BUDGET_MS {
        return Err(invalid(
            "Total batch drag + wait duration must not exceed 25000 ms.",
        ));
    }
    if needs_view && args.view_id.as_deref().is_none_or(str::is_empty) {
        return Err(invalid(
            "view_id is required when any batch action uses view coordinates.",
        ));
    }
    Ok(needs_view)
}

fn valid_optional_bound(value: &Option<String>) -> bool {
    value
        .as_ref()
        .is_none_or(|value| !value.trim().is_empty() && value.len() <= 512)
}
