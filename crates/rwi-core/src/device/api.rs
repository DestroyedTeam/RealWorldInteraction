//! Shared typed capability arguments, used by adapter schema and device execution.
use crate::{Intent, Locator, Predicate};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecoverInputArgs {
    pub device_id: String,
    pub resource_domain: String,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObserveArgs {
    pub target: String,
    #[serde(default = "yes")]
    pub inline_image: bool,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
    pub region: Option<[u32; 4]>,
    /// Optional previously observed element ID on this exact bound window to
    /// use as the bounded AX/UIA subtree root (drill-down).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_element: Option<String>,
}
fn yes() -> bool {
    true
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureVisualArgs {
    pub target: String,
    #[serde(default = "visual_edge")]
    #[schemars(range(min = 64, max = 2048))]
    pub max_edge: u32,
    #[serde(default)]
    pub feedback: crate::VisualFeedbackMode,
    /// Delivery container. Omitted: lossy `jpeg` overview (quality 70);
    /// `png` returns the exact lossless capture bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<crate::ImageFormat>,
    /// JPEG quality 40..=95 (default 70). Rejected with `format: "png"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 40, max = 95))]
    pub quality: Option<u8>,
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
fn visual_edge() -> u32 {
    1024
}
impl CaptureVisualArgs {
    /// Overview captures default to JPEG; exact-pixel callers ask for PNG.
    pub fn encoding(&self) -> crate::Result<crate::ImageEncoding> {
        crate::ImageEncoding::resolve(self.format, self.quality, crate::ImageFormat::Jpeg)
    }
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiveArgs {
    pub target: String,
    pub action: crate::LiveAction,
    #[serde(default)]
    pub options: Option<crate::LiveOptions>,
    /// Internal adapter-to-device visibility delivery, excluded from MCP schema.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub view: Option<crate::LiveViewUpdate>,
}
/// Agent cached-only API; deliberately absent from the model tool catalog.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiveImageArgs {
    pub target: String,
    pub query: crate::live_image::LiveImageQuery,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolveArgs {
    pub target: String,
    pub frame: String,
    pub locator: Locator,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClaimArgs {
    pub target: String,
    #[serde(default = "ttl")]
    pub ttl_ms: u64,
    /// Optional cooperative FIFO turn-negotiation wait in milliseconds (0..=30000)
    /// when another cooperating RWI session currently holds this desktop lease.
    #[serde(default)]
    pub wait_ms: Option<u64>,
    /// Optional human-readable label identifying the claiming AI session/handler.
    #[serde(default)]
    pub holder: Option<String>,
}
fn ttl() -> u64 {
    30000
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseArgs {
    #[serde(default)]
    pub device_id: Option<String>,
    pub lease: String,
}
/// Visual-only pointer feedback request.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PointerFeedbackArgs {
    pub target: String,
    pub visible: bool,
    #[serde(default)]
    pub point: Option<[f64; 2]>,
}
/// Explicit window move onto a requested display. Placement is idempotent:
/// repeating the same move never presses any input again.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveWindowArgs {
    pub target: String,
    pub lease: String,
    pub reference: String,
    pub request_id: String,
    pub display: crate::DisplayTarget,
}
/// Explicit lease-scoped native window resize to bounded platform-native desktop units
/// (macOS logical desktop points / Windows PMv2 physical pixels, matching `discover`/`observe`).
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResizeWindowArgs {
    pub target: String,
    pub lease: String,
    pub request_id: String,
    #[schemars(range(min = 64, max = 16384))]
    pub width: u32,
    #[schemars(range(min = 64, max = 16384))]
    pub height: u32,
}
/// Explicit lease-scoped native window state transition (`minimize`/`maximize`/`restore`).
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowStateArgs {
    pub target: String,
    pub lease: String,
    pub request_id: String,
    pub state: crate::WindowStateAction,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActArgs {
    pub target: String,
    pub reference: String,
    pub lease: String,
    pub request_id: String,
    pub intent: Intent,
    pub value: Option<String>,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetTextArgs {
    pub target: String,
    pub frame: String,
    pub element: String,
    pub request_id: String,
    pub text: String,
    pub lease: String,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FocusElementArgs {
    pub target: String,
    pub frame: String,
    pub element: String,
    pub request_id: String,
    /// Internal device lease, acquired by the four-field model convenience call.
    pub lease: String,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WindowLocalArgs {
    pub target: String,
    pub frame: String,
    pub kind: crate::window_local::WindowLocalKind,
    pub request_id: String,
    /// Internal device lease, acquired by the strict four-field model call.
    pub lease: String,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckedActArgs {
    pub target: String,
    pub frame: String,
    pub element: String,
    pub lease: String,
    pub request_id: String,
    pub intent: Intent,
    pub value: Option<String>,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LaunchArgs {
    pub target: String,
    pub lease: String,
    pub authorization_id: String,
    pub request_id: String,
    #[serde(default = "timeout")]
    pub timeout_ms: u64,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LifecyclePreflightArgs {
    pub target: String,
    pub authorization_id: String,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActivateArgs {
    pub target: String,
    pub lease: String,
    pub authorization_id: String,
    pub request_id: String,
    pub expected_foreground: Option<crate::lifecycle::WindowIdentity>,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LifecycleReceiptArgs {
    pub target: String,
    pub kind: String,
    pub authorization_id: String,
    pub request_id: String,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VerifyArgs {
    pub target: String,
    pub frame: String,
    pub element: Option<String>,
    pub request_id: Option<String>,
    pub predicate: Predicate,
    pub expected: String,
    #[serde(default = "timeout")]
    pub timeout_ms: u64,
    #[serde(default = "samples")]
    pub stable_samples: u32,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
fn timeout() -> u64 {
    1000
}
fn samples() -> u32 {
    2
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArtifactArgs {
    #[serde(default)]
    pub device_id: Option<String>,
    pub artifact_id: String,
    #[serde(default)]
    pub offset: usize,
    #[serde(default = "chunk")]
    pub length: usize,
    #[serde(default)]
    pub as_image: bool,
}
fn chunk() -> usize {
    1024 * 1024
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TargetArgs {
    pub target: String,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
    pub cursor: Option<String>,
    pub pid: Option<u32>,
    pub title_contains: Option<String>,
    /// Case-insensitive substring match against app owner_name (and bundle_id on macOS).
    #[serde(default, alias = "app_contains")]
    pub owner_contains: Option<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BindArgs {
    pub target: String,
    pub selection: crate::WindowSelection,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OperationArgs {
    pub operation_ref: super::OperationRef,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OperationQueryArgs {
    pub selector: super::OperationSelector,
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageArgs {
    pub target: String,
    pub frame: String,
    pub artifact_id: String,
    pub crop: Option<[u32; 4]>,
    #[serde(default = "edge")]
    pub max_edge: u32,
    /// Delivery container. Omitted: lossless `png` for a `crop` tile (the
    /// on-demand small-text path) and lossy `jpeg` (quality 70) for the
    /// uncropped overview preview. Mapping geometry is identical for both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<crate::ImageFormat>,
    /// JPEG quality 40..=95 (default 70). Rejected with `format: "png"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 40, max = 95))]
    pub quality: Option<u8>,
    /// Correlation only; never an execution/query/cancellation identity.
    #[serde(default, rename = "correlation_id", alias = "operation_id")]
    pub operation_id: Option<String>,
}
fn edge() -> u32 {
    1200
}
impl ImageArgs {
    /// Crop tiles keep exact pixels by default; overview previews are JPEG.
    pub fn encoding(&self) -> crate::Result<crate::ImageEncoding> {
        let default = if self.crop.is_some() {
            crate::ImageFormat::Png
        } else {
            crate::ImageFormat::Jpeg
        };
        crate::ImageEncoding::resolve(self.format, self.quality, default)
    }
}
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResolveViewArgs {
    pub target: String,
    pub view_id: String,
    pub x: f64,
    pub y: f64,
    /// Opt in only for a visible compact red-dot cluster on an animated canvas.
    #[serde(default)]
    pub red_marker_cluster: bool,
}

/// Retire only an independent window target, never the device context root.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DetachWindowArgs {
    pub target: String,
    #[serde(default, alias = "correlation_id")]
    pub operation_id: Option<String>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FocusWindowArgs {
    pub target: String,
    pub lease: String,
    pub reference: String,
    pub request_id: String,
    pub expected_foreground: crate::ForegroundState,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HotkeyArgs {
    pub target: String,
    pub lease: String,
    pub request_id: String,
    /// One physical key/chord (e.g. cmd+tab, ctrl+s, page_down); never text or a shell command.
    /// Keys: a-z, 0-9, backspace, enter/return, tab, space, escape/esc, delete/del,
    /// insert/ins (Windows), home, end, page_up/page_down, up/down/left/right,
    /// f1..f20 (f21..f24 Windows), plus (keypad); modifiers: cmd/ctrl/shift/alt/win (Windows).
    pub key: String,
    pub expected_foreground: crate::ForegroundState,
}
