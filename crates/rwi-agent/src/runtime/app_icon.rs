//! Read-only static application icon thumbnail lookup (`computer.app_icon`).
//! Never captures window pixels, never activates apps, and never creates executions.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};

pub(super) const METHOD: &str = "computer.app_icon";
const MAX_ICON_BYTES: usize = 16 * 1024;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct IconArgs {
    #[serde(default)]
    icon_id: Option<String>,
    #[serde(default)]
    pid: Option<u32>,
    #[serde(default)]
    hwnd: Option<isize>,
}

fn valid_hex_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn lookup_icon(args: &IconArgs) -> Option<(String, String, [u32; 2], Vec<u8>)> {
    #[cfg(target_os = "macos")]
    {
        if let Some(id) = args.icon_id.as_deref()
            && valid_hex_id(id)
            && let Some(ic) = rwi_macos::app_icon::app_icon_by_id(id)
        {
            return Some((
                ic.badge.icon_id.clone(),
                ic.display_name.clone(),
                [ic.badge.width, ic.badge.height],
                ic.png.clone(),
            ));
        }
        if let Some(pid) = args.pid
            && pid > 0
            && let Some(ic) = rwi_macos::app_icon::app_icon_for_pid(pid)
        {
            return Some((
                ic.badge.icon_id.clone(),
                ic.display_name.clone(),
                [ic.badge.width, ic.badge.height],
                ic.png.clone(),
            ));
        }
    }
    #[cfg(windows)]
    {
        if let Some(id) = args.icon_id.as_deref()
            && valid_hex_id(id)
            && let Some(ic) = rwi_windows::app_icon::app_icon_by_id(id)
        {
            return Some((
                ic.badge.icon_id.clone(),
                ic.display_name.clone(),
                [ic.badge.width, ic.badge.height],
                ic.png.clone(),
            ));
        }
        if args.pid.unwrap_or(0) > 0 || args.hwnd.unwrap_or(0) != 0 {
            if let Some(ic) = rwi_windows::app_icon::app_icon_for_window(
                args.hwnd.unwrap_or(0),
                args.pid.unwrap_or(0),
            ) {
                return Some((
                    ic.badge.icon_id.clone(),
                    ic.display_name.clone(),
                    [ic.badge.width, ic.badge.height],
                    ic.png.clone(),
                ));
            }
        }
    }
    let _ = args;
    None
}

impl Runtime {
    pub(super) async fn cached_app_icon(
        &self,
        _peer: &PeerPin,
        policy: &Principal,
        arguments: serde_json::Value,
    ) -> DeviceResult {
        if !policy.observe {
            return DeviceResult::error("permission_denied", "No observation authorization.");
        }
        let args: IconArgs = match serde_json::from_value(arguments) {
            Ok(v) => v,
            Err(_) => {
                return DeviceResult::error(
                    "invalid_arguments",
                    "Supply icon_id (16 hex) or pid/hwnd for read-only app icon lookup.",
                );
            }
        };
        if args.icon_id.as_deref().is_some_and(|id| !valid_hex_id(id)) {
            return DeviceResult::error("invalid_arguments", "icon_id must be 16 hex characters.");
        }
        if args.icon_id.is_none() && args.pid.unwrap_or(0) == 0 && args.hwnd.unwrap_or(0) == 0 {
            return DeviceResult::error(
                "invalid_arguments",
                "Provide icon_id or a positive pid/hwnd.",
            );
        }
        match tokio::task::spawn_blocking(move || lookup_icon(&args)).await {
            Ok(Some((id, label, size, png))) if png.len() <= MAX_ICON_BYTES => {
                DeviceResult::value(json!({
                    "result_kind": "app_icon_thumbnail",
                    "capture_on_read": false,
                    "input_sent": false,
                    "app_icon": {
                        "id": id,
                        "label": label,
                        "uri": format!("rwi://icon/{id}"),
                        "size": size,
                        "mime": "image/png",
                        "bytes": png.len(),
                        "base64": STANDARD.encode(&png),
                    }
                }))
            }
            Ok(_) => DeviceResult::error(
                "app_icon_unavailable",
                "No cached or OS-provided static application icon is available for this target.",
            ),
            Err(_) => DeviceResult::error(
                "app_icon_worker_failed",
                "Static application icon lookup failed.",
            ),
        }
    }
}
