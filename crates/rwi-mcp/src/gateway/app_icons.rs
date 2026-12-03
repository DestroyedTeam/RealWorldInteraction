//! Platform-neutral MCP Resource & LRU cache for small static application icon thumbnails.
//!
//! Serves `rwi://icon/{icon_id}` and `rwi://icon/{device_id}/pid/{pid}` as read-only
//! `image/png` binary blobs (`<= 64x64` px, `<= 16 KiB`). Pixels never enter model JSON text.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::collections::VecDeque;

pub(super) const URI_PREFIX: &str = "rwi://icon/";
const MAX_CACHED_ICONS: usize = 64;
const MAX_PID_INDEX: usize = 256;
const MAX_ICON_PNG_BYTES: usize = 16 * 1024;
const MAX_ICON_EDGE: u32 = 64;
const LOGO_DATA_URL_PREFIX: &str = "data:image/png;base64,";
pub(super) const MAX_LOGO_DATA_URL_LEN: usize = 4096;
const MAX_RAW_LOGO_PNG_BYTES: usize =
    ((MAX_LOGO_DATA_URL_LEN - LOGO_DATA_URL_PREFIX.len()) / 4) * 3;
const ICON_FETCH_TIMEOUT_MS: u64 = 350;
const ICON_RESOURCE_TIMEOUT_MS: u64 = 500;

#[derive(Clone, Debug)]
pub(super) struct CachedIconInfo {
    pub label: String,
    pub bundle_id: Option<String>,
    pub logo_data_url: Option<String>,
}

#[derive(Clone, Debug)]
struct CachedIcon {
    id: String,
    label: String,
    bundle_id: Option<String>,
    size: [u32; 2],
    base64: String,
    logo_data_url: Option<String>,
}

impl CachedIcon {
    fn info(&self) -> CachedIconInfo {
        CachedIconInfo {
            label: self.label.clone(),
            bundle_id: self.bundle_id.clone(),
            logo_data_url: self.logo_data_url.clone(),
        }
    }
}

#[derive(Default)]
pub(super) struct Store {
    blobs: VecDeque<CachedIcon>,
    pid_index: VecDeque<(String, String)>,
}

impl Store {
    fn put_blob(&mut self, item: CachedIcon) {
        if let Some(pos) = self.blobs.iter().position(|e| e.id == item.id) {
            self.blobs.remove(pos);
        } else if self.blobs.len() >= MAX_CACHED_ICONS {
            self.blobs.pop_front();
        }
        self.blobs.push_back(item);
    }

    fn put_for_device_pid(&mut self, key: String, item: CachedIcon) {
        let icon_id = item.id.clone();
        self.put_blob(item);
        if let Some(pos) = self.pid_index.iter().position(|(k, _)| k == &key) {
            self.pid_index.remove(pos);
        } else if self.pid_index.len() >= MAX_PID_INDEX {
            self.pid_index.pop_front();
        }
        self.pid_index.push_back((key, icon_id));
    }

    fn by_id(&mut self, id: &str) -> Option<CachedIcon> {
        let pos = self.blobs.iter().position(|e| e.id == id)?;
        let item = self.blobs.remove(pos)?;
        let out = item.clone();
        self.blobs.push_back(item);
        Some(out)
    }

    fn by_device_pid(&mut self, key: &str) -> Option<CachedIcon> {
        let pos = self.pid_index.iter().position(|(k, _)| k == key)?;
        let entry = self.pid_index.remove(pos)?;
        let icon_id = entry.1.clone();
        self.pid_index.push_back(entry);
        self.by_id(&icon_id)
    }
}

fn valid_hex_id(id: &str) -> bool {
    id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn sanitize_bundle_id(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return None;
    }
    Some(trimmed.to_owned())
}

fn compact_logo_data_url(png: &[u8], b64: &str) -> Option<String> {
    if LOGO_DATA_URL_PREFIX.len() + b64.len() <= MAX_LOGO_DATA_URL_LEN {
        return Some(format!("{LOGO_DATA_URL_PREFIX}{b64}"));
    }
    let compact = rwi_imaging::compact_icon_png(png, MAX_RAW_LOGO_PNG_BYTES)?;
    let encoded = STANDARD.encode(&compact);
    let url = format!("{LOGO_DATA_URL_PREFIX}{encoded}");
    (url.len() <= MAX_LOGO_DATA_URL_LEN).then_some(url)
}

