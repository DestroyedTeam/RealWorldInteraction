//! Shared pure-Rust window resize & state management contracts (`RWI-PROP-20261208-003`).
use crate::{Result, fault};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const MIN_WINDOW_EDGE_PT: u32 = 64;
pub const MAX_WINDOW_EDGE_PT: u32 = 16_384;

/// Bounded platform-native window dimensions (64..=16384 per edge):
/// macOS logical desktop points (`macos_desktop_points`) or Windows Per-Monitor V2
/// physical pixels (`device_physical_pixels_pmv2`), matching `discover`/`observe`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowSize {
    /// Target window width in platform-native desktop units (64..=16384; macOS logical points / Windows PMv2 physical pixels).
    #[schemars(range(min = 64, max = 16384))]
    pub width: u32,
    /// Target window height in platform-native desktop units (64..=16384; macOS logical points / Windows PMv2 physical pixels).
    #[schemars(range(min = 64, max = 16384))]
    pub height: u32,
}

impl WindowSize {
    pub fn validate(self) -> Result<()> {
        if !(MIN_WINDOW_EDGE_PT..=MAX_WINDOW_EDGE_PT).contains(&self.width)
            || !(MIN_WINDOW_EDGE_PT..=MAX_WINDOW_EDGE_PT).contains(&self.height)
        {
            return Err(fault(
                "invalid_window_size",
                "Window width and height must each be within 64..=16384 platform-native desktop units (macOS logical points / Windows PMv2 physical pixels).",
            ));
        }
        Ok(())
    }
}

/// Explicit native window state transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WindowStateAction {
    /// Minimize/iconify the bound window (macOS AXMinimized=true; Windows ShowWindowAsync SW_MINIMIZE).
    Minimize,
    /// Maximize/zoom the bound window within its containing display work area (never entering macOS native FullScreen Space; Windows ShowWindowAsync SW_MAXIMIZE).
    Maximize,
    /// Restore a minimized or maximized window to normal visible bounds (macOS AXMinimized=false / saved bounds; Windows ShowWindowAsync SW_RESTORE).
    Restore,
}

impl WindowStateAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Minimize => "minimize",
            Self::Maximize => "maximize",
            Self::Restore => "restore",
        }
    }
}

/// Model-facing convenience request for `computer.resize_window`.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResizeWindowRequest {
    pub target: String,
    pub request_id: String,
    /// Target window width in platform-native desktop units (64..=16384; macOS logical points / Windows PMv2 physical pixels).
    #[schemars(range(min = 64, max = 16384))]
    pub width: u32,
    /// Target window height in platform-native desktop units (64..=16384; macOS logical points / Windows PMv2 physical pixels).
    #[schemars(range(min = 64, max = 16384))]
    pub height: u32,
}

/// Model-facing convenience request for `computer.window_state`.
#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowStateRequest {
    pub target: String,
    pub request_id: String,
    pub state: WindowStateAction,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_size_validation_enforces_logical_bounds() {
        assert!(
            WindowSize {
                width: 64,
                height: 64
            }
            .validate()
            .is_ok()
        );
        assert!(
            WindowSize {
                width: 1920,
                height: 1080
            }
            .validate()
            .is_ok()
        );
        assert_eq!(
            WindowSize {
                width: 63,
                height: 400
            }
            .validate()
            .unwrap_err()
            .code,
            "invalid_window_size"
        );
        assert_eq!(
            WindowSize {
                width: 800,
                height: 16_385
            }
            .validate()
            .unwrap_err()
            .code,
            "invalid_window_size"
        );
    }

    #[test]
    fn window_state_action_roundtrips_snake_case() {
        for (raw, expected) in [
            ("\"minimize\"", WindowStateAction::Minimize),
            ("\"maximize\"", WindowStateAction::Maximize),
            ("\"restore\"", WindowStateAction::Restore),
        ] {
            let parsed: WindowStateAction = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }
    }
}
