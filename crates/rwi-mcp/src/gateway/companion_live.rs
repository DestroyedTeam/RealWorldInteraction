//! Session-scoped automatic Companion Live ("如影随形") controller inside the
//! platform-neutral MCP gateway. Zero OS FFI; never advertised in tools/list.
mod config;
mod relay;
use super::*;
use config::{
    EffectiveConfig, counts_as_activity, extract_op_target, is_window_op, push_mru,
    resolve_config_with, root_of_target,
};
use rwi_native_link::device::CompanionLiveConfig;
use std::time::{Duration, Instant};

pub(super) const AGENT_METHOD: &str = "computer.companion_live";
const SYNC_TIMEOUT: Duration = Duration::from_millis(350);
const CONTROL_TIMEOUT: Duration = Duration::from_millis(2500);
const SLOT_BACKOFF: Duration = Duration::from_secs(30);
const UNSUPPORTED_BACKOFF: Duration = Duration::from_secs(300);

#[derive(Default)]
struct DeviceState {
    root_target: Option<String>,
    active_windows: Vec<String>,
    live_active: bool,
    current_source: Option<String>,
    last_sync_at: Option<Instant>,
    manual_live: bool,
    user_dismissed: bool,
    suppressed_until: Option<Instant>,
    idle_epoch: u64,
    idle_task: Option<tokio::task::JoinHandle<()>>,
}

#[derive(Default)]
struct Inner {
    closed: bool,
    in_flight: usize,
    devices: BTreeMap<String, DeviceState>,
    relay: Option<relay::ActiveRelay>,
}

pub(super) struct Controller {
    config: EffectiveConfig,
    inner: Mutex<Inner>,
}

impl Controller {
    pub(super) fn from_profile(profile_cfg: Option<&CompanionLiveConfig>) -> Self {
        Self {
            config: resolve_config_with(profile_cfg, |k| std::env::var(k).ok()),
            inner: Mutex::new(Inner::default()),
        }
    }

    #[cfg(test)]
    pub(super) fn for_test(idle_complete: Duration, keepalive_refresh: Duration) -> Self {
        Self {
            config: EffectiveConfig {
                enabled: true,
                idle_complete,
                keepalive_refresh,
                display_id: None,
                max_edge: None,
                interval_ms: None,
                presenter_device_id: None,
            },
            inner: Mutex::new(Inner::default()),
        }
    }

    pub(super) fn enabled(&self) -> bool {
        self.config.enabled
    }

    pub(super) fn begin_call(&self, gateway: &Gateway, tool: &str) -> Option<CallGuard> {
        if !self.config.enabled || !counts_as_activity(tool) {
            return None;
        }
        if let Ok(mut inner) = self.inner.lock() {
            if inner.closed {
                return None;
            }
            inner.in_flight += 1;
            for dev in inner.devices.values_mut() {
                dev.idle_epoch = dev.idle_epoch.wrapping_add(1);
                if let Some(handle) = dev.idle_task.take() {
                    handle.abort();
                }
            }
        }
        Some(CallGuard {
            gateway: gateway.clone(),
        })
    }

    pub(super) fn shutdown(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.closed = true;
            if let Some(relay) = inner.relay.take() {
                relay.task.abort();
            }
            for dev in inner.devices.values_mut() {
                dev.idle_epoch = dev.idle_epoch.wrapping_add(1);
                if let Some(handle) = dev.idle_task.take() {
                    handle.abort();
                }
                dev.live_active = false;
                dev.current_source = None;
            }
        }
    }
}

pub(super) struct CallGuard {
    gateway: Gateway,
}

impl Drop for CallGuard {
    fn drop(&mut self) {
        let to_schedule = {
            let Ok(mut inner) = self.gateway.companion_live.inner.lock() else {
                return;
            };
            inner.in_flight = inner.in_flight.saturating_sub(1);
            if inner.closed || inner.in_flight > 0 {
                return;
            }
            let mut list = Vec::new();
            for (device_id, dev) in inner.devices.iter_mut() {
                if dev.live_active && !dev.manual_live && dev.root_target.is_some() {
                    dev.idle_epoch = dev.idle_epoch.wrapping_add(1);
                    if let Some(old) = dev.idle_task.take() {
                        old.abort();
                    }
                    list.push((device_id.clone(), dev.idle_epoch));
                }
            }
            list
        };
        if to_schedule.is_empty() || tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let idle = self.gateway.companion_live.config.idle_complete;
        let Ok(mut inner) = self.gateway.companion_live.inner.lock() else {
            return;
        };
        if inner.closed || inner.in_flight > 0 {
            return;
        }
        for (device_id, epoch) in to_schedule {
            if let Some(dev) = inner.devices.get_mut(&device_id)
                && dev.idle_epoch == epoch
                && dev.live_active
                && !dev.manual_live
            {
                let gw = self.gateway.clone();
                let dev_id = device_id.clone();
                dev.idle_task = Some(tokio::spawn(async move {
                    tokio::time::sleep(idle).await;
                    gw.companion_idle_fire(&dev_id, epoch).await;
                }));
            }
        }
    }
}

