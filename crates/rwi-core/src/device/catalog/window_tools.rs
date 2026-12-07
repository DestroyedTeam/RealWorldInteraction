//! Device catalog definitions for window resize and state management (`RWI-PROP-20261208-003`).
use super::ToolDefinition;
use crate::device::api::{ResizeWindowArgs, WindowStateArgs};

pub(super) fn window_geometry_definitions() -> [ToolDefinition; 2] {
    [
        ToolDefinition {
            name: "computer.resize_window",
            description: "Explicitly resize the bound window to bounded logical display points (64..=16384 per edge) within its containing display. Lease-scoped and durable no-replay via request_id; invalidates cached frames/references on this target.",
            input_schema: serde_json::to_value(schemars::schema_for!(ResizeWindowArgs)).unwrap(),
            writes: true,
        },
        ToolDefinition {
            name: "computer.window_state",
            description: "Explicitly transition the bound window state (minimize, maximize within display, or restore). Lease-scoped and durable no-replay via request_id; works without a prior screenshot so minimized windows can be restored.",
            input_schema: serde_json::to_value(schemars::schema_for!(WindowStateArgs)).unwrap(),
            writes: true,
        },
    ]
}
