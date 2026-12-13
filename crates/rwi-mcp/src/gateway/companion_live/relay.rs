//! Cross-device Companion Live relay: headless remote/VM producer -> Operator Host panel.
//! Platform-neutral (zero OS FFI): speaks authenticated rwi-native-link RPCs only.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

const RELAY_POLL_INTERVAL: Duration = Duration::from_millis(200);
// Device ViewGate lease is 4000ms; renew every 1000ms on an independent task so slow frames never expire it.
const RELAY_VIEW_RENEW_INTERVAL: Duration = Duration::from_millis(1000);
const RELAY_RPC_TIMEOUT: Duration = Duration::from_millis(1200);
const LIVE_IMAGE_METHOD: &str = "computer.live_image";

pub(super) struct ActiveRelay {
    pub(super) source_device: String,
    pub(super) source_owner: String,
    pub(super) presenter_device: String,
    pub(super) presenter_owner: String,
    pub(super) view_id: String,
    pub(super) view_seq: Arc<AtomicU64>,
    pub(super) task: tokio::task::JoinHandle<()>,
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Gateway {
    /// Resolve the local Operator Host device that presents Companion Live panels.
    /// Remote/VM endpoints never auto-pop local floating panels inside themselves.
    pub(super) fn companion_presenter_device(&self) -> Option<String> {
        if let Some(explicit) = self.companion_live.config.presenter_device_id.as_deref() {
            return self
                .routes
                .contains_key(explicit)
                .then(|| explicit.to_owned());
        }
        self.routes
            .iter()
            .find(|(_, route)| route.is_local)
            .map(|(id, _)| id.clone())
    }

    pub(super) async fn ensure_companion_root(&self, device_id: &str) -> Option<String> {
        if let Ok(inner) = self.companion_live.inner.lock()
            && let Some(root) = inner
                .devices
                .get(device_id)
                .and_then(|d| d.root_target.clone())
        {
            return Some(root);
        }
        if !self.routes.contains_key(device_id) || *self.shutdown.borrow() {
            return None;
        }
        let inspected = self.inspect_device(device_id).await;
        if inspected.is_error {
            return None;
        }
        let root = inspected.data["targets"]
            .as_array()?
            .iter()
            .filter_map(|t| t.get("target").and_then(Value::as_str))
            .find(|t| !t.is_empty() && !t.contains(":window:"))?
            .to_owned();
        if let Ok(mut inner) = self.companion_live.inner.lock() {
            inner
                .devices
                .entry(device_id.to_owned())
                .or_default()
                .root_target = Some(root.clone());
        }
        Some(root)
    }

    async fn retire_headless_remote_source(&self, relay: &ActiveRelay) {
        self.retire_headless_remote(
            &relay.source_device,
            &relay.source_owner,
            &relay.view_id,
            &relay.view_seq,
        )
        .await;
    }

    async fn retire_headless_remote(
        &self,
        source_device: &str,
        source_owner: &str,
        view_id: &str,
        view_seq: &AtomicU64,
    ) {
        // Hide the headless ViewGate first so `complete` terminates immediately with
        // stop_reason="completed" (never "requested" / user-dismissed) even on older agents.
        let seq = view_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self
            .send_companion_live(
                source_device,
                json!({
                    "action": "view_update",
                    "owner_target": source_owner,
                    "view": {"view_id": view_id, "sequence": seq, "visible": false},
                }),
                RELAY_RPC_TIMEOUT,
            )
            .await;
        let _ = self
            .send_companion_live(
                source_device,
                json!({"action": "complete", "owner_target": source_owner}),
                CONTROL_TIMEOUT,
            )
            .await;
    }

    pub(super) async fn stop_active_remote_relay(
        &self,
        stop_source: bool,
        complete_presenter: bool,
    ) {
        let _guard = self.companion_live.transition_lock.lock().await;
        self.stop_active_remote_relay_locked(stop_source, complete_presenter)
            .await;
    }

    fn take_active_relay(&self, pred: impl FnOnce(&ActiveRelay) -> bool) -> Option<ActiveRelay> {
        let mut inner = self.companion_live.inner.lock().ok()?;
        if !inner.relay.as_ref().is_some_and(pred) {
            return None;
        }
        let relay = inner.relay.take()?;
        if let Some(src) = inner.devices.get_mut(&relay.source_device) {
            src.clear_live();
        }
        Some(relay)
    }

    pub(super) async fn stop_active_remote_relay_locked(
        &self,
        stop_source: bool,
        complete_presenter: bool,
    ) {
        let Some(relay) = self.take_active_relay(|_| true) else {
            return;
        };
        relay.task.abort();
        let stop_fut = async {
            if stop_source {
                self.retire_headless_remote_source(&relay).await;
            }
        };
        let complete_fut = async {
            if complete_presenter {
                let _ = self
                    .send_companion_live(
                        &relay.presenter_device,
                        json!({"action": "complete", "owner_target": relay.presenter_owner}),
                        CONTROL_TIMEOUT,
                    )
                    .await;
            }
        };
        tokio::join!(stop_fut, complete_fut);
    }

    pub(super) async fn companion_sync_remote_locked(
        &self,
        source_device: &str,
        source_owner: &str,
        source_target: &str,
        presenter_device: &str,
    ) {
        // Respect dismissal/suppression/manual state on the Operator Host presenter too.
        {
            let Ok(inner) = self.companion_live.inner.lock() else {
                return;
            };
            if inner.closed {
                return;
            }
            if let Some(pres) = inner.devices.get(presenter_device)
                && (pres.manual_live
                    || pres.user_dismissed
                    || pres
                        .suppressed_until
                        .is_some_and(|until| Instant::now() < until))
            {
                return;
            }
        }
        let Some(presenter_owner) = self.ensure_companion_root(presenter_device).await else {
            return;
        };

        // If a relay was active for a different remote device (or previously exited), tear down & respawn cleanly.
        let (same_relay, view_id, view_seq_ctr, next_seq) = {
            let Ok(mut inner) = self.companion_live.inner.lock() else {
                return;
            };
            if let Some(r) = inner.relay.as_mut()
                && !r.task.is_finished()
                && r.source_device == source_device
                && r.source_owner == source_owner
                && r.presenter_device == presenter_device
            {
                let seq = r.view_seq.fetch_add(1, Ordering::AcqRel) + 1;
                (true, r.view_id.clone(), r.view_seq.clone(), seq)
            } else {
                let vid = uuid::Uuid::new_v4().simple().to_string();
                let ctr = Arc::new(AtomicU64::new(1));
                (false, vid, ctr, 1u64)
            }
        };
        if !same_relay {
            self.stop_active_remote_relay_locked(true, false).await;
        }

        let headless_opts = self.companion_live.config.build_headless_options(&view_id);
        let reply = self
            .send_companion_live(
                source_device,
                json!({
                    "action": "sync",
                    "owner_target": source_owner,
                    "source_target": source_target,
                    "options": headless_opts,
                }),
                RELAY_RPC_TIMEOUT,
            )
            .await;
        if reply.is_error {
            self.record_companion_sync_error(source_device, &reply);
            return;
        }
        let view_reply = self
            .send_companion_live(
                source_device,
                json!({
                    "action": "view_update",
                    "owner_target": source_owner,
                    "view": {
                        "view_id": view_id,
                        "sequence": next_seq,
                        "visible": true,
                    },
                }),
                RELAY_RPC_TIMEOUT,
            )
            .await;
        if view_reply.is_error {
            return;
        }

        let should_retire = {
            let Ok(mut inner) = self.companion_live.inner.lock() else {
                return;
            };
            let blocked = inner.closed
                || inner
                    .devices
                    .get(presenter_device)
                    .is_some_and(|p| p.manual_live || p.user_dismissed)
                || inner
                    .devices
                    .get(source_device)
                    .is_some_and(|s| s.manual_live || s.user_dismissed);
            if blocked {
                true
            } else {
                if let Some(pres) = inner.devices.get_mut(presenter_device) {
                    // Presenter panel now displays the remote device; clear local source cache so
                    // switching back via snapshot/click within keepalive_refresh triggers instant hot-swap.
                    pres.clear_live();
                }
                let dev = inner.devices.entry(source_device.to_owned()).or_default();
                dev.live_active = true;
                dev.current_source = Some(source_target.to_owned());
                dev.last_sync_at = Some(Instant::now());
                dev.suppressed_until = None;

                if !same_relay && tokio::runtime::Handle::try_current().is_ok() {
                    let gw = self.clone();
                    let src_dev = source_device.to_owned();
                    let src_own = source_owner.to_owned();
                    let pres_dev = presenter_device.to_owned();
                    let pres_own = presenter_owner.clone();
                    let vid = view_id.clone();
                    let seq_ctr = view_seq_ctr.clone();
                    let task = tokio::spawn(async move {
                        gw.run_remote_relay_loop(
                            src_dev, src_own, pres_dev, pres_own, vid, seq_ctr,
                        )
                        .await;
                    });
                    if let Some(old) = inner.relay.replace(ActiveRelay {
                        source_device: source_device.to_owned(),
                        source_owner: source_owner.to_owned(),
                        presenter_device: presenter_device.to_owned(),
                        presenter_owner,
                        view_id: view_id.clone(),
                        view_seq: view_seq_ctr.clone(),
                        task,
                    }) {
                        old.task.abort();
                    }
                }
                false
            }
        };
        if should_retire {
            self.retire_headless_remote(source_device, source_owner, &view_id, &view_seq_ctr)
                .await;
        }
    }

    async fn run_remote_relay_loop(
        &self,
        source_device: String,
        source_owner: String,
        presenter_device: String,
        presenter_owner: String,
        view_id: String,
        view_seq: Arc<AtomicU64>,
    ) {
        let mut last_cursor: Option<Value> = None;
        let mut interval = tokio::time::interval(RELAY_POLL_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let renew_gw = self.clone();
        let (r_dev, r_own, r_vid, r_seq) = (
            source_device.clone(),
            source_owner.clone(),
            view_id.clone(),
            view_seq.clone(),
        );
        let _renew_guard = AbortOnDrop(tokio::spawn(async move {
            let mut tick = tokio::time::interval(RELAY_VIEW_RENEW_INTERVAL);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            tick.tick().await;
            while !*renew_gw.shutdown.borrow() {
                tick.tick().await;
                let still_active = renew_gw
                    .companion_live
                    .inner
                    .lock()
                    .ok()
                    .is_some_and(|i| i.relay.as_ref().is_some_and(|r| r.view_id == r_vid));
                if !still_active {
                    break;
                }
                let seq = r_seq.fetch_add(1, Ordering::AcqRel) + 1;
                let args = json!({"action":"view_update","owner_target":r_own,"view":{"view_id":r_vid,"sequence":seq,"visible":true}});
                let _ = renew_gw
                    .send_companion_live(&r_dev, args, RELAY_RPC_TIMEOUT)
                    .await;
            }
        }));

        loop {
            interval.tick().await;
            if *self.shutdown.borrow() {
                break;
            }

            let mut query = json!({"view_id": view_id});
            if let Some(cur) = &last_cursor {
                query["after"] = cur.clone();
            }
            let img = self
                .send_cached_rpc(
                    &source_device,
                    LIVE_IMAGE_METHOD,
                    json!({"target": source_owner, "query": query}),
                    RELAY_RPC_TIMEOUT,
                )
                .await;
            if img.is_error {
                let code = img.data["code"].as_str().unwrap_or_default();
                if matches!(
                    code,
                    "live_image_pending" | "live_image_stale" | "live_image_unavailable"
                ) {
                    last_cursor = None;
                    continue;
                }
                if matches!(
                    code,
                    "live_image_busy"
                        | "live_image_rate_limited"
                        | "context_busy"
                        | "live_control_busy"
                        | "companion_live_timeout"
                ) {
                    continue;
                }
                break;
            }
            if img.data["state"] != "ready" {
                continue;
            }
            let Some(png_b64) = img.images.first().map(|i| i.base64.clone()) else {
                continue;
            };
            let Some(size_arr) = img.data["image_size"].as_array() else {
                continue;
            };
            if size_arr.len() != 2 {
                continue;
            }
            let next_cursor = img.data.get("cursor").cloned();
            let title = img.data["title"].as_str().unwrap_or_default();
            let mut remote_payload = json!({
                "source_device": source_device,
                "title": title,
                "image_size": size_arr,
                "png_base64": png_b64,
            });
            if let Some(icon) = img.data.get("app_icon").and_then(Value::as_object)
                && let (Some(id), Some(b64)) = (
                    icon.get("id").and_then(Value::as_str),
                    icon.get("base64").and_then(Value::as_str),
                )
            {
                remote_payload["app_icon"] = json!({
                    "id": id,
                    "label": icon.get("label").and_then(Value::as_str).unwrap_or_default(),
                    "base64": b64,
                });
            }
            let pres_opts = self.companion_live.config.build_options();
            let pushed = self
                .send_companion_live(
                    &presenter_device,
                    json!({
                        "action": "present_remote",
                        "owner_target": presenter_owner,
                        "remote": remote_payload,
                        "options": pres_opts,
                    }),
                    RELAY_RPC_TIMEOUT,
                )
                .await;
            if pushed.is_error {
                let code = pushed.data["code"].as_str().unwrap_or_default();
                if matches!(
                    code,
                    "companion_live_slot_occupied"
                        | "companion_live_user_dismissed"
                        | "manual_live_active"
                        | "capability_unavailable"
                        | "live_presenter_unavailable"
                ) {
                    self.record_companion_sync_error(&presenter_device, &pushed);
                    self.record_companion_sync_error(&source_device, &pushed);
                    self.retire_headless_remote(&source_device, &source_owner, &view_id, &view_seq)
                        .await;
                    break;
                }
            } else {
                last_cursor = next_cursor;
            }
        }
    }

    pub(super) async fn send_cached_rpc(
        &self,
        device_id: &str,
        tool: &str,
        arguments: Value,
        timeout: Duration,
    ) -> DeviceResult {
        if *self.shutdown.borrow() {
            return DeviceResult::error("host_disconnected", "Host disconnected.");
        }
        let Some(route) = self.routes.get(device_id) else {
            return DeviceResult::error("device_unknown", "Device not paired.");
        };
        let token = match tokio::time::timeout(timeout, route.context.lock()).await {
            Ok(guard) => guard.as_ref().map(|c| c.token.clone()),
            Err(_) => return DeviceResult::error("context_busy", "Context lock timeout."),
        };
        let Some(token) = token else {
            return DeviceResult::error("context_unknown", "No open context.");
        };
        match tokio::time::timeout(
            timeout,
            self.request(
                device_id,
                Some(token),
                Call::Cached {
                    tool: tool.into(),
                    arguments,
                },
            ),
        )
        .await
        {
            Ok(Ok(reply)) => reply.result,
            Ok(Err(e)) => e,
            Err(_) => DeviceResult::error("companion_live_timeout", "Companion Live timed out."),
        }
    }

    pub(super) fn record_companion_sync_error(&self, device_id: &str, reply: &DeviceResult) {
        let Ok(mut inner) = self.companion_live.inner.lock() else {
            return;
        };
        let dev = inner.devices.entry(device_id.to_owned()).or_default();
        match reply.data["code"].as_str() {
            Some("companion_live_slot_occupied") => {
                dev.live_active = false;
                dev.current_source = None;
                dev.suppressed_until = Some(Instant::now() + SLOT_BACKOFF);
            }
            Some("companion_live_user_dismissed") => {
                dev.user_dismissed = true;
                dev.live_active = false;
                dev.current_source = None;
            }
            Some("manual_live_active") => {
                dev.manual_live = true;
                dev.live_active = false;
                dev.current_source = None;
            }
            Some(
                "capability_unavailable"
                | "cached_read_not_supported"
                | "screen_capture_permission_missing"
                | "live_presenter_unavailable",
            ) => {
                dev.live_active = false;
                dev.suppressed_until = Some(Instant::now() + UNSUPPORTED_BACKOFF);
            }
            _ => {}
        }
    }

    pub(super) async fn yield_remote_relay_for_manual_locked(&self, device_id: &str) {
        let Some(relay) = self
            .take_active_relay(|r| r.source_device == device_id || r.presenter_device == device_id)
        else {
            return;
        };
        relay.task.abort();
        let stop_src = self.retire_headless_remote_source(&relay);
        let stop_pres = async {
            if relay.presenter_device == device_id {
                let _ = self
                    .send_companion_live(
                        &relay.presenter_device,
                        json!({"action": "stop", "owner_target": relay.presenter_owner}),
                        CONTROL_TIMEOUT,
                    )
                    .await;
            }
        };
        tokio::join!(stop_src, stop_pres);
    }

    pub(super) async fn intercept_relayed_control(
        &self,
        device_id: &str,
        action: rwi_core::LiveAction,
        action_name: &str,
    ) -> Option<DeviceResult> {
        let relay_info = self.companion_live.inner.lock().ok().and_then(|i| {
            i.relay.as_ref().and_then(|r| {
                (r.source_device == device_id)
                    .then(|| (r.presenter_device.clone(), r.presenter_owner.clone()))
            })
        });
        let (pres_dev, pres_owner) = relay_info?;
        if matches!(
            action,
            rwi_core::LiveAction::Stop
                | rwi_core::LiveAction::Complete
                | rwi_core::LiveAction::Hide
        ) {
            self.stop_active_remote_relay(true, false).await;
        }
        let reply = self
            .send_companion_live(
                &pres_dev,
                json!({"action": action_name, "owner_target": pres_owner}),
                CONTROL_TIMEOUT,
            )
            .await;
        (!reply.is_error && reply.data["ignored"] != true).then_some(reply)
    }
}

#[cfg(all(test, unix))]
#[path = "relay_tests.rs"]
mod relay_tests;