impl Gateway {
    pub(super) async fn send_companion_live(
        &self,
        device_id: &str,
        arguments: Value,
        timeout: Duration,
    ) -> DeviceResult {
        self.send_cached_rpc(device_id, AGENT_METHOD, arguments, timeout)
            .await
    }

    async fn companion_idle_fire(&self, device_id: &str, epoch: u64) {
        let owner_target = {
            let Ok(mut inner) = self.companion_live.inner.lock() else {
                return;
            };
            if inner.closed || inner.in_flight > 0 {
                return;
            }
            let Some(dev) = inner.devices.get_mut(device_id) else {
                return;
            };
            if dev.idle_epoch != epoch || !dev.live_active || dev.manual_live {
                return;
            }
            let Some(owner) = dev.root_target.clone() else {
                return;
            };
            dev.live_active = false;
            dev.current_source = None;
            dev.last_sync_at = None;
            dev.idle_task = None;
            owner
        };
        let is_relayed = self
            .companion_live
            .inner
            .lock()
            .ok()
            .and_then(|i| i.relay.as_ref().map(|r| r.source_device == device_id))
            .unwrap_or(false);
        if is_relayed {
            self.stop_active_remote_relay(true, true).await;
        } else {
            let _ = self
                .send_companion_live(
                    device_id,
                    json!({"action": "complete", "owner_target": owner_target}),
                    CONTROL_TIMEOUT,
                )
                .await;
        }
    }

    pub(super) async fn yield_companion_for_manual_live(&self, target: &str) {
        if !self.companion_live.enabled() || target.is_empty() {
            return;
        }
        let Ok(device_id) = self.route_id("computer.live", &json!({"target": target})) else {
            return;
        };
        let stop_owner = {
            let Ok(mut inner) = self.companion_live.inner.lock() else {
                return;
            };
            let dev = inner.devices.entry(device_id.clone()).or_default();
            dev.manual_live = true;
            dev.idle_epoch = dev.idle_epoch.wrapping_add(1);
            if let Some(h) = dev.idle_task.take() {
                h.abort();
            }
            let owner = if dev.live_active {
                dev.root_target.clone()
            } else {
                None
            };
            dev.live_active = false;
            dev.current_source = None;
            dev.last_sync_at = None;
            owner
        };
        let is_relayed = self
            .companion_live
            .inner
            .lock()
            .ok()
            .and_then(|i| {
                i.relay
                    .as_ref()
                    .map(|r| r.source_device == device_id || r.presenter_device == device_id)
            })
            .unwrap_or(false);
        if is_relayed {
            self.stop_active_remote_relay(true, false).await;
        }
        if let Some(owner_target) = stop_owner {
            let _ = self
                .send_companion_live(
                    &device_id,
                    json!({"action": "stop", "owner_target": owner_target}),
                    CONTROL_TIMEOUT,
                )
                .await;
        }
    }

