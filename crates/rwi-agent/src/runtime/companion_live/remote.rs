//! Bounded validation/decoding for operator-host remote Companion Live frames.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rwi_core::{LiveOptions, RemoteCompanionFrame, fault, live_image::MAX_LIVE_IMAGE_BYTES};
use serde_json::json;

const MAX_REMOTE_ICON_BYTES: usize = 16_384;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RemoteAppIconArgs {
    pub(super) id: String,
    #[serde(default)]
    pub(super) label: String,
    pub(super) base64: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RemoteFrameArgs {
    pub(super) source_device: String,
    #[serde(default)]
    pub(super) title: String,
    pub(super) image_size: [u32; 2],
    pub(super) png_base64: String,
    #[serde(default)]
    pub(super) app_icon: Option<RemoteAppIconArgs>,
}

pub(super) fn decode_remote_frame(
    remote: RemoteFrameArgs,
    options: Option<LiveOptions>,
) -> rwi_core::Result<RemoteCompanionFrame> {
    let device = remote.source_device.trim();
    if device.is_empty() || device.chars().count() > 64 || device.chars().any(char::is_control) {
        return Err(fault(
            "invalid_arguments",
            "Remote companion frame requires a valid source_device.",
        ));
    }
    let [w, h] = remote.image_size;
    if w == 0 || h == 0 || w > 2048 || h > 2048 {
        return Err(fault(
            "live_image_bounds",
            "Remote companion frame dimensions must be 1..=2048.",
        ));
    }
    let png = STANDARD.decode(&remote.png_base64).map_err(|_| {
        fault(
            "live_image_bounds",
            "Remote companion frame PNG base64 is invalid.",
        )
    })?;
    if png.len() < 24
        || png.len() > MAX_LIVE_IMAGE_BYTES
        || !png.starts_with(b"\x89PNG\r\n\x1a\n")
        || &png[12..16] != b"IHDR"
        || u32::from_be_bytes(png[16..20].try_into().unwrap()) != w
        || u32::from_be_bytes(png[20..24].try_into().unwrap()) != h
    {
        return Err(fault(
            "live_image_bounds",
            "Remote companion PNG header or byte size is out of bounds.",
        ));
    }
    let (app_icon_id, app_icon_label, app_icon_png) = if let Some(icon) = remote.app_icon {
        let decoded = STANDARD.decode(&icon.base64).ok().filter(|bytes| {
            bytes.len() >= 24
                && bytes.len() <= MAX_REMOTE_ICON_BYTES
                && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        });
        if let Some(bytes) = decoded
            && !icon.id.is_empty()
            && icon.id.len() <= 64
        {
            (
                Some(icon.id),
                Some(icon.label.chars().take(64).collect()),
                Some(bytes),
            )
        } else {
            (None, None, None)
        }
    } else {
        (None, None, None)
    };
    let mut opts = match options {
        Some(opts) => opts,
        None => {
            serde_json::from_value::<LiveOptions>(json!({"companion": true})).map_err(|_| {
                fault(
                    "invalid_live_options",
                    "Companion Live defaults unavailable.",
                )
            })?
        }
    };
    opts.companion = true;
    opts.host_image_only = false;
    opts.host_view_id = None;
    opts.validate()?;
    let title = remote
        .title
        .chars()
        .filter(|c| !c.is_control())
        .take(96)
        .collect::<String>();
    Ok(RemoteCompanionFrame {
        source_device: device.to_owned(),
        title,
        image_size: [w, h],
        png,
        app_icon_id,
        app_icon_label,
        app_icon_png,
        options: opts,
    })
}
