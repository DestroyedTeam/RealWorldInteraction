//! Pure-Rust macOS application icon thumbnail extractor & bounded in-memory LRU cache.
//!
//! Reads static application icons via AppKit (`NSRunningApplication` / `NSWorkspace`) and
//! CoreGraphics `CGBitmapContext` only — never activates windows, never captures window
//! pixels, and never spawns subprocesses.
use core_graphics::geometry::{CGPoint, CGRect, CGSize};
use objc2::{
    encode::{Encoding, RefEncode},
    msg_send,
    rc::autoreleasepool,
    runtime::{AnyClass, AnyObject},
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use rwi_pointer::live_hud::AppIconBadge;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

pub const ICON_EDGE_PX: u32 = 48;
const MAX_CACHE_ENTRIES: usize = 128;
const MAX_ICON_PNG_BYTES: usize = 16 * 1024;
const PROC_PIDPATHINFO_MAXSIZE: usize = 4096;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[repr(C)]
struct OpaqueCGImage {
    _priv: [u8; 0],
}

unsafe impl RefEncode for OpaqueCGImage {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *mut c_void,
        bitmap_info: u32,
    ) -> *mut c_void;
    fn CGContextSetInterpolationQuality(ctx: *mut c_void, quality: i32);
    fn CGContextDrawImage(ctx: *mut c_void, rect: CGRect, image: *mut OpaqueCGImage);
    fn CGContextRelease(ctx: *mut c_void);
}

unsafe extern "C" {
    fn proc_pidpath(pid: libc::c_int, buffer: *mut c_void, buffersize: u32) -> libc::c_int;
}

/// Cached application icon thumbnail containing both straight RGBA8 (for Live HUD blitting)
/// and bounded 48x48 PNG bytes (for native PiP header & MCP `rwi://icon/<id>` resource).
#[derive(Clone, Debug)]
pub struct CachedAppIcon {
    pub badge: AppIconBadge,
    pub png: Vec<u8>,
    pub display_name: String,
    pub bundle_id: Option<String>,
}

impl CachedAppIcon {
    pub fn uri(&self) -> String {
        format!("rwi://icon/{}", self.badge.icon_id)
    }

    pub fn metadata_json(&self) -> serde_json::Value {
        let mut out = serde_json::json!({
            "id": self.badge.icon_id,
            "label": self.display_name,
            "uri": self.uri(),
            "size": [self.badge.width, self.badge.height],
            "mime": "image/png",
            "bytes": self.png.len(),
        });
        if let Some(bundle_id) = &self.bundle_id {
            out["bundle_id"] = serde_json::json!(bundle_id);
        }
        out
    }
}

struct CacheEntry {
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

fn pid_exec_path(pid: u32) -> Option<String> {
    let Ok(pid_i32) = i32::try_from(pid) else {
        return None;
    };
    if pid_i32 <= 0 {
        return None;
    }
    let mut buf = vec![0u8; PROC_PIDPATHINFO_MAXSIZE];
    let len = unsafe {
        proc_pidpath(
            pid_i32 as libc::c_int,
            buf.as_mut_ptr().cast::<c_void>(),
            buf.len() as u32,
        )
    };
    if len <= 0 || (len as usize) >= buf.len() {
        return None;
    }
    String::from_utf8(buf[..len as usize].to_vec()).ok()
}

fn app_bundle_root(exec_path: &str) -> Option<&str> {
    let idx = exec_path.find(".app/")?;
    Some(&exec_path[..idx + 4])
}

fn cache_key(pid: u32, exec_path: Option<&str>) -> String {
    if let Some(path) = exec_path {
        if let Some(bundle) = app_bundle_root(path) {
            return format!("bundle:{bundle}");
        }
        return format!("path:{path}");
    }
    format!("pid:{pid}")
}

fn basename_label(path: &str) -> String {
    let target = app_bundle_root(path).unwrap_or(path);
    let base = target.rsplit('/').next().unwrap_or(target);
    base.strip_suffix(".app").unwrap_or(base).trim().to_owned()
}

unsafe fn nsstring_to_rust(ptr: *mut AnyObject) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let cstr: *const std::ffi::c_char = unsafe { msg_send![ptr, UTF8String] };
    if cstr.is_null() {
        return None;
    }
    unsafe { std::ffi::CStr::from_ptr(cstr) }
        .to_str()
        .ok()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// Rasterize an `NSImage*` into `edge x edge` straight RGBA8 using pure CoreGraphics.
unsafe fn rasterize_nsimage(ns_image: *mut AnyObject, edge: u32) -> Option<Vec<u8>> {
    if ns_image.is_null() || edge == 0 || edge > 64 {
        return None;
    }
    let mut proposed = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(f64::from(edge), f64::from(edge)),
    );
    let cg_image: *mut OpaqueCGImage = unsafe {
        msg_send![
            ns_image,
            CGImageForProposedRect: &mut proposed as *mut NSRect,
            context: std::ptr::null_mut::<AnyObject>(),
            hints: std::ptr::null_mut::<AnyObject>()
        ]
    };
    if cg_image.is_null() {
        return None;
    }
    let cs = unsafe { CGColorSpaceCreateDeviceRGB() };
    if cs.is_null() {
        return None;
    }
    let bytes_per_row = (edge as usize) * 4;
    let mut rgba = vec![0u8; bytes_per_row * (edge as usize)];
    // kCGImageAlphaPremultipliedLast (1) | kCGBitmapByteOrder32Big (0 << 12)
    let ctx = unsafe {
        CGBitmapContextCreate(
            rgba.as_mut_ptr().cast::<c_void>(),
            edge as usize,
            edge as usize,
            8,
            bytes_per_row,
            cs,
            1,
        )
    };
    if ctx.is_null() {
        unsafe { CGColorSpaceRelease(cs) };
        return None;
    }
    unsafe {
        // kCGInterpolationHigh = 3
        CGContextSetInterpolationQuality(ctx, 3);
        let draw_rect = CGRect::new(
            &CGPoint::new(0.0, 0.0),
            &CGSize::new(f64::from(edge), f64::from(edge)),
        );
        CGContextDrawImage(ctx, draw_rect, cg_image);
        CGContextRelease(ctx);
        CGColorSpaceRelease(cs);
    }
    unpremultiply_rgba_in_place(&mut rgba);
    if rgba.chunks_exact(4).all(|px| px[3] == 0) {
        return None;
    }
    Some(rgba)
}

