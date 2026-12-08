//! Shared cross-platform Live View action telemetry & HUD compositor.
//!
//! Renders non-intrusive virtual mouse cursor, 280ms click ripple, drag polyline trail,
//! bottom virtual keyboard/keystroke pill (with automatic sensitive-field redaction),
//! live phase badge, and 900ms emerald completion animation directly onto display-only
//! Live preview frames. Never modifies AI grounding screenshots (`computer.snapshot`).
mod draw;
mod font;
mod icon;
mod overlays;

pub use icon::{
    AppIconBadge, MAX_ICON_EDGE, app_icon_for_window, register_app_icon, sanitize_app_label,
};

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// Total duration of the Live View completion animation (`LiveAction::Complete`) before closing.
pub const COMPLETION_DURATION_MS: u64 = 900;
const MAX_TRACKED_WINDOWS: usize = 32;
const MAX_DRAG_TRAIL_POINTS: usize = 64;
const MAX_KEYCAPS: usize = 4;
const MAX_PREVIEW_CHARS: usize = 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    Hover,
    Click,
    DoubleClick,
    RightClick,
    Drag,
    Scroll,
    Semantic,
}

#[derive(Clone, Debug)]
pub struct PointerTelemetry {
    pub kind: PointerKind,
    pub point: [f64; 2],
    pub trail: Vec<[f64; 2]>,
    pub at: Instant,
}

#[derive(Clone, Debug)]
pub struct KeyboardTelemetry {
    pub keycaps: Vec<String>,
    pub preview: String,
    pub redacted: bool,
    pub at: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct WindowTelemetry {
    pub window: String,
    pub pid: u32,
    pub pointer: Option<PointerTelemetry>,
    pub keyboard: Option<KeyboardTelemetry>,
    pub app_icon: Option<AppIconBadge>,
}

struct Hub {
    entries: VecDeque<WindowTelemetry>,
}

impl Hub {
    fn new() -> Self {
        Self {
            entries: VecDeque::with_capacity(MAX_TRACKED_WINDOWS),
        }
    }

    fn entry_mut(&mut self, window: &str, pid: u32) -> &mut WindowTelemetry {
        if let Some(pos) = self.entries.iter().position(|e| {
            (!window.is_empty() && e.window == window)
                || (window.is_empty() && pid != 0 && e.pid == pid)
        }) {
            let mut item = self.entries.remove(pos).unwrap();
            if !window.is_empty() {
                item.window = window.to_owned();
            }
            if pid != 0 {
                item.pid = pid;
            }
            self.entries.push_back(item);
        } else {
            if self.entries.len() >= MAX_TRACKED_WINDOWS {
                self.entries.pop_front();
            }
            self.entries.push_back(WindowTelemetry {
                window: window.to_owned(),
                pid,
                pointer: None,
                keyboard: None,
                app_icon: None,
            });
        }
        self.entries.back_mut().unwrap()
    }

    fn snapshot(&self, window: &str, pid: u32) -> Option<WindowTelemetry> {
        if !window.is_empty()
            && let Some(exact) = self.entries.iter().rev().find(|e| e.window == window)
        {
            return Some(exact.clone());
        }
        if pid != 0 {
            return self.entries.iter().rev().find(|e| e.pid == pid).cloned();
        }
        None
    }
}

static HUB: OnceLock<Mutex<Hub>> = OnceLock::new();

fn hub() -> &'static Mutex<Hub> {
    HUB.get_or_init(|| Mutex::new(Hub::new()))
}

pub fn record_pointer(window: &str, pid: u32, kind: PointerKind, desktop_point: [f64; 2]) {
    if !desktop_point[0].is_finite() || !desktop_point[1].is_finite() {
        return;
    }
    if let Ok(mut guard) = hub().lock() {
        let entry = guard.entry_mut(window, pid);
        entry.pointer = Some(PointerTelemetry {
            kind,
            point: desktop_point,
            trail: Vec::new(),
            at: Instant::now(),
        });
    }
}

pub fn record_drag(window: &str, pid: u32, waypoints: &[[f64; 2]]) {
    let finite: Vec<[f64; 2]> = waypoints
        .iter()
        .copied()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .take(MAX_DRAG_TRAIL_POINTS)
        .collect();
    let Some(&last) = finite.last() else {
        return;
    };
    if let Ok(mut guard) = hub().lock() {
        let entry = guard.entry_mut(window, pid);
        entry.pointer = Some(PointerTelemetry {
            kind: PointerKind::Drag,
            point: last,
            trail: finite,
            at: Instant::now(),
        });
    }
}