fn validate_and_parse(icon_val: &Value) -> Option<CachedIcon> {
    let id = icon_val.get("id")?.as_str()?;
    if !valid_hex_id(id) {
        return None;
    }
    if icon_val.get("mime").and_then(Value::as_str) != Some("image/png") {
        return None;
    }
    let b64 = icon_val.get("base64")?.as_str()?;
    if b64.len() > MAX_ICON_PNG_BYTES.div_ceil(3) * 4 {
        return None;
    }
    let png = STANDARD.decode(b64).ok()?;
    if png.len() < 24
        || png.len() > MAX_ICON_PNG_BYTES
        || !png.starts_with(b"\x89PNG\r\n\x1a\n")
        || &png[12..16] != b"IHDR"
    {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    if w == 0 || h == 0 || w > MAX_ICON_EDGE || h > MAX_ICON_EDGE {
        return None;
    }
    let label = icon_val
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(48)
        .collect::<String>();
    let bundle_id = sanitize_bundle_id(icon_val.get("bundle_id").and_then(Value::as_str));
    let logo_data_url = compact_logo_data_url(&png, b64);
    Some(CachedIcon {
        id: id.to_owned(),
        label,
        bundle_id,
        size: [w, h],
        base64: b64.to_owned(),
        logo_data_url,
    })
}

/// Validate and cache an optional `app_icon` object returned by `computer.live_image`,
/// returning a sanitized component-only `_meta` object for `live_ui.html`.
pub(super) fn ingest_live_icon(store: Option<&Mutex<Store>>, data: &Value) -> Option<Value> {
    let icon_val = data.get("app_icon")?;
    let item = validate_and_parse(icon_val)?;
    let out = json!({
        "id": item.id,
        "label": item.label,
        "uri": format!("{URI_PREFIX}{}", item.id),
        "size": item.size,
        "mime": "image/png",
        "base64": item.base64,
    });
    if let Some(store) = store
        && let Ok(mut guard) = store.lock()
    {
        guard.put_blob(item);
    }
    Some(out)
}

/// Standard MCP resource templates for cross-harness on-demand app icon thumbnails.
pub(super) fn resource_templates() -> Vec<ResourceTemplate> {
    vec![
        RawResourceTemplate::new("rwi://icon/{device_id}/pid/{pid}", "rwi_app_icon_by_pid")
            .with_title("RWI App Icon Thumbnail (by device & PID)")
            .with_description("Cached 48x48 static OS application icon PNG for an RWI-observed app; read-only, zero screen capture.")
            .with_mime_type("image/png")
            .no_annotation(),
        RawResourceTemplate::new("rwi://icon/{icon_id}", "rwi_app_icon_by_id")
            .with_title("RWI App Icon Thumbnail (by content id)")
            .with_description("Cached 48x48 static OS application icon PNG addressed by 16-hex content id; read-only, zero screen capture.")
            .with_mime_type("image/png")
            .no_annotation(),
    ]
}

/// Add tiny read-only icon URI references (zero pixels) at top level of discovery/selection
/// tool responses without mutating `windows[*]` or `selection` objects (`deny_unknown_fields`).
pub(super) fn annotate_tool_result(tool: &str, device_id: Option<&str>, result: &mut DeviceResult) {
    if result.is_error {
        return;
    }
    let Some(dev) = device_id.filter(|s| !s.is_empty()) else {
        return;
    };
    if !matches!(
        tool,
        "computer.discover"
            | "computer.attach_window"
            | "computer.select_window_local"
            | "computer.bind_window"
    ) {
        return;
    }
    if tool == "computer.discover" {
        let mut by_pid = serde_json::Map::new();
        if let Some(windows) = result.data.get("windows").and_then(Value::as_array) {
            for row in windows {
                if let Some(pid) = row.get("pid").and_then(Value::as_u64)
                    && pid > 0
                {
                    by_pid
                        .entry(pid.to_string())
                        .or_insert_with(|| json!(format!("{URI_PREFIX}{dev}/pid/{pid}")));
                }
            }
        }
        if !by_pid.is_empty()
            && let Some(obj) = result.data.as_object_mut()
        {
            obj.insert("app_icon_uris".into(), Value::Object(by_pid));
        }
        return;
    }
    if !result
        .data
        .get("app_icon_uri")
        .is_some_and(Value::is_string)
    {
        let pid = [
            "/selection/bound/pid",
            "/selection/pid",
            "/bound/pid",
            "/selected/pid",
            "/window/pid",
            "/pid",
        ]
        .into_iter()
        .find_map(|ptr| result.data.pointer(ptr).and_then(Value::as_u64));
        if let Some(pid) = pid
            && pid > 0
            && let Some(obj) = result.data.as_object_mut()
        {
            obj.insert(
                "app_icon_uri".into(),
                json!(format!("{URI_PREFIX}{dev}/pid/{pid}")),
            );
        }
    }
}

enum ParsedIconUri<'a> {
    ById(&'a str),
    ByDevicePid { device_id: &'a str, pid: u32 },
}

fn parse_icon_uri(uri: &str) -> Option<ParsedIconUri<'_>> {
    let rest = uri.strip_prefix(URI_PREFIX)?;
    if valid_hex_id(rest) {
        return Some(ParsedIconUri::ById(rest));
    }
    let (device_id, tail) = rest.split_once("/pid/")?;
    if device_id.is_empty()
        || device_id == "."
        || device_id == ".."
        || device_id.contains("..")
        || device_id.contains('/')
        || !device_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return None;
    }
    let pid: u32 = tail.parse().ok()?;
    (pid > 0).then_some(ParsedIconUri::ByDevicePid { device_id, pid })
}