fn unpremultiply_rgba_in_place(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = u16::from(px[3]);
        if a > 0 && a < 255 {
            px[0] = ((u16::from(px[0]) * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((u16::from(px[1]) * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((u16::from(px[2]) * 255 + a / 2) / a).min(255) as u8;
        }
    }
}

fn encode_icon_png(edge: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(4096);
    {
        let mut enc = png::Encoder::new(&mut out, edge, edge);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    (out.len() <= MAX_ICON_PNG_BYTES).then_some(out)
}

fn extract_uncached(pid: u32, exec_path: Option<&str>) -> Option<CachedAppIcon> {
    autoreleasepool(|_| unsafe {
        let mut display_name = exec_path.map(basename_label).unwrap_or_default();
        let mut bundle_id: Option<String> = None;
        let mut ns_icon: *mut AnyObject = std::ptr::null_mut();

        if let Some(running_cls) = AnyClass::get(c"NSRunningApplication") {
            let app: *mut AnyObject = msg_send![
                running_cls,
                runningApplicationWithProcessIdentifier: pid as i32
            ];
            if !app.is_null() {
                if let Some(loc) = nsstring_to_rust(msg_send![app, localizedName]) {
                    display_name = loc;
                }
                bundle_id = nsstring_to_rust(msg_send![app, bundleIdentifier]);
                ns_icon = msg_send![app, icon];
            }
        }

        if bundle_id.is_none()
            && let Some(bundle_root) = exec_path.and_then(app_bundle_root)
            && let Some(bundle_cls) = AnyClass::get(c"NSBundle")
        {
            let ns_path = NSString::from_str(bundle_root);
            let bundle: *mut AnyObject = msg_send![bundle_cls, bundleWithPath: &*ns_path];
            if !bundle.is_null() {
                bundle_id = nsstring_to_rust(msg_send![bundle, bundleIdentifier]);
            }
        }

        if ns_icon.is_null()
            && let Some(path) = exec_path
            && let Some(ws_cls) = AnyClass::get(c"NSWorkspace")
        {
            let ws: *mut AnyObject = msg_send![ws_cls, sharedWorkspace];
            if !ws.is_null() {
                let target = app_bundle_root(path).unwrap_or(path);
                let ns_path = NSString::from_str(target);
                ns_icon = msg_send![ws, iconForFile: &*ns_path];
            }
        }

        let rgba = rasterize_nsimage(ns_icon, ICON_EDGE_PX)?;
        let png = encode_icon_png(ICON_EDGE_PX, &rgba)?;
        let badge = AppIconBadge::from_rgba(ICON_EDGE_PX, ICON_EDGE_PX, rgba, &display_name)?;
        Some(CachedAppIcon {
            badge,
            png,
            display_name,
            bundle_id,
        })
    })
}

/// Lightweight read-only app identity lookup `(localized_name, bundle_id)` for a running
/// macOS PID without rasterizing icons or spawning subprocesses.
pub(crate) fn process_identity_for_pid(pid: u32) -> (Option<String>, Option<String>) {
    if pid == 0 || pid > i32::MAX as u32 {
        return (None, None);
    }
    let exec_path = pid_exec_path(pid);
    autoreleasepool(|_| unsafe {
        let mut display_name = exec_path
            .as_deref()
            .map(basename_label)
            .filter(|s| !s.is_empty());
        let mut bundle_id: Option<String> = None;

        if let Some(running_cls) = AnyClass::get(c"NSRunningApplication") {
            let app: *mut AnyObject = msg_send![
                running_cls,
                runningApplicationWithProcessIdentifier: pid as i32
            ];
            if !app.is_null() {
                if let Some(loc) = nsstring_to_rust(msg_send![app, localizedName]) {
                    display_name = Some(loc);
                }
                bundle_id = nsstring_to_rust(msg_send![app, bundleIdentifier]);
            }
        }

        if bundle_id.is_none()
            && let Some(bundle_root) = exec_path.as_deref().and_then(app_bundle_root)
            && let Some(bundle_cls) = AnyClass::get(c"NSBundle")
        {
            let ns_path = NSString::from_str(bundle_root);
            let bundle: *mut AnyObject = msg_send![bundle_cls, bundleWithPath: &*ns_path];
            if !bundle.is_null() {
                bundle_id = nsstring_to_rust(msg_send![bundle, bundleIdentifier]);
            }
        }

        (display_name, bundle_id)
    })
}

/// Fetch or extract the cached 48x48 application icon thumbnail for a running macOS PID.
/// Never activates the target app or captures window contents.
pub fn app_icon_for_pid(pid: u32) -> Option<Arc<CachedAppIcon>> {
    if pid == 0 || pid > i32::MAX as u32 {
        return None;
    }
    let exec_path = pid_exec_path(pid);
    let key = cache_key(pid, exec_path.as_deref());
    if let Ok(mut guard) = cache().lock()
        && let Some(hit) = guard.get_by_key(&key)
    {
        return Some(hit);
    }
    let extracted = Arc::new(extract_uncached(pid, exec_path.as_deref())?);
    if let Ok(mut guard) = cache().lock() {
        guard.insert(key, extracted.clone());
    }
    Some(extracted)
}

/// Look up an already-cached icon thumbnail by its 16-hex content id.
pub fn app_icon_by_id(icon_id: &str) -> Option<Arc<CachedAppIcon>> {
    if icon_id.len() != 16 || !icon_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    cache().lock().ok().and_then(|g| g.get_by_id(icon_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_root_and_cache_key_normalize_macos_app_paths() {
        let p = "/Applications/WorkBuddy.app/Contents/MacOS/WorkBuddy";
        assert_eq!(app_bundle_root(p), Some("/Applications/WorkBuddy.app"));
        assert_eq!(basename_label(p), "WorkBuddy");
        assert_eq!(
            cache_key(123, Some(p)),
            "bundle:/Applications/WorkBuddy.app"
        );
        assert_eq!(basename_label("/usr/bin/python3"), "python3");
    }

    #[test]
    fn unpremultiply_restores_straight_rgb_without_overflow() {
        let mut px = [64u8, 32, 16, 128, 0, 0, 0, 0, 200, 100, 50, 255];
        unpremultiply_rgba_in_place(&mut px);
        assert_eq!(&px[0..4], &[128, 64, 32, 128]);
        assert_eq!(&px[4..8], &[0, 0, 0, 0]);
        assert_eq!(&px[8..12], &[200, 100, 50, 255]);
    }

    #[test]
    fn live_extract_for_current_or_system_pid_produces_valid_bounded_png_or_none() {
        // Offline-safe read-only query against current test process or launchd/Finder-independent binary.
        let pid = std::process::id();
        if let Some(icon) = app_icon_for_pid(pid) {
            assert_eq!(icon.badge.width, ICON_EDGE_PX);
            assert_eq!(icon.badge.height, ICON_EDGE_PX);
            assert!(icon.png.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert!(icon.png.len() <= MAX_ICON_PNG_BYTES);
            let hit = app_icon_by_id(&icon.badge.icon_id).expect("id lookup hit");
            assert_eq!(hit.png, icon.png);
        }
    }
}