pub fn record_scroll(window: &str, pid: u32, desktop_point: [f64; 2]) {
    record_pointer(window, pid, PointerKind::Scroll, desktop_point);
}

pub fn is_sensitive_hint(hint: &str) -> bool {
    let lower = hint.to_ascii_lowercase();
    [
        "secure",
        "password",
        "passwd",
        "passphrase",
        "secret",
        "token",
        "otp",
        "pin",
        "cvv",
        "keychain",
        "credential",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
        || hint.contains("密码")
        || hint.contains("口令")
        || hint.contains("密钥")
}

pub fn is_sensitive_value(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.len() < 8 {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("sk-")
        || lower.starts_with("ghp_")
        || lower.starts_with("gho_")
        || lower.starts_with("github_pat_")
        || lower.starts_with("bearer ")
        || trimmed.starts_with("AKIA")
}

/// Sanitize typed text for display on the Live virtual keyboard HUD.
/// Never leaks sensitive/password inputs and converts non-ASCII cleanly for bitmap rendering.
pub fn sanitize_typed_text(raw: &str, sensitive_hint: Option<&str>) -> (String, bool) {
    if sensitive_hint.is_some_and(is_sensitive_hint) || is_sensitive_value(raw) {
        return ("•••••• PROTECTED".into(), true);
    }
    let mut ascii_part = String::new();
    let mut non_ascii_count = 0usize;
    for ch in raw.chars() {
        if ch.is_control() {
            if ch == '\n' || ch == '\r' || ch == '\t' {
                ascii_part.push(' ');
            }
            continue;
        }
        if ch.is_ascii() {
            if ascii_part.len() < MAX_PREVIEW_CHARS {
                ascii_part.push(ch);
            }
        } else {
            non_ascii_count += 1;
        }
    }
    let trimmed = ascii_part.trim().to_owned();
    let preview = match (trimmed.is_empty(), non_ascii_count > 0) {
        (true, true) => format!("UTF8 {non_ascii_count} CHARS"),
        (false, true) => {
            let short: String = trimmed.chars().take(16).collect();
            format!("{short} +{non_ascii_count}C")
        }
        (false, false) => trimmed,
        (true, false) => String::new(),
    };
    (preview, false)
}

/// Format hotkey chords such as `"cmd+shift+s"`, `"cmd++"`, or `"ctrl+page_down"`
/// into uppercase keycap tokens aligned with `rwi_core::key_names`.
pub fn parse_hotkey_keycaps(chord: &str) -> Vec<String> {
    let trimmed = chord.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut parts: Vec<&str> = if trimmed == "+" {
        vec!["+"]
    } else if let Some(rest) = trimmed.strip_suffix("++") {
        let mut v: Vec<&str> = rest
            .split('+')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        v.push("+");
        v
    } else {
        trimmed
            .split('+')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect()
    };
    parts.truncate(MAX_KEYCAPS);
    parts
        .into_iter()
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "command" | "meta" | "super" | "cmd" => "CMD".into(),
            "win" | "windows" => "WIN".into(),
            "control" | "ctrl" => "CTRL".into(),
            "option" | "opt" | "alt" => "ALT".into(),
            "shift" => "SHFT".into(),
            "return" | "enter" | "ret" => "RET".into(),
            "escape" | "esc" => "ESC".into(),
            "backspace" | "bksp" => "BKSP".into(),
            "delete" | "del" | "forwarddelete" | "forward_delete" | "forward-delete" => {
                "DEL".into()
            }
            "insert" | "ins" => "INS".into(),
            "space" | "spacebar" | "spc" => "SPC".into(),
            "pageup" | "page_up" | "page-up" | "pgup" | "pg_up" => "PGUP".into(),
            "pagedown" | "page_down" | "page-down" | "pgdn" | "pg_dn" | "pgdown" | "pg_down" => {
                "PGDN".into()
            }
            "left" | "arrowleft" | "arrow_left" | "arrow-left" => "LEFT".into(),
            "right" | "arrowright" | "arrow_right" | "arrow-right" => "RIGHT".into(),
            "up" | "arrowup" | "arrow_up" | "arrow-up" => "UP".into(),
            "down" | "arrowdown" | "arrow_down" | "arrow-down" => "DOWN".into(),
            "+" | "plus" | "add" | "kp_add" | "keypad_plus" | "keypadplus" | "numpad_add"
            | "numpadadd" => "+".into(),
            "-" | "minus" | "hyphen" => "-".into(),
            "=" | "equal" | "equals" => "=".into(),
            "[" | "leftbracket" | "left_bracket" | "left-bracket" | "lbracket" => "[".into(),
            "]" | "rightbracket" | "right_bracket" | "right-bracket" | "rbracket" => "]".into(),
            other => other
                .chars()
                .take(6)
                .collect::<String>()
                .to_ascii_uppercase(),
        })
        .collect()
}

