//! Zero-token per-step `_meta["codex/toolSurface"]` presentation metadata for RWI MCP tool calls.
//!
//! Tracks target/lease -> `(device_id, pid, display_name, bundle_id)` strictly inside the
//! platform-neutral MCP gateway and emits bounded `_meta["codex/toolSurface"]` entries so
//! Codex/ChatGPT/T3 Code timelines render the operated application's native icon per step
//! without adding pixels or extra keys into model-visible `content`/`structuredContent`.
use super::app_icons::{CachedIconInfo, MAX_LOGO_DATA_URL_LEN, sanitize_bundle_id};
use super::*;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const MAX_TARGETS: usize = 128;
const MAX_PIDS: usize = 256;
const MAX_LEASES: usize = 128;
const MAX_NEGATIVE_ICONS: usize = 128;
const NEGATIVE_ICON_TTL: Duration = Duration::from_secs(30);
const MAX_DISPLAY_NAME_CHARS: usize = 160;
const MAX_PAGE_URL_LEN: usize = 4096;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AppHint {
    device_id: Option<String>,
    pid: Option<u32>,
    display_name: Option<String>,
    bundle_id: Option<String>,
}

impl AppHint {
    fn merge_from(&mut self, newer: &AppHint) {
        if newer.device_id.is_some() {
            self.device_id = newer.device_id.clone();
        }
        if newer.pid.is_some() {
            self.pid = newer.pid;
        }
        if newer.display_name.is_some() {
            self.display_name = newer.display_name.clone();
        }
        if newer.bundle_id.is_some() {
            self.bundle_id = newer.bundle_id.clone();
        }
    }

    fn is_empty(&self) -> bool {
        self.pid.is_none() && self.display_name.is_none() && self.bundle_id.is_none()
    }
}

#[derive(Default)]
pub(super) struct Registry {
    targets: VecDeque<(String, AppHint)>,
    pids: VecDeque<(String, AppHint)>,
    leases: VecDeque<(String, String)>,
    negative_icons: VecDeque<(String, Instant)>,
}

impl Registry {
    fn upsert_target(&mut self, target: &str, hint: &AppHint) {
        if target.is_empty() || hint.is_empty() {
            return;
        }
        let mut merged = if let Some(pos) = self.targets.iter().position(|(k, _)| k == target) {
            self.targets.remove(pos).map(|(_, v)| v).unwrap_or_default()
        } else {
            if self.targets.len() >= MAX_TARGETS {
                self.targets.pop_front();
            }
            AppHint::default()
        };
        merged.merge_from(hint);
        self.targets.push_back((target.to_owned(), merged));
    }

    fn get_target(&mut self, target: &str) -> Option<AppHint> {
        let pos = self.targets.iter().position(|(k, _)| k == target)?;
        let entry = self.targets.remove(pos)?;
        let out = entry.1.clone();
        self.targets.push_back(entry);
        Some(out)
    }

    fn upsert_pid(&mut self, device_id: &str, pid: u32, hint: &AppHint) {
        if device_id.is_empty() || pid == 0 {
            return;
        }
        let key = format!("{device_id}:{pid}");
        let mut merged = if let Some(pos) = self.pids.iter().position(|(k, _)| k == &key) {
            self.pids.remove(pos).map(|(_, v)| v).unwrap_or_default()
        } else {
            if self.pids.len() >= MAX_PIDS {
                self.pids.pop_front();
            }
            AppHint {
                device_id: Some(device_id.to_owned()),
                pid: Some(pid),
                ..Default::default()
            }
        };
        merged.merge_from(hint);
        merged.device_id = Some(device_id.to_owned());
        merged.pid = Some(pid);
        self.pids.push_back((key, merged));
    }

    fn get_pid(&mut self, device_id: &str, pid: u32) -> Option<AppHint> {
        if device_id.is_empty() || pid == 0 {
            return None;
        }
        let key = format!("{device_id}:{pid}");
        let pos = self.pids.iter().position(|(k, _)| k == &key)?;
        let entry = self.pids.remove(pos)?;
        let out = entry.1.clone();
        self.pids.push_back(entry);
        Some(out)
    }

