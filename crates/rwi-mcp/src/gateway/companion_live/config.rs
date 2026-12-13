//! Companion Live configuration, sub-session env suppression, and tool classifiers.
use rwi_native_link::device::{
    CompanionLiveConfig, CompanionLiveScope, DEFAULT_COMPANION_IDLE_COMPLETE_MS,
};
use serde_json::{Value, json};
use std::time::Duration;

pub(super) const DEFAULT_KEEPALIVE_REFRESH_MS: u64 = 30_000;

#[derive(Clone, Debug)]
pub(super) struct EffectiveConfig {
    pub(super) enabled: bool,
    pub(super) scope: CompanionLiveScope,
    pub(super) idle_complete: Duration,
    pub(super) keepalive_refresh: Duration,
    pub(super) display_id: Option<u32>,
    pub(super) max_edge: Option<u32>,
    pub(super) interval_ms: Option<u64>,
    pub(super) presenter_device_id: Option<String>,
}

impl Default for EffectiveConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            scope: CompanionLiveScope::RemoteOrBackground,
            idle_complete: Duration::from_millis(DEFAULT_COMPANION_IDLE_COMPLETE_MS),
            keepalive_refresh: Duration::from_millis(DEFAULT_KEEPALIVE_REFRESH_MS),
            display_id: None,
            max_edge: None,
            interval_ms: None,
            presenter_device_id: None,
        }
    }
}

impl EffectiveConfig {
    pub(super) fn build_options(&self) -> Value {
        let idle_ms = u64::try_from(self.idle_complete.as_millis()).unwrap_or(120_000);
        let duration_ms = idle_ms.saturating_mul(2).clamp(60_000, 600_000);
        let mut opts = serde_json::Map::new();
        opts.insert("companion".into(), json!(true));
        opts.insert("duration_ms".into(), json!(duration_ms));
        opts.insert("host_client_pid".into(), json!(std::process::id()));
        if let Some(display_id) = self.display_id {
            opts.insert("display".into(), json!({"id": display_id}));
        }
        if let Some(max_edge) = self.max_edge {
            opts.insert("max_edge".into(), json!(max_edge));
        }
        if let Some(interval_ms) = self.interval_ms {
            opts.insert("interval_ms".into(), json!(interval_ms));
        }
        Value::Object(opts)
    }

    pub(super) fn build_headless_options(&self, host_view_id: &str) -> Value {
        let idle_ms = u64::try_from(self.idle_complete.as_millis()).unwrap_or(120_000);
        let duration_ms = idle_ms.saturating_mul(2).clamp(60_000, 600_000);
        json!({
            "companion": true,
            "host_image_only": true,
            "host_view_id": host_view_id,
            "max_edge": self.max_edge.unwrap_or(960).clamp(64, 1280),
            "interval_ms": self.interval_ms.unwrap_or(250).clamp(250, 2000),
            "duration_ms": duration_ms,
        })
    }

    /// Whether a local-device tool result should trigger/keep an automatic native floating
    /// Companion Live panel (`RWI-TICKET-20261213-003`). Remote/cross-device ops always pass.
    pub(super) fn allow_local_auto_panel(&self, already_active: bool, data: &Value) -> bool {
        match self.scope {
            CompanionLiveScope::All => true,
            CompanionLiveScope::RemoteOnly => false,
            CompanionLiveScope::RemoteOrBackground => {
                already_active || result_indicates_background_or_occluded(data)
            }
        }
    }

    #[cfg(all(test, unix))]
    pub(super) fn for_test(
        idle_complete: Duration,
        keepalive_refresh: Duration,
        scope: CompanionLiveScope,
    ) -> Self {
        Self {
            enabled: true,
            scope,
            idle_complete,
            keepalive_refresh,
            display_id: None,
            max_edge: None,
            interval_ms: None,
            presenter_device_id: None,
        }
    }
}

pub(super) fn result_indicates_background_or_occluded(data: &Value) -> bool {
    data["window_occluded"] == true
        || data["foreground"] == false
        || data["is_frontmost"] == false
        || data["window_state"] == "minimized"
        || data.pointer("/window/foreground") == Some(&json!(false))
        || data.pointer("/state/foreground") == Some(&json!(false))
        || data.pointer("/binding/display/built_in") == Some(&json!(false))
        || data.pointer("/display/built_in") == Some(&json!(false))
}

fn parse_scope(val: &str) -> Option<CompanionLiveScope> {
    match val.trim().to_ascii_lowercase().as_str() {
        "remote_or_background" | "default" => Some(CompanionLiveScope::RemoteOrBackground),
        "remote_only" | "remote" => Some(CompanionLiveScope::RemoteOnly),
        "all" | "always" => Some(CompanionLiveScope::All),
        _ => None,
    }
}

fn env_truthy(val: &str) -> bool {
    matches!(
        val.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on" | "auto"
    )
}

fn env_falsy(val: &str) -> bool {
    matches!(
        val.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "no" | "off" | "disabled"
    )
}