    pub(super) async fn intercept_companion_live_control(
        &self,
        target: &str,
        action: rwi_core::LiveAction,
    ) -> Option<DeviceResult> {
        if !self.companion_live.enabled() || target.is_empty() {
            return None;
        }
        let Ok(device_id) = self.route_id("computer.live", &json!({"target": target})) else {
            return None;
        };
        let owner_to_forward = {
            let Ok(mut inner) = self.companion_live.inner.lock() else {
                return None;
            };
            let dev = inner.devices.entry(device_id.clone()).or_default();
            if dev.manual_live {
                if matches!(
                    action,
                    rwi_core::LiveAction::Stop | rwi_core::LiveAction::Complete
                ) {
                    dev.manual_live = false;
                    if action == rwi_core::LiveAction::Stop {
                        dev.user_dismissed = true;
                    }
                }
                return None;
            }
            if !dev.live_active && !dev.user_dismissed {
                return None;
            }
            let owner = dev.root_target.clone()?;
            match action {
                rwi_core::LiveAction::Stop => {
                    dev.user_dismissed = true;
                    dev.live_active = false;
                    dev.current_source = None;
                    dev.last_sync_at = None;
                    dev.idle_epoch = dev.idle_epoch.wrapping_add(1);
                    if let Some(h) = dev.idle_task.take() {
                        h.abort();
                    }
                }
                rwi_core::LiveAction::Hide => {
                    dev.user_dismissed = true;
                    dev.idle_epoch = dev.idle_epoch.wrapping_add(1);
                    if let Some(h) = dev.idle_task.take() {
                        h.abort();
                    }
                }
                rwi_core::LiveAction::Complete => {
                    dev.live_active = false;
                    dev.current_source = None;
                    dev.last_sync_at = None;
                    dev.idle_epoch = dev.idle_epoch.wrapping_add(1);
                    if let Some(h) = dev.idle_task.take() {
                        h.abort();
                    }
                }
                rwi_core::LiveAction::Resume => dev.user_dismissed = false,
                rwi_core::LiveAction::Pause | rwi_core::LiveAction::Status => {}
                rwi_core::LiveAction::Start => return None,
            }
            owner
        };
        let action_name = match action {
            rwi_core::LiveAction::Complete => "complete",
            rwi_core::LiveAction::Stop => "stop",
            rwi_core::LiveAction::Hide => "hide",
            rwi_core::LiveAction::Pause => "pause",
            rwi_core::LiveAction::Resume => "resume",
            rwi_core::LiveAction::Status => "status",
            rwi_core::LiveAction::Start => return None,
        };
        if let Some(relayed) = self
            .intercept_relayed_control(&device_id, action, action_name)
            .await
        {
            return Some(relayed);
        }
        let reply = self
            .send_companion_live(
                &device_id,
                json!({"action": action_name, "owner_target": owner_to_forward}),
                CONTROL_TIMEOUT,
            )
            .await;
        (!reply.is_error && reply.data["ignored"] != true).then_some(reply)
    }

    pub(super) async fn companion_live_after_tool(
        &self,
        tool: &str,
        args: &Value,
        result: &DeviceResult,
    ) {
        if !self.companion_live.enabled() || result.is_error {
            return;
        }
        if tool == "computer.targets" {
            self.record_companion_roots(&result.data);
            return;
        }
        if !tool.starts_with("computer.") {
            return;
        }
        let Ok(device_id) = self.route_id(tool, args) else {
            return;
        };
        if tool == "computer.detach_window" && result.data["detached"] == true {
            if let Some(detached) = args.get("target").and_then(Value::as_str) {
                self.companion_on_detach(&device_id, detached).await;
            }
            return;
        }
        let sync_request = if tool == "computer.attach_window" && result.data["attached"] == true {
            let new_target = result.data["target"].as_str().filter(|s| !s.is_empty());
            let parent = result.data["parent_target"]
                .as_str()
                .or_else(|| args.get("target").and_then(Value::as_str))
                .filter(|s| !s.is_empty());
            match (parent, new_target) {
                (Some(owner), Some(src)) => Some((owner.to_owned(), src.to_owned(), true)),
                _ => None,
            }
        } else if tool == "computer.bind_window" {
            args.get("target")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(|t| (root_of_target(t), t.to_owned(), true))
        } else if is_window_op(tool) {
            extract_op_target(tool, args, &result.data).map(|t| (root_of_target(&t), t, false))
        } else {
            None
        };
        let Some((owner_target, source_target, force_sync)) = sync_request else {
            return;
        };
        let should_sync = {
            let Ok(mut inner) = self.companion_live.inner.lock() else {
                return;
            };
            if inner.closed {
                return;
            }
            let dev = inner.devices.entry(device_id.clone()).or_default();
            dev.root_target = Some(owner_target.clone());
            push_mru(&mut dev.active_windows, &source_target);
            if dev.manual_live
                || dev.user_dismissed
                || dev
                    .suppressed_until
                    .is_some_and(|until| Instant::now() < until)
            {
                false
            } else {
                let refresh_due = dev
                    .last_sync_at
                    .is_none_or(|t| t.elapsed() >= self.companion_live.config.keepalive_refresh);
                force_sync
                    || !dev.live_active
                    || dev.current_source.as_deref() != Some(source_target.as_str())
                    || refresh_due
            }
        };
        if should_sync {
            self.companion_sync_now(&device_id, &owner_target, &source_target)
                .await;
        }
    }