    fn remember_lease(&mut self, lease: &str, target: &str) {
        if lease.is_empty() || target.is_empty() {
            return;
        }
        if let Some(pos) = self.leases.iter().position(|(k, _)| k == lease) {
            self.leases.remove(pos);
        } else if self.leases.len() >= MAX_LEASES {
            self.leases.pop_front();
        }
        self.leases.push_back((lease.to_owned(), target.to_owned()));
    }

    fn target_for_lease(&mut self, lease: &str) -> Option<String> {
        let pos = self.leases.iter().position(|(k, _)| k == lease)?;
        let entry = self.leases.remove(pos)?;
        let target = entry.1.clone();
        self.leases.push_back(entry);
        Some(target)
    }

    fn is_negative_cached(&mut self, key: &str) -> bool {
        let now = Instant::now();
        self.negative_icons.retain(|(_, exp)| *exp > now);
        self.negative_icons.iter().any(|(k, _)| k == key)
    }

    fn mark_negative(&mut self, key: &str) {
        let now = Instant::now();
        self.negative_icons
            .retain(|(k, exp)| *exp > now && k != key);
        if self.negative_icons.len() >= MAX_NEGATIVE_ICONS {
            self.negative_icons.pop_front();
        }
        self.negative_icons
            .push_back((key.to_owned(), now + NEGATIVE_ICON_TTL));
    }

    fn observe(
        &mut self,
        tool: &str,
        device_id: Option<&str>,
        args: &Value,
        result: &DeviceResult,
    ) {
        if tool == "computer.discover"
            && !result.is_error
            && let Some(dev) = device_id
            && let Some(rows) = result.data.get("windows").and_then(Value::as_array)
        {
            for row in rows {
                if let Some(pid) = row
                    .get("pid")
                    .and_then(Value::as_u64)
                    .and_then(|p| u32::try_from(p).ok())
                    && pid > 0
                {
                    let hint = AppHint {
                        device_id: Some(dev.to_owned()),
                        pid: Some(pid),
                        display_name: extract_display_name(row),
                        bundle_id: extract_bundle_id(row),
                    };
                    self.upsert_pid(dev, pid, &hint);
                }
            }
            return;
        }

        let target = extract_target(args, &result.data);
        if let (Some(lease), Some(target_id)) =
            (extract_lease(args, &result.data), target.as_deref())
        {
            self.remember_lease(&lease, target_id);
        }

        let mut hint = extract_hint(device_id, args, &result.data);
        if let (Some(dev), Some(pid)) = (hint.device_id.clone(), hint.pid) {
            if let Some(prior_pid) = self.get_pid(&dev, pid) {
                let mut combined = prior_pid;
                combined.merge_from(&hint);
                hint = combined;
            }
            self.upsert_pid(&dev, pid, &hint);
        }
        if let Some(target_id) = target.as_deref() {
            self.upsert_target(target_id, &hint);
        }
    }

    fn resolve(&mut self, device_id: Option<&str>, args: &Value, result: &DeviceResult) -> AppHint {
        let mut resolved = AppHint::default();
        let target = extract_target(args, &result.data).or_else(|| {
            extract_lease(args, &result.data).and_then(|lease| self.target_for_lease(&lease))
        });
        if let Some(target_id) = target.as_deref()
            && let Some(cached) = self.get_target(target_id)
        {
            resolved.merge_from(&cached);
        }
        let direct = extract_hint(device_id, args, &result.data);
        resolved.merge_from(&direct);
        if let (Some(dev), Some(pid)) = (resolved.device_id.clone(), resolved.pid)
            && let Some(pid_hint) = self.get_pid(&dev, pid)
        {
            let mut combined = pid_hint;
            combined.merge_from(&resolved);
            resolved = combined;
        }
        resolved
    }
}

fn clean_display_name(raw: &str) -> Option<String> {
    let trimmed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = trimmed.strip_suffix(".app").unwrap_or(&trimmed);
    let trimmed = trimmed.strip_suffix(".exe").unwrap_or(trimmed).trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_DISPLAY_NAME_CHARS {
        return None;
    }
    Some(trimmed.to_owned())
}

