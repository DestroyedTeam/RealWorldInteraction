//! Task-independent authenticated device RPC. Callers own platform setup.
mod client;
mod server;
use crate::invalid;
pub use client::{Client, DescribeReconnect, TransportFailure, TransportStats};
use rwi_core::device::{PROTOCOL_VERSION, Reply, Request, valid_id};
use rwi_link_trust::{Identity, IdentityPaths, PeerPin};
use serde::{Deserialize, Serialize};
pub use server::{serve, serve_pinned};
use std::{io, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};
use tokio_rustls::{TlsAcceptor, TlsConnector};

pub const REQUEST_CAP: usize = 1024 * 1024;
pub const RESPONSE_CAP: usize = 32 * 1024 * 1024;
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const DESCRIBE_CONNECT_TIMEOUT: Duration = Duration::from_millis(1500);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(90);
/// Only peers that negotiate this token may reuse the framed connection.
const KEEPALIVE_ALPN: &[u8] = b"rcu-device-v2-keepalive-v1";
const SERVER_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const CLIENT_IDLE_TIMEOUT: Duration = Duration::from_secs(15);

pub const DEFAULT_COMPANION_IDLE_COMPLETE_MS: u64 = 120_000;
pub const MIN_COMPANION_IDLE_COMPLETE_MS: u64 = 5_000;
pub const MAX_COMPANION_IDLE_COMPLETE_MS: u64 = 600_000;

fn default_companion_idle_complete_ms() -> u64 {
    DEFAULT_COMPANION_IDLE_COMPLETE_MS
}

/// Default auto-activation scope for Companion Live (`RWI-TICKET-20261213-003`).
/// `RemoteOrBackground` (default) prevents intrusive floating panels over local foreground
/// windows while keeping remote/cross-device and background/occluded operations visible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompanionLiveScope {
    #[default]
    RemoteOrBackground,
    RemoteOnly,
    All,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompanionLiveConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub scope: CompanionLiveScope,
    #[serde(default = "default_companion_idle_complete_ms")]
    pub idle_complete_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_edge: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_ms: Option<u64>,
    /// Optional explicit operator-host device_id that presents Companion Live panels
    /// for remote/VM devices. When omitted, defaults to the local loopback paired device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presenter_device_id: Option<String>,
}
impl Default for CompanionLiveConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            scope: CompanionLiveScope::RemoteOrBackground,
            idle_complete_ms: DEFAULT_COMPANION_IDLE_COMPLETE_MS,
            display_id: None,
            max_edge: None,
            interval_ms: None,
            presenter_device_id: None,
        }
    }
}
impl CompanionLiveConfig {
    pub fn validate(&self) -> io::Result<()> {
        if !(MIN_COMPANION_IDLE_COMPLETE_MS..=MAX_COMPANION_IDLE_COMPLETE_MS)
            .contains(&self.idle_complete_ms)
        {
            return Err(invalid("invalid_companion_live_idle_complete_ms"));
        }
        if self.display_id == Some(0) {
            return Err(invalid("invalid_companion_live_display_id"));
        }
        if self
            .max_edge
            .is_some_and(|edge| !(64..=2048).contains(&edge))
        {
            return Err(invalid("invalid_companion_live_max_edge"));
        }
        if self
            .interval_ms
            .is_some_and(|interval| !(250..=2000).contains(&interval))
        {
            return Err(invalid("invalid_companion_live_interval_ms"));
        }
        if let Some(id) = &self.presenter_device_id
            && !valid_id(id)
        {
            return Err(invalid("invalid_companion_live_presenter_device_id"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairedDevice {
    pub device_id: String,
    pub endpoint: SocketAddr,
    pub identity: IdentityPaths,
    pub agent_pin: PeerPin,
}
/// MCP tool advertisement profile for `rwi-mcp` (`RWI-PROP-20261209-001`).
/// `Full` (default) advertises every tool for 100% backward compatibility.
/// `Compact` advertises the core high-level convenience, binding, inspection,
/// and REPL surface (`<= 40 KiB`) while keeping low-level primitives accessible
/// inside `computer.js` REPL and `Full` mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSurfaceMode {
    #[default]
    Full,
    Compact,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterProfile {
    pub devices: Vec<PairedDevice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub companion_live: Option<CompanionLiveConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_surface: Option<ToolSurfaceMode>,
}
impl AdapterProfile {
    pub fn validate(&self) -> io::Result<()> {
        let mut ids = std::collections::BTreeSet::new();
        if self.devices.len() > 32 {
            return Err(invalid("device_limit"));
        }
        for d in &self.devices {
            if !valid_id(&d.device_id)
                || !ids.insert(&d.device_id)
                || d.endpoint.port() == 0
                || d.endpoint.ip().is_unspecified()
                || d.endpoint.ip().is_multicast()
            {
                return Err(invalid("invalid_or_duplicate_device"));
            }
        }
        if let Some(companion) = &self.companion_live {
            companion.validate()?;
        }
        Ok(())
    }
}
pub async fn write<W: tokio::io::AsyncWrite + Unpin>(
    output: &mut W,
    value: &impl Serialize,
    cap: usize,
) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    if bytes.len() > cap {
        return Err(invalid("device_frame_limit"));
    }
    output.write_all(&bytes).await?;
    output.flush().await
}

/// Reject obsolete/invalid calls before invoking any device handler or native metadata.
fn decode_request(raw: &[u8]) -> io::Result<Result<Request, Reply>> {
    let value: serde_json::Value = serde_json::from_slice(raw)?;
    let parsed = serde_json::from_value::<Request>(value.clone());
    if value["version"] == PROTOCOL_VERSION
        && let Ok(request) = parsed
    {
        return Ok(Ok(request));
    }
    let id = value["id"]
        .as_str()
        .filter(|s| valid_id(s))
        .ok_or_else(|| invalid("invalid_envelope_id"))?;
    let device = value["device"]
        .as_str()
        .filter(|s| valid_id(s))
        .ok_or_else(|| invalid("invalid_envelope_device"))?;
    let code = if value["version"] != PROTOCOL_VERSION {
        "device_protocol_version_unsupported"
    } else {
        "invalid_device_call"
    };
    Ok(Err(Reply {
        version: PROTOCOL_VERSION,
        id: id.into(),
        device: device.into(),
        instance: "protocol-rejected".into(),
        result: rwi_core::device::DeviceResult::error(
            code,
            "No device handler ran. Use device wire v2 selectors and acceptance references; no fallback or replay.",
        ),
    }))
}

#[cfg(test)]
mod contract_tests {
    use super::*;
    #[test]
    fn old_wire_and_bare_labels_fail_without_native_handler() {
        for value in [
            serde_json::json!({"version":1,"id":"id","device":"device","call":{"kind":"invoke","tool":"computer.observe","arguments":{}}}),
            serde_json::json!({"version":2,"id":"id","device":"device","call":{"kind":"cancel","operation_id":"old-label"}}),
        ] {
            let result = decode_request(&serde_json::to_vec(&value).unwrap())
                .unwrap()
                .unwrap_err();
            assert!(result.result.is_error);
            assert_eq!(result.instance, "protocol-rejected");
        }
    }
}
