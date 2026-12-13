//! Bounded local preview control. No image stream or input authority is implied.
use crate::{DisplayTarget, Engine, Result, WindowRelation, WindowSelection, fault, operation};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Actions for controlling an already-owned Live preview session.
/// `complete` plays a brief emerald task-completion animation on the Live panel and closes cleanly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LiveAction {
    Start,
    Pause,
    Hide,
    Resume,
    Complete,
    Stop,
    Status,
}

/// An already-owned preview's bounded control plane. No capture, target selection,
/// native input or preview creation is exposed through this handle. The backend
/// must revoke it when its owning session/binding is retired. Presence sequences
/// and expiry remain native checks, not facts inferred from an input operation.
pub trait LiveController: Send + Sync {
    /// Read an already-owned cached PNG only; never capture or renew presence.
    fn latest_image(
        &self,
        _: crate::live_image::LiveImageQuery,
    ) -> Result<crate::live_image::LiveImageReply> {
        Err(fault(
            "capability_unavailable",
            "Cached Live image export is not implemented on this backend.",
        ))
    }
    fn control(&self, action: LiveAction) -> Result<serde_json::Value>;
    fn view_update(&self, update: LiveViewUpdate) -> Result<serde_json::Value>;
    /// Control a preview ONLY if it was started as a session-companion Live panel.
    /// Manual Live previews are never modified or stopped through this path.
    fn control_companion(&self, _action: LiveAction) -> Result<serde_json::Value> {
        Err(fault(
            "capability_unavailable",
            "Companion Live control is not implemented on this backend.",
        ))
    }
    /// Non-blocking fast path for pushing a remote Companion Live frame directly
    /// into an already-running presenter session without acquiring the work executor lock.
    /// Returns `Ok(None)` when no active session exists and the caller must create one.
    fn present_remote_companion(
        &self,
        _frame: &RemoteCompanionFrame,
    ) -> Result<Option<serde_json::Value>> {
        Err(fault(
            "capability_unavailable",
            "Non-blocking remote companion presentation is not implemented on this backend.",
        ))
    }
    /// Non-blocking fast path for renewing an already-running Companion Live session's
    /// deadline and Host-app scope when the source target is unchanged.
    /// Returns `Ok(None)` when no active matching session exists and full sync is needed.
    fn refresh_companion_deadline(
        &self,
        _source_target: &str,
        _duration_ms: u64,
        _host_client_pid: Option<u32>,
    ) -> Result<Option<serde_json::Value>> {
        Ok(None)
    }
}

/// Opaque read-only visual capture source exported by one backend so a sibling
/// root backend in the same context can start or follow one companion Live panel
/// without recreating the panel or crossing device/session boundaries.
pub struct LiveSourceHandle(pub Box<dyn std::any::Any + Send>);

/// Verified PNG frame pushed by the platform-neutral MCP adapter from a headless
/// remote/VM device producer onto the operator host's native Companion Live panel.
#[derive(Clone, Debug)]
pub struct RemoteCompanionFrame {
    pub source_device: String,
    pub title: String,
    pub image_size: [u32; 2],
    pub png: Vec<u8>,
    pub app_icon_id: Option<String>,
    pub app_icon_label: Option<String>,
    pub app_icon_png: Option<Vec<u8>>,
    pub options: LiveOptions,
}