impl Gateway {
    pub(super) fn cached_icon_info(&self, device_id: &str, pid: u32) -> Option<CachedIconInfo> {
        if device_id.is_empty() || pid == 0 {
            return None;
        }
        let key = format!("{device_id}:{pid}");
        self.app_icons
            .lock()
            .ok()?
            .by_device_pid(&key)
            .map(|c| c.info())
    }

    pub(super) async fn fetch_icon_info(
        &self,
        device_id: &str,
        pid: u32,
    ) -> Option<CachedIconInfo> {
        if let Some(hit) = self.cached_icon_info(device_id, pid) {
            return Some(hit);
        }
        if device_id.is_empty() || pid == 0 || !self.routes.contains_key(device_id) {
            return None;
        }
        let key = format!("{device_id}:{pid}");
        let reply = tokio::time::timeout(
            std::time::Duration::from_millis(ICON_FETCH_TIMEOUT_MS),
            self.request(
                device_id,
                None,
                Call::Cached {
                    tool: "computer.app_icon".into(),
                    arguments: json!({ "pid": pid }),
                },
            ),
        )
        .await
        .ok()?
        .ok()?;
        if reply.result.is_error {
            return None;
        }
        let item = validate_and_parse(&reply.result.data["app_icon"])?;
        let info = item.info();
        if let Ok(mut guard) = self.app_icons.lock() {
            guard.put_for_device_pid(key, item);
        }
        Some(info)
    }

    pub(super) fn annotate_app_icons(&self, tool: &str, args: &Value, result: &mut DeviceResult) {
        let dev = self.route_id(tool, args).ok();
        annotate_tool_result(tool, dev.as_deref(), result);
    }

