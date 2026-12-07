//! Pure-Rust Windows application icon thumbnail extractor & bounded in-memory LRU cache.
//!
//! Extraction cascade (read-only, zero window activation, zero screen capture, zero subprocesses):
//! 1. Resolve UWP `ApplicationFrameHost.exe` to its hosted `CoreWindow` child PID;
//! 2. Packaged MSIX/Store/UWP/WinUI 3 (`GetApplicationUserModelId`) -> `shell:AppsFolder\<AUMID>`
//!    via `IShellItemImageFactory::GetImage(48, 48, SIIGBF_ICONONLY)` + localized Shell display name;
//! 3. Dedicated desktop `.exe` -> `IShellItemImageFactory` native 48x48/256x256 file icon;
//! 4. Runtime window `WM_GETICON` (120ms timeout) / `GetClassLongPtrW` (prioritized for
//!    generic interpreters such as `python.exe`/`javaw.exe`/`node.exe`);
//! 5. `SHGetFileInfoW(SHGFI_ICON | SHGFI_LARGEICON)` (without `SHGFI_USEFILEATTRIBUTES`) +
//!    GDI `DrawIconEx` 32bpp DIB with `DI_MASK` legacy alpha & premultiplied-alpha recovery.
#[cfg(windows)]
mod gdi;
#[cfg(windows)]
mod shell;

use rwi_pointer::live_hud::AppIconBadge;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

pub const ICON_EDGE_PX: u32 = 48;
const MAX_CACHE_ENTRIES: usize = 128;

#[derive(Clone, Debug)]
pub struct CachedAppIcon {
    pub badge: AppIconBadge,
    pub png: Vec<u8>,
    pub display_name: String,
}

impl CachedAppIcon {
    pub fn uri(&self) -> String {
        format!("rwi://icon/{}", self.badge.icon_id)
    }

    pub fn metadata_json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.badge.icon_id,
            "label": self.display_name,
            "uri": self.uri(),
            "size": [self.badge.width, self.badge.height],
            "mime": "image/png",
            "bytes": self.png.len(),
        })
    }
}

struct CacheEntry {
    #[cfg_attr(not(windows), allow(dead_code))]
    key: String,
    icon: Arc<CachedAppIcon>,
}

struct IconCache {
    entries: VecDeque<CacheEntry>,
}

impl IconCache {
    fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(MAX_CACHE_ENTRIES),
        }
    }

    #[cfg(windows)]
    fn get_by_key(&mut self, key: &str) -> Option<Arc<CachedAppIcon>> {
        let pos = self.entries.iter().position(|e| e.key == key)?;
        let entry = self.entries.remove(pos)?;
        let icon = entry.icon.clone();
        self.entries.push_back(entry);
        Some(icon)
    }

    fn get_by_id(&self, icon_id: &str) -> Option<Arc<CachedAppIcon>> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.icon.badge.icon_id == icon_id)
            .map(|e| e.icon.clone())
    }

    #[cfg(windows)]
    fn insert(&mut self, key: String, icon: Arc<CachedAppIcon>) {
        if let Some(pos) = self.entries.iter().position(|e| e.key == key) {
            self.entries.remove(pos);
        } else if self.entries.len() >= MAX_CACHE_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(CacheEntry { key, icon });
    }
}

static CACHE: OnceLock<Mutex<IconCache>> = OnceLock::new();

fn cache() -> &'static Mutex<IconCache> {
    CACHE.get_or_init(|| Mutex::new(IconCache::new()))
}

#[cfg(any(windows, test))]
fn exe_display_name(exe_path: &str) -> String {
    let base = exe_path.rsplit(['\\', '/']).next().unwrap_or(exe_path);
    base.strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".EXE"))
        .or_else(|| base.strip_suffix(".bin"))
        .or_else(|| base.strip_suffix(".BIN"))
        .unwrap_or(base)
        .trim()
        .to_owned()
}

