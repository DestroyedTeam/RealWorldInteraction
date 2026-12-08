//! Schema and fail-closed validation for `computer.wait_for`.
use super::*;

pub(super) const MIN_TIMEOUT_MS: u64 = 100;
pub(super) const MAX_TIMEOUT_MS: u64 = 30_000;
pub(super) const MIN_POLL_MS: u64 = 50;
pub(super) const MAX_POLL_MS: u64 = 2_000;
pub(super) const MAX_FILTER_BYTES: usize = 256;
const MIN_VISUAL_RATIO: f64 = 0.0001;
const MIN_SETTLE_MS: u64 = 100;
const MAX_SETTLE_MS: u64 = 15_000;

fn default_timeout_ms() -> u64 {
    5_000
}
fn default_poll_interval_ms() -> u64 {
    250
}
fn default_present() -> bool {
    true
}
fn default_min_changed_ratio() -> f64 {
    0.002
}
fn default_settle_ms() -> u64 {
    500
}
fn default_visual_max_edge() -> u32 {
    512
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::gateway::convenience) enum VisualWaitMode {
    /// Wait until decoded pixels diverge from the initial baseline frame by at least `min_changed_ratio`.
    Changed,
    /// Wait until decoded pixels stay below `min_changed_ratio` drift for at least `settle_ms`.
    Settled,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::gateway::convenience) struct WaitForArgs {
    /// Target handle required for window (`computer.discover`), control/unblocked
    /// (`computer.observe`), and visual (`computer.capture_visual`) waits; optional for foreground waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::gateway::convenience) target: Option<String>,
    /// Optional device_id for foreground waits (`computer.targets`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(in crate::gateway::convenience) device_id: Option<String>,
    /// Read-only condition to observe until matched or timeout_ms expires.
    pub(in crate::gateway::convenience) condition: WaitCondition,
    /// Total wait budget in milliseconds (100..=30000, default 5000).
    #[serde(default = "default_timeout_ms")]
    pub(in crate::gateway::convenience) timeout_ms: u64,
    /// Interval between read-only polls in milliseconds (50..=2000, default 250).
    #[serde(default = "default_poll_interval_ms")]
    pub(in crate::gateway::convenience) poll_interval_ms: u64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::gateway::convenience) enum WaitCondition {
    /// Poll computer.discover on a desktop target until a matching window appears (or disappears when present=false).
    Window {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title_contains: Option<String>,
        #[serde(
            default,
            alias = "app_contains",
            skip_serializing_if = "Option::is_none"
        )]
        owner_contains: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        visible: Option<bool>,
        #[serde(default = "default_present")]
        present: bool,
    },
    /// Poll computer.targets until current_foreground matches pid and/or window id.
    Foreground {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pid: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        window: Option<String>,
    },
    /// Poll computer.observe(inline_image=false) on a selected window target until a control matches (or disappears when present=false).
    Control {
        /// Case-insensitive substring of control name, description, or role.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        query: Option<String>,
        /// Case-insensitive exact or substring match on control role.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
        /// Case-insensitive substring match on control value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value_contains: Option<String>,
        #[serde(default = "default_present")]
        present: bool,
    },
    /// Poll read-only `computer.capture_visual(feedback="exclude")` on a selected window target
    /// and compare decoded pixels locally in pure Rust until pixels change or settle.
    /// Zero lease, zero focus steal, and never returns intermediate PNGs to the caller.
    Visual {
        mode: VisualWaitMode,
        /// Fraction of pixels changed (0.0001..=1.0, default 0.002 to ignore minor cursor blink).
        #[serde(default = "default_min_changed_ratio")]
        min_changed_ratio: f64,
        /// Minimum quiet duration in ms for `mode="settled"` (100..=15000, default 500, <= timeout_ms).
        #[serde(default = "default_settle_ms")]
        settle_ms: u64,
        /// Capture max_edge in pixels (64..=2048, default 512).
        #[serde(default = "default_visual_max_edge")]
        max_edge: u32,
    },
    /// Poll read-only `computer.observe(inline_image=false)` on a selected window target
    /// until the window is positively unblocked (`scene.blocked == false`), no system modal
    /// or `requires_human_action` interruption is active, and (unless `allow_ordinary_occlusion=true`)
    /// `window_occluded` is false. Fails closed when `scene.blocked` is null/unknown.
    Unblocked {
        /// When true, allows ordinary non-modal overlapping windows (`window_occluded=true`
        /// without `system_modal_present` or `requires_human_action`) while still refusing
        /// `blocked != false`, system modals, and human-action security prompts.
        #[serde(default)]
        allow_ordinary_occlusion: bool,
    },
}