pub fn record_keyboard(
    window: &str,
    pid: u32,
    keycaps: Vec<String>,
    raw_text: Option<&str>,
    sensitive_hint: Option<&str>,
) {
    let caps: Vec<String> = keycaps
        .into_iter()
        .filter(|s| !s.is_empty())
        .take(MAX_KEYCAPS)
        .map(|s| s.chars().take(8).collect::<String>().to_ascii_uppercase())
        .collect();
    let (preview, redacted) = match raw_text {
        Some(text) => sanitize_typed_text(text, sensitive_hint),
        None => (String::new(), sensitive_hint.is_some_and(is_sensitive_hint)),
    };
    if let Ok(mut guard) = hub().lock() {
        let entry = guard.entry_mut(window, pid);
        entry.keyboard = Some(KeyboardTelemetry {
            keycaps: if caps.is_empty() {
                vec!["KEY".into()]
            } else {
                caps
            },
            preview,
            redacted,
            at: Instant::now(),
        });
    }
}

pub fn snapshot_for_window(window: &str, pid: u32) -> Option<WindowTelemetry> {
    let icon = icon::app_icon_for_window(window, pid);
    let telemetry = hub().lock().ok().and_then(|g| g.snapshot(window, pid));
    match (telemetry, icon) {
        (Some(mut tel), icon) => {
            if tel.app_icon.is_none() {
                tel.app_icon = icon;
            }
            Some(tel)
        }
        (None, Some(icon)) => Some(WindowTelemetry {
            window: window.to_owned(),
            pid,
            pointer: None,
            keyboard: None,
            app_icon: Some(icon),
        }),
        (None, None) => None,
    }
}

/// Progress `0.0..=1.0` while the completion animation is active; `None` once finished.
pub fn completion_progress(started_at: Instant, now: Instant) -> Option<f64> {
    let elapsed = now.saturating_duration_since(started_at).as_secs_f64() * 1000.0;
    if elapsed >= COMPLETION_DURATION_MS as f64 {
        None
    } else {
        Some((elapsed / COMPLETION_DURATION_MS as f64).clamp(0.0, 1.0))
    }
}

/// Composite Live View HUD onto a display-only RGB8 buffer (`width * height * 3`).
pub fn composite_on_rgb(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    source_rect: [f64; 4],
    telemetry: Option<&WindowTelemetry>,
    completion: Option<f64>,
) {
    draw::composite(
        rgb,
        width,
        height,
        3,
        source_rect,
        telemetry,
        completion,
        Instant::now(),
    );
}