    fn record_companion_roots(&self, data: &Value) {
        let Ok(mut inner) = self.companion_live.inner.lock() else {
            return;
        };
        let mut record_root = |dev_id: &str, root: &str| {
            let dev = inner.devices.entry(dev_id.to_owned()).or_default();
            if dev.root_target.as_deref() != Some(root) {
                dev.root_target = Some(root.to_owned());
                dev.active_windows.clear();
                dev.live_active = false;
                dev.current_source = None;
                dev.last_sync_at = None;
            }
        };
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
                    record_root(dev_id, root);
                }
            }
        }
        // Projected computer.targets places root targets at top-level `targets`.
        if let Some(targets) = data.get("targets").and_then(Value::as_array) {
            for row in targets {
                if let Some(root) = row
                    .get("target")
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty() && !t.contains(":window:"))
                    && let Ok(dev_id) = self.route_id("computer.discover", &json!({"target": root}))
                {
                    record_root(&dev_id, root);
                }
            }
        }
    }

    async fn companion_on_detach(&self, device_id: &str, detached: &str) {
        enum Action {
            None,
            Complete { owner: String },
            Follow { owner: String, next: String },
        }
        let action = {
            let Ok(mut inner) = self.companion_live.inner.lock() else {
                return;
            };
            let Some(dev) = inner.devices.get_mut(device_id) else {
                return;
            };
            dev.active_windows.retain(|t| t != detached);
            if !dev.live_active || dev.manual_live {
                Action::None
            } else if let Some(owner) = dev.root_target.clone() {
                if dev.active_windows.is_empty() {
                    dev.live_active = false;
                    dev.current_source = None;
                    dev.last_sync_at = None;
                    dev.idle_epoch = dev.idle_epoch.wrapping_add(1);
                    if let Some(h) = dev.idle_task.take() {
                        h.abort();
                    }
                    Action::Complete { owner }
                } else if dev.current_source.as_deref() == Some(detached) {
                    dev.active_windows
                        .last()
                        .cloned()
                        .map_or(Action::None, |next| Action::Follow { owner, next })
                } else {
                    Action::None
                }
            } else {
                Action::None
            }
        };
        match action {
            Action::None => {}
            Action::Complete { owner } => {
                let gw = self.clone();
                let dev_id = device_id.to_owned();
                let is_relayed = self
                    .companion_live
                    .inner
                    .lock()
                    .ok()
                    .and_then(|i| i.relay.as_ref().map(|r| r.source_device == dev_id))
                    .unwrap_or(false);
                tokio::spawn(async move {
                    if is_relayed {
                        gw.stop_active_remote_relay(true, true).await;
                    } else {
                        let _ = gw
                            .send_companion_live(
                                &dev_id,
                                json!({"action": "complete", "owner_target": owner}),
                                CONTROL_TIMEOUT,
                            )
                            .await;
                    }
                });
            }
            Action::Follow { owner, next } => {
                self.companion_sync_now(device_id, &owner, &next).await;
            }
        }
    }

    async fn companion_sync_now(&self, device_id: &str, owner_target: &str, source_target: &str) {
        let Some(presenter_id) = self.companion_presenter_device() else {
            return;
        };
        if presenter_id != device_id {
            self.companion_sync_remote(device_id, owner_target, source_target, &presenter_id)
                .await;
            return;
        }
        // Switching back to the Operator Host device itself stops any remote relay first.
        self.stop_active_remote_relay(true, false).await;
        let options = self.companion_live.config.build_options();
        let reply = self
            .send_companion_live(
                device_id,
                json!({
                    "action": "sync",
                    "owner_target": owner_target,
                    "source_target": source_target,
                    "options": options,
                }),
                SYNC_TIMEOUT,
            )
            .await;
        if !reply.is_error {
            if let Ok(mut inner) = self.companion_live.inner.lock() {
                let dev = inner.devices.entry(device_id.to_owned()).or_default();
                dev.live_active = true;
                dev.current_source = Some(source_target.to_owned());
                dev.last_sync_at = Some(Instant::now());
                dev.suppressed_until = None;
            }
            return;
        }
        self.record_companion_sync_error(device_id, &reply);
    }
}

#[cfg(all(test, unix))]
#[path = "companion_live_tests.rs"]
mod tests;