pub(in crate::gateway::convenience) fn wait_for_tool() -> Tool {
    let schema = input_schema::<WaitForArgs>();
    Tool::new(
        "computer.wait_for",
        "Read-only bounded wait until a native window, foreground identity, control, visual pixel change/settle, or unblocked condition matches (or timeout_ms expires). Polls existing read-only tools (computer.discover, computer.targets, computer.observe with inline_image=false, or computer.capture_visual with feedback=exclude) without acquiring leases, activating windows, sending input, or returning intermediate PNG frames. Supports timeout_ms 100..30000 (default 5000) and poll_interval_ms 50..2000 (default 250). Returns matched evidence on success or wait_condition_timeout with the last observed state; never grants input authority or replays actions.",
        Arc::new(schema.as_object().unwrap().clone()),
    )
    .with_title("Wait for window, focus, control, visual, or unblocked state")
    .with_annotations(ToolAnnotations::new().read_only(true))
}

fn non_empty_bounded(value: Option<&str>) -> bool {
    value.is_some_and(|s| !s.is_empty() && s.len() <= MAX_FILTER_BYTES)
}

pub(in crate::gateway::convenience) fn validate_wait_for(
    args: &WaitForArgs,
) -> Result<(), DeviceResult> {
    if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&args.timeout_ms)
        || !(MIN_POLL_MS..=MAX_POLL_MS).contains(&args.poll_interval_ms)
    {
        return Err(invalid(
            "Use timeout_ms 100..=30000 and poll_interval_ms 50..=2000.",
        ));
    }
    if args
        .target
        .as_deref()
        .is_some_and(|t| t.is_empty() || t.len() > MAX_FILTER_BYTES)
    {
        return Err(invalid("target must be a non-empty bounded target handle."));
    }
    if args
        .device_id
        .as_deref()
        .is_some_and(|d| !device::valid_id(d))
    {
        return Err(invalid("device_id must be a valid bounded device ID."));
    }
    match &args.condition {
        WaitCondition::Window {
            pid,
            title_contains,
            owner_contains,
            visible,
            ..
        } => {
            if args.target.is_none() || args.device_id.is_some() {
                return Err(invalid(
                    "window wait requires desktop target and does not accept device_id.",
                ));
            }
            if pid.is_none()
                && title_contains.is_none()
                && owner_contains.is_none()
                && visible.is_none()
            {
                return Err(invalid(
                    "window wait requires at least one of pid, title_contains, owner_contains, or visible.",
                ));
            }
            if title_contains
                .as_deref()
                .is_some_and(|s| s.is_empty() || s.len() > MAX_FILTER_BYTES)
            {
                return Err(invalid("title_contains must be 1..=256 bytes."));
            }
            if owner_contains
                .as_deref()
                .is_some_and(|s| s.trim().is_empty() || s.len() > MAX_FILTER_BYTES)
            {
                return Err(invalid(
                    "owner_contains must be non-blank and 1..=256 bytes.",
                ));
            }
        }
        WaitCondition::Foreground { pid, window } => {
            if pid.is_none() && window.is_none() {
                return Err(invalid(
                    "foreground wait requires at least one of pid or window.",
                ));
            }
            if window
                .as_deref()
                .is_some_and(|s| s.is_empty() || s.len() > MAX_FILTER_BYTES)
            {
                return Err(invalid("window must be 1..=256 bytes."));
            }
        }
        WaitCondition::Control {
            query,
            role,
            value_contains,
            ..
        } => {
            if args.target.is_none() || args.device_id.is_some() {
                return Err(invalid(
                    "control wait requires selected window target and does not accept device_id.",
                ));
            }
            let any = [query.as_deref(), role.as_deref(), value_contains.as_deref()]
                .into_iter()
                .any(|filter| filter.is_some());
            if !any {
                return Err(invalid(
                    "control wait requires at least one of query, role, or value_contains.",
                ));
            }
            for filter in [query.as_deref(), role.as_deref(), value_contains.as_deref()]
                .into_iter()
                .flatten()
            {
                if !non_empty_bounded(Some(filter)) {
                    return Err(invalid("control filters must be 1..=256 bytes."));
                }
            }
        }
        WaitCondition::Visual {
            mode,
            min_changed_ratio,
            settle_ms,
            max_edge,
        } => {
            if args.target.is_none() || args.device_id.is_some() {
                return Err(invalid(
                    "visual wait requires selected window target and does not accept device_id.",
                ));
            }
            if !min_changed_ratio.is_finite()
                || !(MIN_VISUAL_RATIO..=1.0).contains(min_changed_ratio)
            {
                return Err(invalid(
                    "min_changed_ratio must be finite and within 0.0001..=1.0.",
                ));
            }
            if !(MIN_SETTLE_MS..=MAX_SETTLE_MS).contains(settle_ms) {
                return Err(invalid("settle_ms must be 100..=15000."));
            }
            if *mode == VisualWaitMode::Settled && *settle_ms > args.timeout_ms {
                return Err(invalid("settle_ms cannot exceed timeout_ms."));
            }
            if !(64..=2048).contains(max_edge) {
                return Err(invalid("max_edge must be 64..=2048."));
            }
        }
        WaitCondition::Unblocked { .. } => {
            if args.target.is_none() || args.device_id.is_some() {
                return Err(invalid(
                    "unblocked wait requires selected window target and does not accept device_id.",
                ));
            }
        }
    }
    Ok(())
}
