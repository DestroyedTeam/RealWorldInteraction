//! Device catalog definitions for window resize and state management (`RWI-PROP-20261208-003`).
use super::ToolDefinition;
use crate::device::api::{ResizeWindowArgs, WindowStateArgs};

pub(super) fn window_geometry_definitions() -> [ToolDefinition; 2] {
    [
        ToolDefinition {
            name: "computer.resize_window",
            description: "Explicitly resize the bound window to bounded platform-native desktop units (width & height in 64..=16384: macOS logical desktop points or Windows PMv2 physical pixels, matching discover/observe) within its containing display work area. Lease-scoped and durable no-replay via request_id; invalidates cached frames/references on this target when dispatched.",
            input_schema: serde_json::to_value(schemars::schema_for!(ResizeWindowArgs)).unwrap(),
            writes: true,
        },
        ToolDefinition {
            name: "computer.window_state",
            description: "Explicitly transition the bound window state (minimize, maximize within display work area, or restore). Lease-scoped and durable no-replay via request_id; works without a prior screenshot so minimized windows can be restored. macOS uses AX attributes without activation; Windows uses ShowWindowAsync, which is OS-managed and may affect foreground focus (sampled in foreground_before/foreground_after).",
            input_schema: serde_json::to_value(schemars::schema_for!(WindowStateArgs)).unwrap(),
            writes: true,
        },
    ]
}
