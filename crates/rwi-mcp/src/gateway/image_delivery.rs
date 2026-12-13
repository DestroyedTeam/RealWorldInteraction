//! Host-side image delivery controls (`include_image` and atomic `save_path`)
//! for `computer.snapshot` and `computer.image` (`RWI-PROP-20261213-007`,
//! `RWI-TICKET-20261213-030`).
//!
//! Strictly stays inside the platform-neutral Host MCP adapter: `rwi-agent`
//! never receives `save_path` or `include_image` and never touches Host paths.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rwi_core::device::DeviceResult;
use serde_json::{Map, Value, json};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::{Component, Path, PathBuf},
};

#[path = "image_delivery/format_check.rs"]
mod format_check;

const MAX_SAVE_PATH_BYTES: usize = 4096;

#[derive(Clone, Debug)]
pub(in crate::gateway) struct ImageDeliveryRequest {
    pub(in crate::gateway) include_image: bool,
    save_path: Option<ValidatedSavePath>,
}

#[derive(Clone, Debug)]
struct ValidatedSavePath {
    canon_parent: PathBuf,
    final_path: PathBuf,
}

#[derive(Debug)]
struct SavedImage {
    path: String,
    bytes: usize,
    sha256: String,
    mime: String,
    width: u32,
    height: u32,
}

struct TempFileGuard {
    path: PathBuf,
    active: bool,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }
    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl ImageDeliveryRequest {
    /// Validate `include_image` (default `true`) and optional `save_path` before
    /// any device RPC runs.
    pub(in crate::gateway) fn from_fields(
        include_image: Option<bool>,
        save_path: Option<&str>,
    ) -> Result<Self, DeviceResult> {
        let save_path = save_path.map(ValidatedSavePath::prepare).transpose()?;
        Ok(Self {
            include_image: include_image.unwrap_or(true),
            save_path,
        })
    }

    /// Extract and strip Host-only `include_image` / `save_path` from
    /// `computer.image` tool arguments so `rwi-agent` never sees them.
    pub(in crate::gateway) fn take_for_image(
        arguments: &mut Option<Map<String, Value>>,
    ) -> Result<Self, DeviceResult> {
        let Some(map) = arguments.as_mut() else {
            return Ok(Self {
                include_image: true,
                save_path: None,
            });
        };
        let include_image = match map.remove("include_image") {
            None => None,
            Some(Value::Bool(v)) => Some(v),
            Some(_) => {
                return Err(DeviceResult::error(
                    "invalid_arguments",
                    "include_image must be a boolean.",
                ));
            }
        };
        let save_path = match map.remove("save_path") {
            None => None,
            Some(Value::String(s)) => Some(s),
            Some(_) => {
                return Err(DeviceResult::error(
                    "invalid_arguments",
                    "save_path must be an absolute Host file path string.",
                ));
            }
        };
        Self::from_fields(include_image, save_path.as_deref())
    }

    pub(in crate::gateway) fn has_save_path(&self) -> bool {
        self.save_path.is_some()
    }

    /// True when `computer.snapshot` can skip remote `computer.image` preview
    /// encoding altogether (`include_image == false` and no `save_path`).
    pub(in crate::gateway) fn skip_preview_image(&self) -> bool {
        !self.include_image && self.save_path.is_none()
    }

    /// Apply optional atomic disk save and optional inline-image omission to a
    /// completed `computer.snapshot` or `computer.image` result.
    pub(in crate::gateway) fn apply(&self, result: &mut DeviceResult) {
        if result.is_error {
            return;
        }
        if let Some(target) = &self.save_path {
            let Some(image) = result.images.first() else {
                *result = DeviceResult::error(
                    "no_image_available",
                    "No visual image was produced; save_path was not written.",
                );
                return;
            };
            match target.write_atomic(&image.base64, &image.mime) {
                Ok(saved) => {
                    result.data["saved_image"] = saved.to_json();
                }
                Err(error) => {
                    *result = error;
                    return;
                }
            }
        }
        if !self.include_image {
            result.images.clear();
            result.data["image_included"] = json!(false);
        }
    }

    /// Apply optional atomic disk save and inline-image omission to a degraded
    /// AX (`visual_only`) snapshot whose outer `is_error` stays `true`,
    /// preserving original `observation_error`/`visual_read`/`operation`
    /// diagnostics and attaching `save_error` if saving fails (`AUDIT-20261213-029` P2-1).
    pub(in crate::gateway) fn apply_degraded(&self, result: &mut DeviceResult) {
        if let Some(target) = &self.save_path {
            match result.images.first() {
                None => {
                    result.data["save_error"] = json!({
                        "code": "no_image_available",
                        "message": "No visual image was produced for this degraded observation; save_path was not written."
                    });
                }
                Some(image) => match target.write_atomic(&image.base64, &image.mime) {
                    Ok(saved) => {
                        result.data["saved_image"] = saved.to_json();
                    }
                    Err(error) => {
                        result.data["save_error"] = error.data;
                    }
                },
            }
        }
        if !self.include_image {
            result.images.clear();
            result.data["image_included"] = json!(false);
        }
    }
}