/// Convert a 32bpp BGRA buffer (with optional monochrome `DI_MASK` fallback buffer) into
/// straight RGBA8. Detects premultiplied BGRA from GDI/Shell (`r,g,b <= a`) and cleanly
/// unpremultiplies semi-transparent pixels to avoid dark fringes; recovers legacy 24-bit
/// icon alpha from `mask_bgra` when all alpha bytes are zero.
#[cfg(any(windows, test))]
pub(crate) fn bgra_to_straight_rgba(
    color_bgra: &[u8],
    mask_bgra: Option<&[u8]>,
) -> Option<Vec<u8>> {
    if color_bgra.is_empty() || !color_bgra.len().is_multiple_of(4) {
        return None;
    }
    let has_alpha = color_bgra.chunks_exact(4).any(|px| px[3] != 0);
    let is_premultiplied = has_alpha
        && color_bgra
            .chunks_exact(4)
            .any(|px| px[3] > 0 && px[3] < 255 && (px[0] > 0 || px[1] > 0 || px[2] > 0))
        && color_bgra
            .chunks_exact(4)
            .all(|px| px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);

    let mut out = Vec::with_capacity(color_bgra.len());
    for (idx, px) in color_bgra.chunks_exact(4).enumerate() {
        let a = if has_alpha {
            px[3]
        } else if let Some(mask) = mask_bgra {
            let off = idx * 4;
            let m = mask.get(off).copied().unwrap_or(255);
            if m < 128 { 255 } else { 0 }
        } else if px[0] != 0 || px[1] != 0 || px[2] != 0 {
            255
        } else {
            0
        };
        let (r, g, b) = if is_premultiplied && a > 0 && a < 255 {
            let unpre = |c: u8| -> u8 {
                ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
            };
            (unpre(px[2]), unpre(px[1]), unpre(px[0]))
        } else {
            (px[2], px[1], px[0])
        };
        out.extend_from_slice(&[r, g, b, a]);
    }
    if out.chunks_exact(4).all(|px| px[3] == 0) {
        return None;
    }
    Some(out)
}