pub type LiveControllers =
    std::collections::BTreeMap<String, Result<std::sync::Arc<dyn LiveController>>>;

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LiveOptions {
    /// Explicit display for the user's preview panel, independent of source display.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schemars(required)]
    pub display: Option<DisplayTarget>,
    #[serde(default = "label")]
    pub label: String,
    /// Capture detail and the preferred size of the native preview panel.
    #[serde(default = "edge")]
    pub max_edge: u32,
    #[serde(default = "interval")]
    pub interval_ms: u64,
    /// Hard lifetime bound, also covering an unclean Host disconnect.
    #[serde(default = "duration")]
    pub duration_ms: u64,
    /// Up to three explicitly discovered additional visual windows. This is
    /// observation-only; it does not assert ownership or grant input authority.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_windows: Vec<WindowSelection>,
    /// Adapter-owned Host view binding. Never supplied by the model-facing tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub host_view_id: Option<String>,
    /// Adapter-only Host pixel delivery, never an implicit native-overlay fallback.
    #[serde(default, skip_serializing_if = "is_false")]
    #[schemars(skip)]
    pub host_image_only: bool,
    /// Adapter-only session-companion Live flag (at most one active companion panel per display).
    #[serde(default, skip_serializing_if = "is_false")]
    #[schemars(skip)]
    pub companion: bool,
    /// Adapter-only PID of the MCP client process (resolved natively on macOS to the owning
    /// Host Harness GUI app so native Companion Live hides automatically when switching away).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub host_client_pid: Option<u32>,
    /// Adapter-only pin flag: when true, native Companion Live stays visible across app switches.
    #[serde(default, skip_serializing_if = "is_false")]
    #[schemars(skip)]
    pub pinned: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LiveViewUpdate {
    pub view_id: String,
    pub sequence: u64,
    pub visible: bool,
}
impl LiveViewUpdate {
    pub fn validate(&self) -> Result<()> {
        if !valid_view_id(&self.view_id) || self.sequence == 0 {
            return Err(fault(
                "invalid_live_view",
                "Use the adapter-owned view binding and a positive sequence.",
            ));
        }
        Ok(())
    }
}
fn valid_view_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn is_false(value: &bool) -> bool {
    !value
}
fn label() -> String {
    "RWI Live".into()
}
/// Live previews are an overview; 1280 keeps Retina frames small while
/// explicit callers may still request up to 2048.
fn edge() -> u32 {
    crate::DEFAULT_OVERVIEW_MAX_EDGE
}
fn interval() -> u64 {
    500
}
fn duration() -> u64 {
    120_000
}
impl LiveOptions {
    pub fn validate(&self) -> Result<()> {
        if self.host_client_pid == Some(0) {
            return Err(fault(
                "invalid_live_presentation",
                "Host client PID must be positive when provided.",
            ));
        }
        if self.host_image_only {
            if self.host_view_id.is_none() || self.display.is_some() {
                return Err(fault(
                    "invalid_live_presentation",
                    "Host images require the adapter-owned view binding and no native viewer display.",
                ));
            }
        } else if let Some(display) = self.display.as_ref() {
            display.validate()?;
        } else if !self.companion {
            return Err(fault(
                "invalid_live_presentation",
                "Native previews need one explicit viewer display.",
            ));
        }
        if self.additional_windows.len() > 3
            || self
                .additional_windows
                .iter()
                .enumerate()
                .any(|(index, window)| {
                    window.pid == 0
                        || window.window.is_empty()
                        || window.window.len() > 128
                        || window.native_epoch.is_empty()
                        || window.native_epoch.len() > 128
                        || !matches!(window.relation, WindowRelation::Initial)
                        || self.additional_windows[..index]
                            .iter()
                            .any(|other| other.window == window.window)
                })
        {
            return Err(fault(
                "invalid_live_sources",
                "Use at most three distinct, explicitly discovered initial window selections; this grants no input or ownership relationship.",
            ));
        }
        if !(64..=2048).contains(&self.max_edge)
            || !(250..=2000).contains(&self.interval_ms)
            || !(1000..=600_000).contains(&self.duration_ms)
            || self.label.is_empty()
            || self.label.chars().count() > 64
            || self.label.chars().any(char::is_control)
            || self
                .host_view_id
                .as_deref()
                .is_some_and(|id| !valid_view_id(id))
        {
            return Err(fault(
                "invalid_live_options",
                "Use max_edge 64..2048, interval_ms 250..2000, duration_ms 1000..600000 and a 1..64 character label.",
            ));
        }
        Ok(())
    }
}
impl Engine {
    /// Metadata-only export under the executor's ordinary serialized lane. The
    /// caller retains exact target ownership; handles cannot create a preview.
    pub fn live_controllers(&self) -> LiveControllers {
        self.targets
            .iter()
            .map(|(target, registered)| (target.clone(), registered.backend.live_controller()))
            .collect()
    }
    pub fn live_view(&mut self, target: &str, update: LiveViewUpdate) -> Result<serde_json::Value> {
        operation::checkpoint("live_view_presence")?;
        update.validate()?;
        self.backend(target)?.live_view(update)
    }
    pub fn live(
        &mut self,
        target: &str,
        action: LiveAction,
        options: Option<LiveOptions>,
    ) -> Result<serde_json::Value> {
        operation::checkpoint("live_control")?;
        if action == LiveAction::Start {
            options
                .as_ref()
                .ok_or_else(|| {
                    fault(
                        "invalid_live_options",
                        "Start requires an explicit preview display and options.",
                    )
                })?
                .validate()?;
        } else if options.is_some() {
            return Err(fault(
                "invalid_live_options",
                "Options are only accepted by start; stop and start to reconfigure.",
            ));
        }
        self.backend(target)?.live(action, options)
    }
    /// Start, hot-swap, or renew the single context-owned companion Live panel on
    /// `owner_target` (the non-detachable root desktop target) using the read-only
    /// visual source currently selected on `source_target` within the same identity.
    pub fn companion_live_sync(
        &mut self,
        owner_target: &str,
        source_target: &str,
        mut options: LiveOptions,
    ) -> Result<serde_json::Value> {
        operation::checkpoint("companion_live_sync")?;
        if !options.host_image_only && options.host_view_id.is_some() {
            return Err(fault(
                "invalid_live_presentation",
                "Companion Live native presentation cannot carry a Host view binding.",
            ));
        }
        options.companion = true;
        options.validate()?;
        let owner_identity = self.identity(owner_target)?;
        let source_identity = self.identity(source_target)?;
        if owner_identity != source_identity {
            return Err(fault(
                "session_mismatch",
                "Companion Live owner and source targets must share one desktop identity.",
            ));
        }
        if owner_target != source_target
            && self
                .targets
                .get(owner_target)
                .is_some_and(|t| t.parent.is_some())
        {
            return Err(fault(
                "companion_owner_root_required",
                "Companion Live must be owned by the context root target.",
            ));
        }
        let source = self.backend(source_target)?.export_live_source()?;
        self.backend(owner_target)?
            .companion_live_sync(source, options)
    }

    /// Present a headless remote device's verified PNG frame on the operator host's
    /// single context-owned Companion Live panel.
    pub fn companion_live_present_remote(
        &mut self,
        owner_target: &str,
        mut frame: RemoteCompanionFrame,
    ) -> Result<serde_json::Value> {
        operation::checkpoint("companion_live_present_remote")?;
        if self
            .targets
            .get(owner_target)
            .is_some_and(|t| t.parent.is_some())
        {
            return Err(fault(
                "companion_owner_root_required",
                "Companion Live must be owned by the context root target.",
            ));
        }
        frame.options.companion = true;
        frame.options.host_image_only = false;
        frame.options.host_view_id = None;
        frame.options.validate()?;
        self.backend(owner_target)?
            .companion_live_present_remote(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn additional_live_sources_are_bounded_explicit_and_not_owner_claims() {
        let selection = serde_json::json!({"window":"cgwindow:7","pid":23,"native_epoch":"epoch","relation":"initial"});
        let make = |windows| {
            serde_json::from_value::<LiveOptions>(
                serde_json::json!({"display":{"id":1},"additional_windows":windows}),
            )
            .unwrap()
        };
        make(vec![selection.clone()]).validate().unwrap();
        assert!(
            make(vec![selection.clone(), selection.clone()])
                .validate()
                .is_err()
        );
        let mut bad = selection.clone();
        bad["relation"] = serde_json::json!("owned_popup");
        assert!(make(vec![bad]).validate().is_err());
        let mut bad = selection.clone();
        bad["pid"] = serde_json::json!(0);
        assert!(make(vec![bad]).validate().is_err());
        assert!(
            make(
                (0..4)
                    .map(|i| {
                        let mut s = selection.clone();
                        s["window"] = serde_json::json!(format!("cgwindow:{i}"));
                        s
                    })
                    .collect::<Vec<_>>()
            )
            .validate()
            .is_err()
        );
        let empty = make(vec![]);
        assert!(
            serde_json::to_value(empty)
                .unwrap()
                .get("additional_windows")
                .is_none()
        );
    }
    #[test]
    fn live_options_bound_duration_rate_memory_and_preview_display() {
        let valid: LiveOptions =
            serde_json::from_value(serde_json::json!({"display":{"id":7}})).unwrap();
        valid.validate().unwrap();
        assert_eq!(valid.max_edge, 1280);
        for bad in [
            serde_json::json!({"display":{}}),
            serde_json::json!({"display":{"id":7},"duration_ms":600001}),
            serde_json::json!({"display":{"id":7},"interval_ms":1}),
            serde_json::json!({"display":{"id":7},"max_edge":2049}),
            serde_json::json!({"display":{"id":7},"label":"line\nbreak"}),
        ] {
            assert!(
                serde_json::from_value::<LiveOptions>(bad)
                    .unwrap()
                    .validate()
                    .is_err()
            );
        }
    }
    #[test]
    fn host_presence_fields_are_internal_and_strictly_validated() {
        let schema =
            serde_json::to_value(schemars::schema_for!(crate::device::api::LiveArgs)).unwrap();
        assert!(!schema.to_string().contains("host_view_id"));
        assert!(schema["properties"].get("view").is_none());
        for (id, sequence) in [("".into(), 1), ("A".repeat(32), 1), ("a".repeat(32), 0)] {
            assert!(
                LiveViewUpdate {
                    view_id: id,
                    sequence,
                    visible: true
                }
                .validate()
                .is_err()
            );
        }
        LiveViewUpdate {
            view_id: "a".repeat(32),
            sequence: 1,
            visible: true,
        }
        .validate()
        .unwrap();
        assert_eq!(
            serde_json::to_value(LiveAction::Hide).unwrap(),
            serde_json::json!("hide")
        );
    }
}

#[cfg(test)]
mod host_image_mode_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn f36_host_image_contract_needs_owned_binding_not_a_viewer_display() {
        let v: LiveOptions =
            serde_json::from_value(json!({"host_image_only":true,"host_view_id":"a".repeat(32)}))
                .unwrap();
        v.validate().unwrap();
        assert!(v.display.is_none());
        for bad in [
            json!({"host_image_only":true}),
            json!({"host_image_only":true,"host_view_id":"a".repeat(32),"display":{"id":1}}),
            json!({"host_image_only":true,"host_view_id":"invalid"}),
            json!({}),
        ] {
            assert!(
                serde_json::from_value::<LiveOptions>(bad)
                    .unwrap()
                    .validate()
                    .is_err()
            );
        }
    }
    #[test]
    fn f36_host_image_legacy_native_defaults_and_serialization_remain_explicit() {
        let v: LiveOptions = serde_json::from_value(json!({"display":{"id":1}})).unwrap();
        v.validate().unwrap();
        assert!(!v.host_image_only);
        let v = serde_json::to_value(v).unwrap();
        assert_eq!(v["display"]["id"], 1);
        assert!(v.get("host_image_only").is_none());
        let host: LiveOptions =
            serde_json::from_value(json!({"host_image_only":true,"host_view_id":"a".repeat(32)}))
                .unwrap();
        let host = serde_json::to_value(host).unwrap();
        assert_eq!(host["host_image_only"], true);
        assert!(host.get("display").is_none());
    }
    #[test]
    fn f36_host_image_internal_flag_is_not_a_public_model_option() {
        let s = serde_json::to_value(schemars::schema_for!(LiveOptions)).unwrap();
        assert!(s["properties"].get("host_image_only").is_none());
        assert!(s["properties"].get("host_view_id").is_none());
        assert!(s["properties"].get("companion").is_none());
        assert!(
            s["required"]
                .as_array()
                .unwrap()
                .contains(&json!("display"))
        );
        assert_eq!(s["additionalProperties"], false);
    }
    #[test]
    fn companion_live_options_allow_default_display_and_headless_remote_producer() {
        let ok: LiveOptions = serde_json::from_value(json!({"companion":true})).unwrap();
        ok.validate().unwrap();
        assert!(ok.display.is_none());
        let headless: LiveOptions = serde_json::from_value(
            json!({"companion":true,"host_image_only":true,"host_view_id":"a".repeat(32)}),
        )
        .unwrap();
        headless.validate().unwrap();
        let bad_no_view: LiveOptions =
            serde_json::from_value(json!({"companion":true,"host_image_only":true})).unwrap();
        assert!(bad_no_view.validate().is_err());
        let bad_with_display: LiveOptions = serde_json::from_value(json!({
            "companion": true,
            "host_image_only": true,
            "host_view_id": "a".repeat(32),
            "display": {"id": 1}
        }))
        .unwrap();
        assert!(bad_with_display.validate().is_err());
        let normal: LiveOptions = serde_json::from_value(json!({"display":{"id":1}})).unwrap();
        assert!(
            serde_json::to_value(normal)
                .unwrap()
                .get("companion")
                .is_none()
        );
    }
    #[test]
    fn live_action_schema_is_flat_string_enum_including_complete() {
        let s = serde_json::to_value(schemars::schema_for!(LiveAction)).unwrap();
        assert!(s.get("oneOf").is_none(), "schema must be flat enum: {s}");
        assert_eq!(s["type"], "string");
        let values = s["enum"].as_array().expect("flat enum values");
        for expected in [
            "start", "pause", "hide", "resume", "complete", "stop", "status",
        ] {
            assert!(values.contains(&json!(expected)), "missing {expected}");
        }
    }
}