impl SavedImage {
    fn to_json(&self) -> Value {
        json!({
            "path": self.path,
            "bytes": self.bytes,
            "sha256": self.sha256,
            "mime": self.mime,
            "width": self.width,
            "height": self.height,
        })
    }
}

/// Inject Host-side `include_image` and `save_path` into `computer.image`'s
/// advertised JSON schema without altering `rwi-core::device::ImageArgs`.
pub(in crate::gateway) fn advertise_image_schema(schema: &mut Value) {
    let Some(properties) = schema
        .as_object_mut()
        .and_then(|obj| obj.get_mut("properties"))
        .and_then(Value::as_object_mut)
    else {
        return;
    };
    properties.insert(
        "include_image".into(),
        json!({
            "type": "boolean",
            "default": true,
            "description": "Include inline image (default true); false omits base64."
        }),
    );
    properties.insert(
        "save_path".into(),
        json!({
            "type": "string",
            "description": "Absolute Host path for atomic image save (.tmp+rename)."
        }),
    );
}

impl ValidatedSavePath {
    fn prepare(raw: &str) -> Result<Self, DeviceResult> {
        if raw.trim().is_empty()
            || raw.len() > MAX_SAVE_PATH_BYTES
            || raw.bytes().any(|b| b < 0x20 || b == 0x7f)
        {
            return Err(DeviceResult::error(
                "invalid_save_path",
                "save_path must be a nonempty UTF-8 path (<=4096 bytes) without control characters.",
            ));
        }
        if is_unc_or_device_path(raw) {
            return Err(DeviceResult::error(
                "save_path_rejected",
                "UNC network, device, or namespace paths are forbidden for save_path.",
            ));
        }
        if has_directory_suffix(raw) {
            return Err(DeviceResult::error(
                "invalid_save_path",
                "save_path must name a file, not end with a directory separator or '.' segment.",
            ));
        }
        let path = Path::new(raw);
        if !path.is_absolute() {
            return Err(DeviceResult::error(
                "invalid_save_path",
                "save_path must be an absolute Host file path.",
            ));
        }
        if path
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(DeviceResult::error(
                "invalid_save_path",
                "save_path must not contain parent-directory ('..') traversal.",
            ));
        }
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            return Err(DeviceResult::error(
                "invalid_save_path",
                "save_path must end with a valid UTF-8 file name.",
            ));
        };
        if file_name.is_empty() || matches!(file_name, "." | "..") {
            return Err(DeviceResult::error(
                "invalid_save_path",
                "save_path must end with a regular file name.",
            ));
        }
        if is_windows_reserved_or_ads_name(file_name) {
            return Err(DeviceResult::error(
                "save_path_rejected",
                "Reserved device filenames, NTFS streams, or trailing dot/space names are forbidden for save_path.",
            ));
        }
        let Some(parent) = path.parent() else {
            return Err(DeviceResult::error(
                "invalid_save_path",
                "save_path must have an existing parent directory.",
            ));
        };
        if let Some(reason) = sensitive_path_reason(path) {
            return Err(DeviceResult::error("save_path_rejected", reason));
        }
        let canon_parent = fs::canonicalize(parent).map_err(|e| {
            DeviceResult::error(
                "invalid_save_path",
                &format!("save_path parent directory is unavailable: {e}"),
            )
        })?;
        if is_canonical_unc_path(&canon_parent) {
            return Err(DeviceResult::error(
                "save_path_rejected",
                "Canonicalized save_path parent resolves to a UNC network path; forbidden for save_path.",
            ));
        }
        let parent_meta = fs::metadata(&canon_parent).map_err(|e| {
            DeviceResult::error(
                "invalid_save_path",
                &format!("Cannot inspect save_path parent directory: {e}"),
            )
        })?;
        if !parent_meta.is_dir() {
            return Err(DeviceResult::error(
                "invalid_save_path",
                "save_path parent must be a directory.",
            ));
        }
        if parent_meta.permissions().readonly() {
            return Err(DeviceResult::error(
                "save_path_rejected",
                "save_path parent directory is read-only.",
            ));
        }
        let final_path = canon_parent.join(file_name);
        if let Some(reason) = sensitive_path_reason(&final_path) {
            return Err(DeviceResult::error("save_path_rejected", reason));
        }
        check_target_entry(&final_path)?;
        Ok(Self {
            canon_parent,
            final_path,
        })
    }

    fn write_atomic(&self, base64_data: &str, mime: &str) -> Result<SavedImage, DeviceResult> {
        let bytes = STANDARD.decode(base64_data).map_err(|_| {
            DeviceResult::error(
                "image_save_failed",
                "Encoded image payload is not valid base64; save_path was not written.",
            )
        })?;
        if bytes.is_empty() {
            return Err(DeviceResult::error(
                "image_save_failed",
                "Encoded image payload is empty; save_path was not written.",
            ));
        }
        let (width, height) = format_check::verify_image_dimensions(&bytes, mime)?;
        check_target_entry(&self.final_path)?;

        let tmp_name = format!(
            ".rwi-img-{}-{}.tmp",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        );
        let tmp_path = self.canon_parent.join(tmp_name);
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp_path).map_err(|e| {
            DeviceResult::error(
                "image_save_failed",
                &format!("Cannot create staging file in save_path parent: {e}"),
            )
        })?;
        let mut guard = TempFileGuard::new(tmp_path.clone());
        if let Err(e) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            return Err(DeviceResult::error(
                "image_save_failed",
                &format!("Failed writing or syncing staging image file: {e}"),
            ));
        }
        drop(file);
        check_target_entry(&self.final_path)?;
        fs::rename(&tmp_path, &self.final_path).map_err(|e| {
            DeviceResult::error(
                "image_save_failed",
                &format!("Failed atomic rename into save_path: {e}"),
            )
        })?;
        guard.disarm();

        Ok(SavedImage {
            path: format_saved_path(&self.final_path),
            bytes: bytes.len(),
            sha256: rwi_core::digest(&bytes),
            mime: mime.to_owned(),
            width,
            height,
        })
    }
}