fn extract_target(args: &Value, data: &Value) -> Option<String> {
    for ptr in ["/target", "/lease/target"] {
        if let Some(s) = data
            .pointer(ptr)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            return Some(s.to_owned());
        }
    }
    args.get("target")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn extract_lease(args: &Value, data: &Value) -> Option<String> {
    for ptr in ["/lease/id", "/lease"] {
        if let Some(s) = data
            .pointer(ptr)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            return Some(s.to_owned());
        }
    }
    args.get("lease")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn extract_pid(args: &Value, data: &Value) -> Option<u32> {
    let data_ptrs = [
        "/selection/bound/pid",
        "/selection/pid",
        "/bound/pid",
        "/selected/pid",
        "/window/pid",
        "/scope/pid",
        "/process/pid",
        "/pid",
    ];
    for ptr in data_ptrs {
        if let Some(pid) = data
            .pointer(ptr)
            .and_then(Value::as_u64)
            .and_then(|p| u32::try_from(p).ok())
            && pid > 0
        {
            return Some(pid);
        }
    }
    for ptr in ["/selection/pid", "/pid"] {
        if let Some(pid) = args
            .pointer(ptr)
            .and_then(Value::as_u64)
            .and_then(|p| u32::try_from(p).ok())
            && pid > 0
        {
            return Some(pid);
        }
    }
    None
}

fn extract_display_name(val: &Value) -> Option<String> {
    for ptr in [
        "/selection/bound/owner_name",
        "/selection/bound/owner",
        "/selection/bound/app",
        "/selection/bound/application",
        "/selection/bound/process_name",
        "/selection/owner_name",
        "/selection/owner",
        "/selection/app",
        "/selection/application",
        "/selection/process_name",
        "/window/owner_name",
        "/window/owner",
        "/window/app",
        "/window/process_name",
        "/owner_name",
        "/owner",
        "/process_name",
        "/application",
        "/app",
        "/app_name",
        "/name",
    ] {
        if let Some(s) = val.pointer(ptr).and_then(Value::as_str)
            && let Some(clean) = clean_display_name(s)
        {
            return Some(clean);
        }
    }
    None
}

fn extract_bundle_id(val: &Value) -> Option<String> {
    for ptr in [
        "/selection/bound/bundle_id",
        "/selection/bundle_id",
        "/window/bundle_id",
        "/process/bundle_id",
        "/bundle_id",
        "/app_id",
    ] {
        if let Some(id) = sanitize_bundle_id(val.pointer(ptr).and_then(Value::as_str)) {
            return Some(id);
        }
    }
    None
}

fn extract_hint(device_id: Option<&str>, args: &Value, data: &Value) -> AppHint {
    AppHint {
        device_id: device_id.filter(|s| !s.is_empty()).map(ToOwned::to_owned),
        pid: extract_pid(args, data),
        display_name: extract_display_name(data).or_else(|| extract_display_name(args)),
        bundle_id: extract_bundle_id(data).or_else(|| extract_bundle_id(args)),
    }
}