    pub(super) async fn read_app_icon_resource(
        &self,
        uri: &str,
    ) -> Result<ReadResourceResult, ErrorData> {
        let Some(parsed) = parse_icon_uri(uri) else {
            return Err(ErrorData::invalid_params(
                "Invalid RWI icon URI; expected rwi://icon/<16-hex> or rwi://icon/<device_id>/pid/<pid>",
                None,
            ));
        };
        let timeout = std::time::Duration::from_millis(ICON_RESOURCE_TIMEOUT_MS);
        match parsed {
            ParsedIconUri::ById(id) => {
                if let Ok(mut guard) = self.app_icons.lock()
                    && let Some(hit) = guard.by_id(id)
                {
                    return Ok(ReadResourceResult::new(vec![
                        ResourceContents::blob(hit.base64, uri).with_mime_type("image/png"),
                    ]));
                }
                for device_id in self.routes.keys() {
                    if let Ok(Ok(reply)) = tokio::time::timeout(
                        timeout,
                        self.request(
                            device_id,
                            None,
                            Call::Cached {
                                tool: "computer.app_icon".into(),
                                arguments: json!({ "icon_id": id }),
                            },
                        ),
                    )
                    .await
                        && !reply.result.is_error
                        && let Some(item) = validate_and_parse(&reply.result.data["app_icon"])
                    {
                        let b64 = item.base64.clone();
                        if let Ok(mut guard) = self.app_icons.lock() {
                            guard.put_blob(item);
                        }
                        return Ok(ReadResourceResult::new(vec![
                            ResourceContents::blob(b64, uri).with_mime_type("image/png"),
                        ]));
                    }
                }
                Err(ErrorData::resource_not_found(
                    "Application icon thumbnail not found in cache",
                    None,
                ))
            }
            ParsedIconUri::ByDevicePid { device_id, pid } => {
                let key = format!("{device_id}:{pid}");
                if let Ok(mut guard) = self.app_icons.lock()
                    && let Some(hit) = guard.by_device_pid(&key)
                {
                    return Ok(ReadResourceResult::new(vec![
                        ResourceContents::blob(hit.base64, uri).with_mime_type("image/png"),
                    ]));
                }
                let reply = tokio::time::timeout(
                    timeout,
                    self.request(
                        device_id,
                        None,
                        Call::Cached {
                            tool: "computer.app_icon".into(),
                            arguments: json!({ "pid": pid }),
                        },
                    ),
                )
                .await
                .map_err(|_| {
                    ErrorData::resource_not_found("Timed out fetching RWI application icon", None)
                })?
                .map_err(|_| {
                    ErrorData::resource_not_found("Unknown or unreachable RWI device", None)
                })?;
                if reply.result.is_error {
                    return Err(ErrorData::resource_not_found(
                        "Static application icon unavailable for target PID",
                        None,
                    ));
                }
                let item = validate_and_parse(&reply.result.data["app_icon"]).ok_or_else(|| {
                    ErrorData::internal_error("Invalid app icon thumbnail envelope", None)
                })?;
                let b64 = item.base64.clone();
                if let Ok(mut guard) = self.app_icons.lock() {
                    guard.put_for_device_pid(key, item);
                }
                Ok(ReadResourceResult::new(vec![
                    ResourceContents::blob(b64, uri).with_mime_type("image/png"),
                ]))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_1X1_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGMQMYr6DwACngGgfe0KRgAAAABJRU5ErkJggg==";

    #[test]
    fn parses_icon_uris_and_rejects_malformed_paths() {
        assert!(matches!(
            parse_icon_uri("rwi://icon/0123456789abcdef"),
            Some(ParsedIconUri::ById("0123456789abcdef"))
        ));
        assert!(matches!(
            parse_icon_uri("rwi://icon/mac-host/pid/4242"),
            Some(ParsedIconUri::ByDevicePid {
                device_id: "mac-host",
                pid: 4242
            })
        ));
        for bad in [
            "rwi://icon/nothex",
            "rwi://icon/../pid/1",
            "rwi://icon/mac-host/pid/0",
            "ui://real-world-interaction/live/v9.html",
        ] {
            assert!(parse_icon_uri(bad).is_none(), "must reject {bad}");
        }
    }

    #[test]
    fn ingest_live_icon_and_dual_lru_preserve_pid_mappings_and_handle_reuse() {
        let store = Mutex::new(Store::default());
        let icon_a = validate_and_parse(&json!({
            "id": "aaaaaaaaaaaaaaaa",
            "label": "AppA",
            "mime": "image/png",
            "base64": SAMPLE_1X1_PNG
        }))
        .unwrap();
        let icon_b = validate_and_parse(&json!({
            "id": "bbbbbbbbbbbbbbbb",
            "label": "AppB",
            "mime": "image/png",
            "base64": SAMPLE_1X1_PNG
        }))
        .unwrap();
        {
            let mut g = store.lock().unwrap();
            g.put_blob(icon_a.clone());
            g.put_for_device_pid("mac:123".into(), icon_b);
            g.put_for_device_pid("mac:123".into(), icon_a.clone());
            assert_eq!(g.by_device_pid("mac:123").unwrap().id, "aaaaaaaaaaaaaaaa");
            g.put_for_device_pid("mac:456".into(), icon_a);
            assert_eq!(g.by_device_pid("mac:123").unwrap().id, "aaaaaaaaaaaaaaaa");
            assert_eq!(g.by_device_pid("mac:456").unwrap().id, "aaaaaaaaaaaaaaaa");
        }
        let meta = ingest_live_icon(
            Some(&store),
            &json!({
                "app_icon": {
                    "id": "aaaaaaaaaaaaaaaa",
                    "label": "WorkBuddy",
                    "mime": "image/png",
                    "base64": SAMPLE_1X1_PNG
                }
            }),
        )
        .expect("valid icon ingested");
        assert_eq!(meta["uri"], "rwi://icon/aaaaaaaaaaaaaaaa");
        assert_eq!(meta["size"], json!([1, 1]));
        let mut g = store.lock().unwrap();
        assert_eq!(g.by_id("aaaaaaaaaaaaaaaa").unwrap().label, "WorkBuddy");
        assert_eq!(g.by_device_pid("mac:123").unwrap().label, "WorkBuddy");
        assert_eq!(g.by_device_pid("mac:456").unwrap().label, "WorkBuddy");
    }

    #[test]
    fn annotate_tool_result_adds_tiny_uri_without_pixels_or_row_mutation() {
        let mut res = DeviceResult::value(json!({
            "windows": [{"window": "cgwindow:10", "pid": 888, "title": "WorkBuddy"}]
        }));
        annotate_tool_result("computer.discover", Some("mac-host"), &mut res);
        assert_eq!(
            res.data["app_icon_uris"]["888"],
            "rwi://icon/mac-host/pid/888"
        );
        assert!(res.data["windows"][0].get("app_icon_uri").is_none());
        assert!(res.data["windows"][0].get("base64").is_none());

        let mut attached = DeviceResult::value(json!({
            "target": "mac-host:win:1",
            "selection": {"window": "cgwindow:10", "pid": 888, "relation": "initial"}
        }));
        annotate_tool_result("computer.attach_window", Some("mac-host"), &mut attached);
        assert_eq!(attached.data["app_icon_uri"], "rwi://icon/mac-host/pid/888");
        assert!(attached.data["selection"].get("app_icon_uri").is_none());
    }
}
