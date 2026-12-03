//! Pure-Rust Windows application icon thumbnail extractor & bounded in-memory LRU cache.
//!
//! Uses Win32 `WM_GETICON` (with short timeout), `GetClassLongPtrW`, and `SHGetFileInfoW`
//! (Windows Shell icon cache) + GDI `DrawIconEx` into a 48x48 32bpp DIB section — never
//! captures window contents, never activates windows, and never spawns subprocesses.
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
        .unwrap_or(base)
        .trim()
        .to_owned()
}

/// Convert a 32bpp BGRA buffer (with optional monochrome `DI_MASK` fallback buffer) into
/// straight RGBA8. Modern Win32/WPF/Electron icons supply real alpha directly; legacy
/// 24-bit icons yield `alpha == 0` on color pixels and recover exact alpha from `mask_bgra`.
#[cfg(any(windows, test))]
pub(crate) fn bgra_to_straight_rgba(
    color_bgra: &[u8],
    mask_bgra: Option<&[u8]>,
) -> Option<Vec<u8>> {
    if color_bgra.is_empty() || !color_bgra.len().is_multiple_of(4) {
        return None;
    }
    let has_alpha = color_bgra.chunks_exact(4).any(|px| px[3] != 0);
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
        out.extend_from_slice(&[px[2], px[1], px[0], a]);
    }
    if out.chunks_exact(4).all(|px| px[3] == 0) {
        return None;
    }
    Some(out)
}

pub fn app_icon_by_id(icon_id: &str) -> Option<Arc<CachedAppIcon>> {
    if icon_id.len() != 16 || !icon_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    cache().lock().ok().and_then(|g| g.get_by_id(icon_id))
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
    let exe_path = query_exe_path(pid);
    let key = match exe_path.as_deref() {
        Some(path) => format!("exe:{}", path.to_ascii_lowercase()),
        None => format!("hwnd:{hwnd_raw:x}:pid:{pid}"),
    };
    if let Ok(mut guard) = cache().lock()
        && let Some(hit) = guard.get_by_key(&key)
    {
        return Some(hit);
    }
    let extracted = Arc::new(extract_uncached(hwnd_raw, exe_path.as_deref())?);
    if let Ok(mut guard) = cache().lock() {
        guard.insert(key, extracted.clone());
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
fn extract_uncached(hwnd_raw: isize, exe_path: Option<&str>) -> Option<CachedAppIcon> {
    use std::ffi::c_void;
    use std::mem::size_of;
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            Graphics::Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
                DIB_RGB_COLORS, DeleteDC, DeleteObject, HBRUSH, SelectObject,
            },
            Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
            UI::{
                Shell::{
                    SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES,
                    SHGetFileInfoW,
                },
                WindowsAndMessaging::{
                    DI_MASK, DI_NORMAL, DestroyIcon, DrawIconEx, GCLP_HICON, GCLP_HICONSM,
                    GetClassLongPtrW, HICON, ICON_BIG, ICON_SMALL, ICON_SMALL2, SMTO_ABORTIFHUNG,
                    SMTO_BLOCK, SendMessageTimeoutW, WM_GETICON,
                },
            },
        },
        core::PCWSTR,
    };

    let mut owned_icon: Option<HICON> = None;
    let mut icon = HICON::default();

    if hwnd_raw != 0 {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
            let mut result: usize = 0;
            let sent = unsafe {
                SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    WPARAM(kind as usize),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    120,
                    Some(&mut result),
                )
            };
            if sent.0 != 0 && result != 0 {
                icon = HICON(result as *mut c_void);
                break;
            }
        }
        if icon.0.is_null() {
            for idx in [GCLP_HICON, GCLP_HICONSM] {
                let raw = unsafe { GetClassLongPtrW(hwnd, idx) };
                if raw != 0 {
                    icon = HICON(raw as *mut c_void);
                    break;
                }
            }
        }
    }

    if icon.0.is_null()
        && let Some(path) = exe_path
    {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut shfi = SHFILEINFOW::default();
        let ok = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                FILE_ATTRIBUTE_NORMAL,
                Some(&mut shfi),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
            )
        };
        if ok != 0 && !shfi.hIcon.0.is_null() {
            icon = shfi.hIcon;
            owned_icon = Some(shfi.hIcon);
        }
    }

    if icon.0.is_null() {
        return None;
    }

    let draw_dib = |flags, fill_byte: u8| -> Option<Vec<u8>> {
        let edge = ICON_EDGE_PX as i32;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: edge,
                biHeight: -edge,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
            let Some(hbmp) = hbmp else {
                let _ = DeleteDC(hdc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(hdc);
                return None;
            }
            let byte_len = (ICON_EDGE_PX as usize) * (ICON_EDGE_PX as usize) * 4;
            std::ptr::write_bytes(bits.cast::<u8>(), fill_byte, byte_len);
            let old = SelectObject(hdc, hbmp.into());
            let drawn = DrawIconEx(
                hdc,
                0,
                0,
                icon,
                edge,
                edge,
                0,
                Some(HBRUSH::default()),
                flags,
            );
            let pixels = if drawn.is_ok() {
                Some(std::slice::from_raw_parts(bits.cast::<u8>(), byte_len).to_vec())
            } else {
                None
            };
            let _ = SelectObject(hdc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
            pixels
        }
    };

    let color_bgra = draw_dib(DI_NORMAL, 0);
    let mask_bgra = if color_bgra
        .as_ref()
        .is_some_and(|buf| buf.chunks_exact(4).all(|px| px[3] == 0))
    {
        draw_dib(DI_MASK, 255)
    } else {
        None
    };

    if let Some(owned) = owned_icon {
        unsafe {
            let _ = DestroyIcon(owned);
        }
    }

    let rgba = bgra_to_straight_rgba(&color_bgra?, mask_bgra.as_deref())?;
    let png = rwi_imaging::encode_rgba_icon([ICON_EDGE_PX, ICON_EDGE_PX], &rgba).ok()?;
    let display_name = exe_path.map(exe_display_name).unwrap_or_default();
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
    fn bgra_conversion_handles_modern_alpha_and_legacy_mask_icons() {
        let modern = [255u8, 128, 32, 220, 0, 0, 0, 0];
        assert_eq!(
            bgra_to_straight_rgba(&modern, None).unwrap(),
            vec![32, 128, 255, 220, 0, 0, 0, 0]
        );

        let legacy_color = [10u8, 20, 30, 0, 40, 50, 60, 0];
        let legacy_mask = [0u8, 0, 0, 0, 255, 255, 255, 255];
        assert_eq!(
            bgra_to_straight_rgba(&legacy_color, Some(&legacy_mask)).unwrap(),
            vec![30, 20, 10, 255, 60, 50, 40, 0]
        );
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
    }
}
