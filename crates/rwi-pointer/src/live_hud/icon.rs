//! Compact application icon thumbnail badge and bounded in-memory registry for Live View HUD.
//! Zero external dependencies; strictly display-only (never alters grounding frames).
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

pub const MAX_ICON_EDGE: u32 = 64;
const MAX_CACHED_ICONS: usize = 64;
const MAX_LABEL_CHARS: usize = 14;

/// Decoded straight-RGBA8 application icon thumbnail with deterministic 16-hex content id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppIconBadge {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub label: String,
    pub icon_id: String,
}

impl AppIconBadge {
    /// Validate bounds (`1..=64` px) and build a content-hashed badge from straight RGBA8 pixels.
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>, raw_label: &str) -> Option<Self> {
        if width == 0
            || height == 0
            || width > MAX_ICON_EDGE
            || height > MAX_ICON_EDGE
            || rgba.len()
                != (width as usize)
                    .checked_mul(height as usize)?
                    .checked_mul(4)?
        {
            return None;
        }
        let icon_id = content_hash_hex(width, height, &rgba);
        let label = sanitize_app_label(raw_label);
        Some(Self {
            width,
            height,
            rgba,
            label,
            icon_id,
        })
    }

    /// Sample straight RGBA8 at normalized `(u, v) in [0, 1]` using bilinear interpolation.
    pub(super) fn sample_bilinear(&self, u: f32, v: f32) -> [f32; 4] {
        let fx = (u.clamp(0.0, 1.0) * self.width.saturating_sub(1) as f32).max(0.0);
        let fy = (v.clamp(0.0, 1.0) * self.height.saturating_sub(1) as f32).max(0.0);
        let x0 = fx.floor() as u32;
        let y0 = fy.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let px = |x: u32, y: u32| -> [f32; 4] {
            let off = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
            let a = f32::from(self.rgba[off + 3]) / 255.0;
            [
                f32::from(self.rgba[off]) * a,
                f32::from(self.rgba[off + 1]) * a,
                f32::from(self.rgba[off + 2]) * a,
                a,
            ]
        };
        let c00 = px(x0, y0);
        let c10 = px(x1, y0);
        let c01 = px(x0, y1);
        let c11 = px(x1, y1);
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let mut out = [0.0f32; 4];
        for i in 0..4 {
            let top = lerp(c00[i], c10[i], tx);
            let bot = lerp(c01[i], c11[i], tx);
            out[i] = lerp(top, bot, ty);
        }
        if out[3] > 1e-4 {
            out[0] = (out[0] / out[3]).clamp(0.0, 255.0);
            out[1] = (out[1] / out[3]).clamp(0.0, 255.0);
            out[2] = (out[2] / out[3]).clamp(0.0, 255.0);
        }
        out
    }
}

/// Sanitize an application display name into compact uppercase ASCII for the bitmap Live HUD pill.
pub fn sanitize_app_label(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .strip_suffix(".app")
        .or_else(|| raw.trim().strip_suffix(".exe"))
        .or_else(|| raw.trim().strip_suffix(".EXE"))
        .unwrap_or_else(|| raw.trim());
    let mut out = String::new();
    let mut prev_space = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch.to_ascii_uppercase());
            prev_space = false;
        } else if ch.is_whitespace() && !out.is_empty() && !prev_space {
            out.push(' ');
            prev_space = true;
        }
        if out.len() >= MAX_LABEL_CHARS {
            break;
        }
    }
    out.trim().to_owned()
}

fn content_hash_hex(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x9e37_79b9_7f4a_7c15;
    for b in width.to_le_bytes().into_iter().chain(height.to_le_bytes()) {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
    }
    for &b in rgba {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        h2 = h2.rotate_left(7).wrapping_add(u64::from(b)) ^ 0x517c_c1b7_2722_0a95;
    }
    format!("{:016x}", h1 ^ h2.rotate_right(13))
}

struct IconEntry {
    window: String,
    pid: u32,
    badge: AppIconBadge,
}

struct IconStore {
    entries: VecDeque<IconEntry>,
}

impl IconStore {
    fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(MAX_CACHED_ICONS),
        }
    }

    fn put(&mut self, window: &str, pid: u32, badge: AppIconBadge) {
        if let Some(pos) = self.entries.iter().position(|e| {
            (!window.is_empty() && e.window == window)
                || (window.is_empty() && pid != 0 && e.pid == pid)
        }) {
            self.entries.remove(pos);
        } else if self.entries.len() >= MAX_CACHED_ICONS {
            self.entries.pop_front();
        }
        self.entries.push_back(IconEntry {
            window: window.to_owned(),
            pid,
            badge,
        });
    }

    fn get(&self, window: &str, pid: u32) -> Option<AppIconBadge> {
        if !window.is_empty()
            && let Some(hit) = self.entries.iter().rev().find(|e| e.window == window)
        {
            return Some(hit.badge.clone());
        }
        if pid != 0 {
            return self
                .entries
                .iter()
                .rev()
                .find(|e| e.pid == pid)
                .map(|e| e.badge.clone());
        }
        None
    }
}

static ICONS: OnceLock<Mutex<IconStore>> = OnceLock::new();

fn icons() -> &'static Mutex<IconStore> {
    ICONS.get_or_init(|| Mutex::new(IconStore::new()))
}

pub fn register_app_icon(window: &str, pid: u32, badge: AppIconBadge) {
    if let Ok(mut guard) = icons().lock() {
        guard.put(window, pid, badge);
    }
}

pub fn app_icon_for_window(window: &str, pid: u32) -> Option<AppIconBadge> {
    icons().lock().ok().and_then(|g| g.get(window, pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_validates_bounds_and_hashes_deterministically() {
        let rgba = [40, 180, 255, 255].repeat(16 * 16);
        let a = AppIconBadge::from_rgba(16, 16, rgba.clone(), "WorkBuddy.app").unwrap();
        let b = AppIconBadge::from_rgba(16, 16, rgba, "WorkBuddy.exe").unwrap();
        assert_eq!(a.icon_id.len(), 16);
        assert_eq!(a.icon_id, b.icon_id);
        assert_eq!(a.label, "WORKBUDDY");
        assert!(AppIconBadge::from_rgba(0, 16, vec![], "x").is_none());
        assert!(AppIconBadge::from_rgba(65, 65, vec![0; 65 * 65 * 4], "x").is_none());
    }

    #[test]
    fn icon_registry_prefers_window_and_falls_back_to_pid() {
        let badge = AppIconBadge::from_rgba(4, 4, vec![255; 4 * 4 * 4], "Maps").unwrap();
        register_app_icon("cgwindow:icon-test-1", 98765, badge.clone());
        assert_eq!(
            app_icon_for_window("cgwindow:icon-test-1", 98765)
                .unwrap()
                .label,
            "MAPS"
        );
        assert_eq!(
            app_icon_for_window("cgwindow:other", 98765)
                .unwrap()
                .icon_id,
            badge.icon_id
        );
    }
}