/// Composite Live View HUD onto a display-only RGBA8 buffer (`width * height * 4`).
pub fn composite_on_rgba(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    source_rect: [f64; 4],
    telemetry: Option<&WindowTelemetry>,
    completion: Option<f64>,
) {
    draw::composite(
        rgba,
        width,
        height,
        4,
        source_rect,
        telemetry,
        completion,
        Instant::now(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_password_and_secure_fields_automatically() {
        let (preview, redacted) = sanitize_typed_text("SuperSecret123!", Some("AXSecureTextField"));
        assert!(redacted);
        assert!(!preview.contains("SuperSecret"));
        assert!(preview.contains("PROTECTED"));

        let (zh_redacted, is_red) = sanitize_typed_text("123456", Some("登录密码输入框"));
        assert!(is_red);
        assert!(!zh_redacted.contains("123456"));

        let (plain, plain_red) = sanitize_typed_text("RWI-2026 测试", Some("Customer Name"));
        assert!(!plain_red);
        assert!(plain.contains("RWI-2026"));
        assert!(plain.contains("+2C"));
    }

    #[test]
    fn parses_cross_os_hotkey_chords() {
        assert_eq!(
            parse_hotkey_keycaps("cmd+shift+s"),
            vec!["CMD", "SHFT", "S"]
        );
        assert_eq!(parse_hotkey_keycaps("ctrl+h"), vec!["CTRL", "H"]);
        assert_eq!(parse_hotkey_keycaps("return"), vec!["RET"]);
        assert_eq!(parse_hotkey_keycaps("cmd++"), vec!["CMD", "+"]);
        assert_eq!(parse_hotkey_keycaps("cmd+page_down"), vec!["CMD", "PGDN"]);
        assert_eq!(
            parse_hotkey_keycaps("ctrl+arrow_left"),
            vec!["CTRL", "LEFT"]
        );
        assert_eq!(parse_hotkey_keycaps("alt+del"), vec!["ALT", "DEL"]);
        assert_eq!(parse_hotkey_keycaps("ins"), vec!["INS"]);
    }

    #[test]
    fn composites_cursor_keyboard_and_completion_on_rgb_and_rgba() {
        let win = "cgwindow:live-hud-test-1";
        record_drag(win, 4242, &[[120.0, 140.0], [240.0, 220.0], [360.0, 260.0]]);
        record_keyboard(
            win,
            4242,
            vec!["CMD".into(), "S".into()],
            Some("RWI 4096"),
            None,
        );
        let snap = snapshot_for_window(win, 4242).expect("telemetry snapshot");

        let mut rgb = vec![240u8; 320 * 220 * 3];
        let before = rgb.clone();
        composite_on_rgb(
            &mut rgb,
            320,
            220,
            [100.0, 100.0, 400.0, 300.0],
            Some(&snap),
            None,
        );
        assert_ne!(rgb, before, "active HUD must draw onto RGB preview frame");

        let mut rgba = vec![245u8; 320 * 220 * 4];
        let before_rgba = rgba.clone();
        composite_on_rgba(
            &mut rgba,
            320,
            220,
            [100.0, 100.0, 400.0, 300.0],
            Some(&snap),
            Some(0.45),
        );
        assert_ne!(
            rgba, before_rgba,
            "completion animation must render onto RGBA frame"
        );
    }

    #[test]
    fn completion_progress_bounds_duration() {
        let start = Instant::now();
        assert!(completion_progress(start, start).is_some());
        assert!(
            completion_progress(
                start,
                start + std::time::Duration::from_millis(COMPLETION_DURATION_MS + 1)
            )
            .is_none()
        );
    }

    #[test]
    fn app_icon_badge_renders_into_phase_pill_on_rgb_frame() {
        let win = "cgwindow:live-hud-icon-1";
        let rgba = [240, 80, 30, 255].repeat(32 * 32);
        let badge = AppIconBadge::from_rgba(32, 32, rgba, "WorkBuddy").unwrap();
        register_app_icon(win, 7777, badge);
        let snap = snapshot_for_window(win, 7777).expect("icon-only telemetry snapshot");
        assert!(snap.app_icon.is_some());

        let mut with_icon = vec![20u8; 400 * 300 * 3];
        let mut without_icon = with_icon.clone();
        composite_on_rgb(
            &mut with_icon,
            400,
            300,
            [0.0, 0.0, 400.0, 300.0],
            Some(&snap),
            None,
        );
        composite_on_rgb(
            &mut without_icon,
            400,
            300,
            [0.0, 0.0, 400.0, 300.0],
            None,
            None,
        );
        assert_ne!(
            with_icon, without_icon,
            "icon badge + app label must render visibly onto Live HUD phase pill"
        );
    }

    #[test]
    fn api_key_and_secret_prefixes_redact_even_without_field_hint() {
        for secret in [
            "sk-live-99887766",
            "ghp_1234567890ab",
            "AKIAIOSFODNN7EXAMPLE",
        ] {
            let (preview, redacted) = sanitize_typed_text(secret, None);
            assert!(redacted, "must redact {secret}");
            assert_eq!(preview, "•••••• PROTECTED");
        }
        let (plain, redacted) = sanitize_typed_text("Live-HUD-Verified", None);
        assert!(!redacted);
        assert_eq!(plain, "Live-HUD-Verified");
    }
}