/// Bilinear premultiplied-alpha resample to an `edge x edge` straight-RGBA8 thumbnail.
#[cfg(any(windows, test))]
pub(crate) fn resample_rgba_square(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    edge: u32,
) -> Option<Vec<u8>> {
    if src_w == 0 || src_h == 0 || edge == 0 {
        return None;
    }
    let expected = (src_w as usize)
        .checked_mul(src_h as usize)?
        .checked_mul(4)?;
    if src.len() != expected {
        return None;
    }
    let mut dst = vec![0u8; (edge as usize) * (edge as usize) * 4];
    let scale_x = f32::from(src_w as u16) / f32::from(edge as u16);
    let scale_y = f32::from(src_h as u16) / f32::from(edge as u16);
    let sample = |x: u32, y: u32| -> [f32; 4] {
        let off = ((y as usize) * (src_w as usize) + (x as usize)) * 4;
        let a = f32::from(src[off + 3]) / 255.0;
        [
            f32::from(src[off]) * a,
            f32::from(src[off + 1]) * a,
            f32::from(src[off + 2]) * a,
            a,
        ]
    };
    for dy in 0..edge {
        let sy = ((dy as f32 + 0.5) * scale_y - 0.5).clamp(0.0, (src_h - 1) as f32);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(src_h - 1);
        let ty = sy - y0 as f32;
        for dx in 0..edge {
            let sx = ((dx as f32 + 0.5) * scale_x - 0.5).clamp(0.0, (src_w - 1) as f32);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(src_w - 1);
            let tx = sx - x0 as f32;
            let c00 = sample(x0, y0);
            let c10 = sample(x1, y0);
            let c01 = sample(x0, y1);
            let c11 = sample(x1, y1);
            let mut acc = [0.0f32; 4];
            for i in 0..4 {
                let top = c00[i] + (c10[i] - c00[i]) * tx;
                let bot = c01[i] + (c11[i] - c01[i]) * tx;
                acc[i] = top + (bot - top) * ty;
            }
            let off = ((dy as usize) * (edge as usize) + (dx as usize)) * 4;
            if acc[3] > 1e-4 {
                dst[off] = (acc[0] / acc[3]).round().clamp(0.0, 255.0) as u8;
                dst[off + 1] = (acc[1] / acc[3]).round().clamp(0.0, 255.0) as u8;
                dst[off + 2] = (acc[2] / acc[3]).round().clamp(0.0, 255.0) as u8;
                dst[off + 3] = (acc[3] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Some(dst)
}

pub fn app_icon_by_id(icon_id: &str) -> Option<Arc<CachedAppIcon>> {
    if icon_id.len() != 16 || !icon_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    cache().lock().ok().and_then(|g| g.get_by_id(icon_id))
}

#[cfg(windows)]
pub(crate) fn is_application_frame_host_name(name: &str) -> bool {
    shell::is_application_frame_host(name)
}

#[cfg(windows)]
pub(crate) fn resolve_hosted_uwp_core_pid_for_hwnd(hwnd_raw: isize, host_pid: u32) -> Option<u32> {
    shell::resolve_hosted_uwp_core_pid(hwnd_raw, host_pid)
}

#[cfg(windows)]
pub(crate) fn resolve_hosted_uwp_core_window_for_hwnd(
    hwnd_raw: isize,
    host_pid: u32,
) -> Option<(isize, u32)> {
    shell::resolve_hosted_uwp_core_window(hwnd_raw, host_pid)
}

#[cfg(windows)]
pub(crate) fn process_aumid_for_pid(pid: u32) -> Option<String> {
    shell::query_process_aumid(pid)
}

#[cfg(not(windows))]
pub fn app_icon_for_window(_hwnd_raw: isize, _pid: u32) -> Option<Arc<CachedAppIcon>> {
    None
}

#[cfg(windows)]
pub fn app_icon_for_window(hwnd_raw: isize, pid: u32) -> Option<Arc<CachedAppIcon>> {
    if pid == 0 && hwnd_raw == 0 {
        return None;
    }
    let initial_exe = query_exe_path(pid);
    let is_uwp_host = initial_exe
        .as_deref()
        .is_some_and(shell::is_application_frame_host);
    let resolved_pid = if is_uwp_host {
        shell::resolve_hosted_uwp_pid(hwnd_raw, pid).unwrap_or(pid)
    } else {
        pid
    };
    let exe_path = if resolved_pid != pid {
        query_exe_path(resolved_pid).or(initial_exe)
    } else {
        initial_exe
    };
    let aumid = shell::query_process_aumid(resolved_pid);
    let is_runtime_host = exe_path
        .as_deref()
        .is_some_and(shell::is_generic_runtime_host);
    let is_non_exe = exe_path
        .as_deref()
        .is_some_and(|p| !shell::has_exe_extension(p));
    let prefer_window_icon = is_runtime_host || is_non_exe;
    let effective_hwnd = if hwnd_raw != 0 {
        hwnd_raw
    } else if prefer_window_icon {
        shell::find_visible_hwnd_for_pid(resolved_pid).unwrap_or(0)
    } else {
        0
    };
    // Avoid collapsing distinct hosted UWP apps, Python/Java apps, or LibreOffice (`soffice.bin`)
    // components (Calc vs Writer) onto one cache key.
    let cache_key = if let Some(ref id) = aumid {
        Some(format!("aumid:{}", id.to_ascii_lowercase()))
    } else if exe_path
        .as_deref()
        .is_some_and(shell::is_application_frame_host)
    {
        None
    } else if prefer_window_icon && effective_hwnd != 0 {
        Some(format!("hwnd:{effective_hwnd:x}:pid:{resolved_pid}"))
    } else {
        match exe_path.as_deref() {
            Some(path) if shell::has_exe_extension(path) => {
                Some(format!("exe:{}", path.to_ascii_lowercase()))
            }
            _ => Some(format!("hwnd:{effective_hwnd:x}:pid:{resolved_pid}")),
        }
    };
    if let Some(ref key) = cache_key
        && let Ok(mut guard) = cache().lock()
        && let Some(hit) = guard.get_by_key(key)
    {
        return Some(hit);
    }
    let extracted = Arc::new(extract_uncached(
        effective_hwnd,
        exe_path.as_deref(),
        aumid.as_deref(),
        prefer_window_icon,
    )?);
    if let Ok(mut guard) = cache().lock() {
        let store_key = cache_key.unwrap_or_else(|| format!("id:{}", extracted.badge.icon_id));
        guard.insert(store_key, extracted.clone());
    }
    Some(extracted)
}

#[cfg(windows)]
fn query_exe_path(pid: u32) -> Option<String> {
    use windows::{
        Win32::{
            Foundation::CloseHandle,
            System::Threading::{
                OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
        core::PWSTR,
    };
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(handle);
    }
    if !ok || len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

#[cfg(windows)]
fn extract_uncached(
    hwnd_raw: isize,
    exe_path: Option<&str>,
    aumid: Option<&str>,
    prefer_window_icon: bool,
) -> Option<CachedAppIcon> {
    // 1. Packaged MSIX/Store/UWP/WinUI 3 apps: crisp Fluent icon + localized display name.
    if let Some(id) = aumid {
        let parsing = format!(r"shell:AppsFolder\{id}");
        if let Some((rgba, shell_name)) = shell::extract_via_shell_item(&parsing, true) {
            let display_name = shell_name
                .or_else(|| exe_path.map(exe_display_name))
                .unwrap_or_default();
            return finalize_icon(rgba, display_name);
        }
    }

    // 2. Generic runtime hosts (Python/Java/Node) or non-`.exe` binaries (`soffice.bin`):
    //    prefer runtime window HICON first (gets e.g. green LibreOffice Calc / custom PyQt icons).
    if prefer_window_icon
        && hwnd_raw != 0
        && let Some(rgba) = gdi::extract_hicon_for_window(hwnd_raw, None)
    {
        let display_name = exe_path.map(exe_display_name).unwrap_or_default();
        return finalize_icon(rgba, display_name);
    }

    // 3. Dedicated desktop `.exe` (or sibling `.exe` for non-`.exe` binaries like `soffice.bin`):
    //    crisp native 48x48/256x256 icon via IShellItemImageFactory. Never pass `.bin` directly
    //    to Shell image extraction, which returns a blank generic binary-file sheet.
    if let Some(path) = exe_path
        && !shell::is_application_frame_host(path)
    {
        let shell_target = if shell::has_exe_extension(path) {
            Some(std::borrow::Cow::Borrowed(path))
        } else {
            shell::sibling_exe_path(path).map(std::borrow::Cow::Owned)
        };
        if let Some(ref target) = shell_target
            && let Some((rgba, _)) = shell::extract_via_shell_item(target, false)
        {
            let display_name = exe_display_name(path);
            return finalize_icon(rgba, display_name);
        }
    }

    // 4. Fallback: window WM_GETICON / GetClassLongPtrW -> real-file SHGetFileInfoW (`.exe` only, never ApplicationFrameHost).
    let shgfi_path =
        exe_path.filter(|p| shell::has_exe_extension(p) && !shell::is_application_frame_host(p));
    let rgba = gdi::extract_hicon_for_window(hwnd_raw, shgfi_path)?;
    let display_name = exe_path.map(exe_display_name).unwrap_or_default();
    finalize_icon(rgba, display_name)
}

#[cfg(windows)]
fn finalize_icon(rgba: Vec<u8>, display_name: String) -> Option<CachedAppIcon> {
    let png = rwi_imaging::encode_rgba_icon([ICON_EDGE_PX, ICON_EDGE_PX], &rgba).ok()?;
    let badge = AppIconBadge::from_rgba(ICON_EDGE_PX, ICON_EDGE_PX, rgba, &display_name)?;
    Some(CachedAppIcon {
        badge,
        png,
        display_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_conversion_handles_straight_premultiplied_and_legacy_mask_icons() {
        let modern_straight = [255u8, 128, 32, 220, 0, 0, 0, 0];
        assert_eq!(
            bgra_to_straight_rgba(&modern_straight, None).unwrap(),
            vec![32, 128, 255, 220, 0, 0, 0, 0]
        );

        // Premultiplied BGRA (blue=64, green=128, red=64 at alpha=128 -> ~128, 255, 128 straight)
        let premul = [64u8, 128, 64, 128, 0, 0, 0, 0];
        let unpre = bgra_to_straight_rgba(&premul, None).unwrap();
        assert_eq!(unpre[3], 128);
        assert!(unpre[0] >= 127 && unpre[0] <= 129);
        assert_eq!(unpre[1], 255);
        assert!(unpre[2] >= 127 && unpre[2] <= 129);
        assert_eq!(&unpre[4..8], &[0, 0, 0, 0]);

        let legacy_color = [10u8, 20, 30, 0, 40, 50, 60, 0];
        let legacy_mask = [0u8, 0, 0, 0, 255, 255, 255, 255];
        assert_eq!(
            bgra_to_straight_rgba(&legacy_color, Some(&legacy_mask)).unwrap(),
            vec![30, 20, 10, 255, 60, 50, 40, 0]
        );
    }

    #[test]
    fn resample_rgba_square_downscales_cleanly_preserving_alpha() {
        let mut src = vec![0u8; 4 * 4 * 4];
        for px in src.chunks_exact_mut(4) {
            px.copy_from_slice(&[20, 140, 240, 200]);
        }
        let dst = resample_rgba_square(&src, 4, 4, 2).unwrap();
        assert_eq!(dst.len(), 2 * 2 * 4);
        assert_eq!(&dst[0..4], &[20, 140, 240, 200]);
    }

    #[test]
    fn exe_display_name_strips_extension_and_directory() {
        assert_eq!(
            exe_display_name(r"C:\Program Files\WorkBuddy\WorkBuddy.exe"),
            "WorkBuddy"
        );
        assert_eq!(
            exe_display_name(r"C:\Windows\System32\NOTEPAD.EXE"),
            "NOTEPAD"
        );
        assert_eq!(
            exe_display_name(r"C:\Program Files\LibreOffice\program\soffice.bin"),
            "soffice"
        );
    }
}