fn check_target_entry(target: &Path) -> Result<(), DeviceResult> {
    match fs::symlink_metadata(target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(DeviceResult::error(
                    "save_path_symlink_rejected",
                    "Refusing to overwrite a symlink target at save_path.",
                ));
            }
            if !meta.file_type().is_file() {
                return Err(DeviceResult::error(
                    "save_path_not_regular_file",
                    "save_path targets an existing directory or special file.",
                ));
            }
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(DeviceResult::error(
            "invalid_save_path",
            &format!("Cannot inspect save_path target: {e}"),
        )),
    }
}

pub(super) fn format_saved_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if rest
            .get(0..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(r"UNC\"))
        {
            return format!(r"\\{}", &rest[4..]);
        }
        return rest.to_owned();
    }
    text.into_owned()
}

pub(super) fn is_canonical_unc_path(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/");
    if let Some(rest) = text.strip_prefix("//?/") {
        let lower = rest.to_ascii_lowercase();
        return lower == "unc" || lower.starts_with("unc/");
    }
    text.starts_with("//")
}

fn is_unc_or_device_path(raw: &str) -> bool {
    raw.starts_with(r"\\") || raw.starts_with("//")
}

fn has_directory_suffix(raw: &str) -> bool {
    raw.ends_with('/')
        || raw.ends_with('\\')
        || raw.ends_with("/.")
        || raw.ends_with(r"\.")
        || raw.ends_with("/..")
        || raw.ends_with(r"\..")
}