fn extract_http_url(args: &Value, data: &Value) -> Option<String> {
    for (root, ptrs) in [
        (
            data,
            [
                "/url",
                "/page/url",
                "/active_page/url",
                "/result/url",
                "/snapshot/url",
            ]
            .as_slice(),
        ),
        (args, ["/url"].as_slice()),
    ] {
        for ptr in ptrs {
            if let Some(raw) = root.pointer(ptr).and_then(Value::as_str) {
                let trimmed = raw.trim();
                if trimmed.len() <= MAX_PAGE_URL_LEN
                    && (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
                {
                    return Some(trimmed.to_owned());
                }
            }
        }
    }
    None
}

fn is_host_level_computer_tool(tool: &str) -> bool {
    matches!(
        tool,
        "computer.targets"
            | "computer.discover"
            | "computer.operation"
            | "computer.cancel"
            | "computer.result"
            | "computer.lifecycle_preflight"
            | "computer.js_reset"
    )
}

fn build_computer_surface(hint: &AppHint, icon: Option<&CachedIconInfo>) -> Option<Value> {
    let bundle_id = hint
        .bundle_id
        .as_deref()
        .or_else(|| icon.and_then(|i| i.bundle_id.as_deref()))
        .and_then(|s| sanitize_bundle_id(Some(s)));
    let display_name = icon
        .map(|i| i.label.as_str())
        .and_then(clean_display_name)
        .or_else(|| hint.display_name.clone());
    let logo = icon
        .and_then(|i| i.logo_data_url.as_deref())
        .filter(|u| u.len() <= MAX_LOGO_DATA_URL_LEN);
    if bundle_id.is_none() && display_name.is_none() && logo.is_none() {
        return None;
    }
    let mut obj = serde_json::Map::new();
    obj.insert("kind".into(), json!("computerUse"));
    if let Some(app_id) = bundle_id {
        obj.insert("app".into(), json!({ "kind": "appId", "appId": app_id }));
    } else if let Some(name) = display_name {
        obj.insert(
            "app".into(),
            json!({ "kind": "displayName", "displayName": name }),
        );
    }
    if let Some(logo) = logo {
        obj.insert("logoUrl".into(), json!(logo));
    }
    Some(Value::Object(obj))
}

pub(super) fn attach(mut reply: CallToolResult, surface: Option<Value>) -> CallToolResult {
    if let Some(surface) = surface {
        let meta = reply.meta.get_or_insert_with(Meta::new);
        meta.0.insert("codex/toolSurface".into(), surface);
    }
    reply
}

impl Gateway {
    pub(super) async fn finish_tool_reply(
        &self,
        tool: &str,
        args: &Value,
        result: DeviceResult,
        text: Option<Value>,
    ) -> CallToolResult {
        let surface = self.resolve_tool_surface(tool, args, &result).await;
        attach(mcp_result_with_text_projection(result, text), surface)
    }

    pub(super) async fn resolve_tool_surface(
        &self,
        tool: &str,
        args: &Value,
        result: &DeviceResult,
    ) -> Option<Value> {
        if matches!(tool, live_ui::PRESENCE_TOOL | live_ui::IMAGE_TOOL) {
            return None;
        }
        if tool.starts_with("browser.") {
            let mut obj = serde_json::Map::new();
            obj.insert("kind".into(), json!("browserUse"));
            obj.insert("browserFamily".into(), json!("Chrome"));
            if let Some(page_url) = extract_http_url(args, &result.data) {
                obj.insert("screenshot".into(), json!({ "pageUrl": page_url }));
            }
            return Some(Value::Object(obj));
        }
        if !tool.starts_with("computer.") {
            return None;
        }
        let dev = self.route_id(tool, args).ok();
        let (hint, should_fetch_icon) = {
            let Ok(mut reg) = self.tool_surface.lock() else {
                return None;
            };
            if !result.is_error {
                reg.observe(tool, dev.as_deref(), args, result);
            }
            if is_host_level_computer_tool(tool) {
                return None;
            }
            let hint = reg.resolve(dev.as_deref(), args, result);
            let neg_key = match (hint.device_id.as_deref(), hint.pid) {
                (Some(d), Some(p)) if p > 0 => Some(format!("{d}:{p}")),
                _ => None,
            };
            // Never dispatch a network RPC on rejected/error tool results; use in-memory cache only.
            let fetch = !result.is_error
                && neg_key
                    .as_deref()
                    .is_some_and(|k| !reg.is_negative_cached(k));
            (hint, fetch)
        };

        let icon = if let (Some(dev_id), Some(pid)) = (hint.device_id.as_deref(), hint.pid)
            && pid > 0
        {
            if let Some(hit) = Self::cached_icon_info(dev_id, pid) {
                Some(hit)
            } else if should_fetch_icon {
                let fetched = self.fetch_icon_info(dev_id, pid).await;
                if let Ok(mut reg) = self.tool_surface.lock() {
                    if let Some(ref ic) = fetched {
                        let enriched = AppHint {
                            device_id: Some(dev_id.to_owned()),
                            pid: Some(pid),
                            display_name: clean_display_name(&ic.label),
                            bundle_id: ic.bundle_id.clone(),
                        };
                        reg.upsert_pid(dev_id, pid, &enriched);
                        if let Some(target_id) = extract_target(args, &result.data) {
                            reg.upsert_target(&target_id, &enriched);
                        }
                    } else {
                        reg.mark_negative(&format!("{dev_id}:{pid}"));
                    }
                }
                fetched
            } else {
                None
            }
        } else {
            None
        };

        build_computer_surface(&hint, icon.as_ref())
    }
}

#[cfg(test)]
#[path = "tool_surface_tests.rs"]
mod tests;