pub(super) fn is_subsession_env_with(mut get: impl FnMut(&str) -> Option<String>) -> bool {
    if let Some(tid) = get("T3CODE_THREAD_ID") {
        let lower = tid.to_ascii_lowercase();
        if lower.contains("delegated-task") || lower.contains("subagent") {
            return true;
        }
    }
    for key in [
        "CODEX_SUBAGENT",
        "CLAUDE_CODE_SUBAGENT",
        "ANTIGRAVITY_SUBAGENT",
        "RWI_SUBAGENT",
    ] {
        if let Some(val) = get(key)
            && !val.trim().is_empty()
            && !env_falsy(&val)
        {
            return true;
        }
    }
    false
}

pub(super) fn resolve_config_with(
    profile_cfg: Option<&CompanionLiveConfig>,
    mut get: impl FnMut(&str) -> Option<String>,
) -> EffectiveConfig {
    let mut cfg = EffectiveConfig::default();
    if let Some(p) = profile_cfg {
        cfg.enabled = p.enabled;
        cfg.scope = p.scope;
        cfg.idle_complete = Duration::from_millis(p.idle_complete_ms);
        cfg.display_id = p.display_id;
        cfg.max_edge = p.max_edge;
        cfg.interval_ms = p.interval_ms;
        cfg.presenter_device_id = p.presenter_device_id.clone();
    }
    if let Some(override_val) = get("RWI_COMPANION_LIVE") {
        if env_falsy(&override_val) {
            cfg.enabled = false;
            return cfg;
        }
        if let Some(scope) = parse_scope(&override_val) {
            cfg.enabled = true;
            cfg.scope = scope;
        } else if env_truthy(&override_val) {
            cfg.enabled = true;
        }
    }
    if let Some(scope_val) = get("RWI_COMPANION_LIVE_SCOPE")
        && let Some(scope) = parse_scope(&scope_val)
    {
        cfg.scope = scope;
    }
    if cfg.enabled && is_subsession_env_with(&mut get) {
        cfg.enabled = false;
    }
    cfg
}

pub(super) fn counts_as_activity(tool: &str) -> bool {
    !matches!(
        tool,
        crate::gateway::live_ui::PRESENCE_TOOL
            | crate::gateway::live_ui::IMAGE_TOOL
            | "computer.result"
    )
}

pub(super) fn is_window_op(tool: &str) -> bool {
    matches!(
        tool,
        "computer.snapshot"
            | "computer.observe"
            | "computer.capture_visual"
            | "computer.click"
            | "computer.hover"
            | "computer.reveal"
            | "computer.type_text"
            | "computer.set_text"
            | "computer.press_key"
            | "computer.press_hotkey"
            | "computer.drag"
            | "computer.batch"
            | "computer.drag_between"
            | "computer.scroll"
            | "computer.act"
            | "computer.act_checked"
            | "computer.verify"
            | "computer.focus_element"
            | "computer.focus_window"
            | "computer.select_window_local"
            | "computer.move_window"
            | "computer.place_window"
            | "computer.resize_window"
            | "computer.window_state"
            | "computer.bring_to_front"
            | "computer.activate_window"
            | "computer.wait_for"
    )
}

pub(super) fn root_of_target(target: &str) -> String {
    match target.split_once(":window:") {
        Some((root, _)) => root.to_owned(),
        None => target.to_owned(),
    }
}

pub(super) fn extract_device_roots(data: &Value) -> Vec<(Option<&str>, &str)> {
    let mut out = Vec::new();
    if let Some(devices) = data.get("devices").and_then(Value::as_array) {
        for row in devices {
            let Some(dev_id) = row.get("device_id").and_then(Value::as_str) else {
                continue;
            };
            if let Some(targets) = row.pointer("/state/targets").and_then(Value::as_array)
                && let Some(root) = targets
                    .iter()
                    .filter_map(|t| t.get("target").and_then(Value::as_str))
                    .find(|t| !t.contains(":window:"))
            {
                out.push((Some(dev_id), root));
            }
        }
    }
    if let Some(targets) = data.get("targets").and_then(Value::as_array) {
        for row in targets {
            if let Some(root) = row
                .get("target")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty() && !t.contains(":window:"))
            {
                out.push((None, root));
            }
        }
    }
    out
}

pub(super) fn extract_op_target(tool: &str, args: &Value, data: &Value) -> Option<String> {
    if tool == "computer.drag_between" {
        return args
            .pointer("/source/target")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
    }
    for candidate in [
        data.get("target").and_then(Value::as_str),
        args.get("target").and_then(Value::as_str),
    ] {
        if let Some(s) = candidate.filter(|s| !s.is_empty()) {
            return Some(s.to_owned());
        }
    }
    None
}

pub(super) fn push_mru(list: &mut Vec<String>, target: &str) {
    list.retain(|t| t != target);
    list.push(target.to_owned());
    if list.len() > 16 {
        list.remove(0);
    }
}