fn is_windows_reserved_or_ads_name(file_name: &str) -> bool {
    if file_name.contains(':') || file_name.ends_with('.') || file_name.ends_with(' ') {
        return true;
    }
    let stem = file_name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.']);
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn normalize_for_prefix_match(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let stripped = raw.strip_prefix("//?/").unwrap_or(&raw);
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        stripped.to_ascii_lowercase()
    } else {
        stripped.to_owned()
    }
}

fn path_matches_prefix(normalized_path: &str, normalized_prefix: &str) -> bool {
    let prefix = normalized_prefix.trim_end_matches('/');
    normalized_path == prefix
        || normalized_path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

pub(super) fn sensitive_path_reason_with_home(
    path: &Path,
    homes: &[PathBuf],
) -> Option<&'static str> {
    let normalized = normalize_for_prefix_match(path);
    const SYSTEM_ROOTS: &[&str] = &[
        "/System",
        "/usr",
        "/bin",
        "/sbin",
        "/etc",
        "/private/etc",
        "/var/db",
        "/private/var/db",
        "/Library",
        "/dev",
        "/proc",
        "/sys",
        "/boot",
        "/root",
        "C:/Windows",
        "C:/Program Files",
        "C:/Program Files (x86)",
        "C:/ProgramData",
    ];
    for root in SYSTEM_ROOTS {
        let norm_root = if cfg!(any(target_os = "macos", target_os = "windows")) {
            root.to_ascii_lowercase()
        } else {
            (*root).to_owned()
        };
        if path_matches_prefix(&normalized, &norm_root) {
            return Some("Refusing save_path inside a sensitive system directory.");
        }
    }
    const SENSITIVE_HOME_SUBDIRS: &[&str] = &[
        ".ssh",
        ".gnupg",
        ".aws",
        ".kube",
        ".config/magpie",
        "Library/Keychains",
        "Library/LaunchAgents",
        "Library/Application Support/RealWorldInteraction",
        "AppData/Roaming/RealWorldInteraction",
        "AppData/Local/RealWorldInteraction",
        "AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup",
    ];
    for h in homes {
        for sub in SENSITIVE_HOME_SUBDIRS {
            let candidate = normalize_for_prefix_match(&h.join(sub));
            if path_matches_prefix(&normalized, &candidate) {
                return Some(
                    "Refusing save_path inside a credential, runtime, or sensitive user directory.",
                );
            }
        }
    }
    None
}

fn sensitive_path_reason(path: &Path) -> Option<&'static str> {
    let mut homes = Vec::new();
    if let Some(home) = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
    {
        if let Ok(canon_home) = fs::canonicalize(&home)
            && canon_home != home
        {
            homes.push(canon_home);
        }
        homes.push(home);
    }
    sensitive_path_reason_with_home(path, &homes)
}
