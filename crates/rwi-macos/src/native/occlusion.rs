//! Read-only CoreGraphics z-order occlusion and system-modal diagnostics.
//! Never captures foreign pixels, activates windows, or creates input authority.
use super::*;
use serde::Serialize;
use serde_json::{Value, json};

const MAX_OCCLUDING_WINDOWS: usize = 5;
const MAX_TOP_WINDOWS: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OnScreenWindow {
    pub id: u32,
    pub pid: u32,
    pub owner_name: Option<String>,
    pub title: Option<String>,
    pub layer: i64,
    pub alpha: f64,
    pub rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InterruptionClass {
    OrdinaryAppInterruption,
    DismissibleOsDialog,
    ProtectedSecurityModal,
}

impl InterruptionClass {
    pub(crate) fn requires_human_action(self) -> bool {
        matches!(self, Self::ProtectedSecurityModal)
    }
    pub(crate) fn recommended_action(self) -> &'static str {
        match self {
            Self::ProtectedSecurityModal => "escalate_to_human_and_wait",
            Self::DismissibleOsDialog => "inspect_or_dismiss_dialog",
            Self::OrdinaryAppInterruption => "inspect_dismiss_or_reclaim_foreground",
        }
    }
    fn rank(self) -> u8 {
        match self {
            Self::OrdinaryAppInterruption => 1,
            Self::DismissibleOsDialog => 2,
            Self::ProtectedSecurityModal => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct OccludingWindow {
    pub window: String,
    pub pid: u32,
    pub owner_name: Option<String>,
    pub title: Option<String>,
    pub layer: i64,
    pub same_pid: bool,
    pub bounds: [f64; 4],
    pub overlap_bounds: [f64; 4],
    pub overlap_ratio: f64,
    pub system_modal_likely: bool,
    pub interruption_class: InterruptionClass,
    pub requires_human_action: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OcclusionSummary {
    pub window_occluded: bool,
    pub occluding_windows: Vec<OccludingWindow>,
    pub total_occluding_windows: usize,
    pub system_modal_present: bool,
    pub primary_interruption: Option<InterruptionClass>,
}

impl OcclusionSummary {
    pub(crate) fn apply_to(&self, target: &mut Value) {
        let Some(object) = target.as_object_mut() else {
            return;
        };
        object.insert("window_occluded".into(), json!(self.window_occluded));
        object.insert("occluding_windows".into(), json!(self.occluding_windows));
        if self.window_occluded {
            object.insert(
                "occluding_windows_total".into(),
                json!(self.total_occluding_windows),
            );
            object.insert(
                "system_modal_present".into(),
                json!(self.system_modal_present),
            );
            if let Some(primary) = self.primary_interruption {
                object.insert(
                    "interruption".into(),
                    json!({
                        "primary_class": primary,
                        "requires_human_action": primary.requires_human_action(),
                        "recommended_action": primary.recommended_action(),
                        "top_interrupter": self.occluding_windows.first(),
                    }),
                );
            }
        }
    }
}

pub(crate) fn on_screen_windows() -> Result<Vec<OnScreenWindow>> {
    let _call = operation::native_call("macos_window_z_order_inventory")?;
    unsafe {
        // kCGWindowListOptionOnScreenOnly (1) | kCGWindowListExcludeDesktopElements (16)
        // CoreGraphics returns windows in front-to-back compositor order.
        let array = Cf::owned(ffi::CGWindowListCopyWindowInfo(1 | 16, 0))?;
        let rows = ffi::array(array.0, 2048)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let number = ffi::number(ffi::field(row.0, "kCGWindowNumber"));
            let pid = ffi::number(ffi::field(row.0, "kCGWindowOwnerPID"));
            let mut rect = CGRect::new(
                &CGPoint::new(0.0, 0.0),
                &core_graphics::geometry::CGSize::new(0.0, 0.0),
            );
            let bounds = ffi::field(row.0, "kCGWindowBounds");
            if bounds.is_null()
                || ffi::CGRectMakeWithDictionaryRepresentation(bounds, &mut rect) == 0
            {
                continue;
            }
            if let (Some(id), Some(pid)) = (number, pid)
                && (1..=i64::from(u32::MAX)).contains(&id)
                && (1..=i64::from(i32::MAX)).contains(&pid)
            {
                out.push(OnScreenWindow {
                    id: id as u32,
                    pid: pid as u32,
                    owner_name: ffi::string(ffi::field(row.0, "kCGWindowOwnerName")).ok(),
                    title: ffi::string(ffi::field(row.0, "kCGWindowName")).ok(),
                    layer: ffi::number(ffi::field(row.0, "kCGWindowLayer")).unwrap_or(0),
                    alpha: ffi::real(ffi::field(row.0, "kCGWindowAlpha")).unwrap_or(1.0),
                    rect: Rect {
                        x: rect.origin.x,
                        y: rect.origin.y,
                        w: rect.size.width,
                        h: rect.size.height,
                    },
                });
            }
        }
        Ok(out)
    }
}

fn is_ignored_chrome(row: &OnScreenWindow, self_pid: u32) -> bool {
    if !row.rect.valid() || row.alpha <= 0.01 || row.layer < 0 {
        return true;
    }
    if row.owner_name.as_deref() == Some("Window Server") {
        return true;
    }
    // Thin top-of-screen macOS menu bar & status items sit at layer 25.
    if row.layer == 25 && row.rect.h <= 44.0 && row.rect.y <= 2.0 {
        return true;
    }
    // Exclude this agent's own floating visual-feedback/live overlay panels.
    if row.pid == self_pid && row.layer > 0 {
        return true;
    }
    false
}

pub(crate) fn classify_interruption(
    row: &OnScreenWindow,
    target_pid: Option<u32>,
    overlap_size: Option<[f64; 2]>,
) -> InterruptionClass {
    if matches!(
        row.owner_name.as_deref(),
        Some(
            "SecurityAgent"
                | "universalAccessAuthWarn"
                | "AuthorizationHost"
                | "TCC"
                | "CoreAuthUI"
                | "Keychain Circle Notification"
                | "UserNotificationCenter"
        )
    ) {
        return InterruptionClass::ProtectedSecurityModal;
    }
    if matches!(
        row.owner_name.as_deref(),
        Some(
            "CoreServicesUIAgent"
                | "NotificationCenter"
                | "Notification Centre"
                | "FollowUpUI"
                | "Problem Reporter"
                | "Open and Save Panel Service"
        )
    ) {
        return InterruptionClass::DismissibleOsDialog;
    }
    let foreign = target_pid.is_none_or(|pid| row.pid != pid);
    let [w, h] = overlap_size.unwrap_or([row.rect.w, row.rect.h]);
    if foreign && row.layer >= 8 && w >= 120.0 && h >= 60.0 {
        return InterruptionClass::DismissibleOsDialog;
    }
    InterruptionClass::OrdinaryAppInterruption
}

pub(crate) fn analyze_occlusion(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
    rows: &[OnScreenWindow],
    self_pid: u32,
) -> Option<OcclusionSummary> {
    if !target_rect.valid() {
        return None;
    }
    let target_index = rows
        .iter()
        .position(|row| row.id == target_id && row.pid == target_pid)?;
    let target_area = target_rect.w * target_rect.h;
    if !target_area.is_finite() || target_area <= 0.0 {
        return None;
    }
    let mut occluding_windows = Vec::new();
    let mut total_occluding_windows = 0usize;
    let mut system_modal_present = false;
    let mut primary_interruption: Option<InterruptionClass> = None;
    for row in &rows[..target_index] {
        if is_ignored_chrome(row, self_pid) {
            continue;
        }
        let Some(overlap) = target_rect.intersect(row.rect) else {
            continue;
        };
        if overlap.w < 1.0 || overlap.h < 1.0 {
            continue;
        }
        total_occluding_windows += 1;
        let interruption_class =
            classify_interruption(row, Some(target_pid), Some([overlap.w, overlap.h]));
        let system_modal_likely = !matches!(
            interruption_class,
            InterruptionClass::OrdinaryAppInterruption
        );
        system_modal_present |= system_modal_likely;
        if primary_interruption.is_none_or(|cur| interruption_class.rank() > cur.rank()) {
            primary_interruption = Some(interruption_class);
        }
        if occluding_windows.len() < MAX_OCCLUDING_WINDOWS {
            let ratio = ((overlap.w * overlap.h) / target_area).clamp(0.0, 1.0);
            let overlap_ratio = (ratio * 10_000.0).round() / 10_000.0;
            occluding_windows.push(OccludingWindow {
                window: format!("cgwindow:{}", row.id),
                pid: row.pid,
                owner_name: row.owner_name.clone(),
                title: row.title.clone(),
                layer: row.layer,
                same_pid: row.pid == target_pid,
                bounds: [row.rect.x, row.rect.y, row.rect.w, row.rect.h],
                overlap_bounds: [overlap.x, overlap.y, overlap.w, overlap.h],
                overlap_ratio,
                system_modal_likely,
                interruption_class,
                requires_human_action: interruption_class.requires_human_action(),
            });
        }
    }
    Some(OcclusionSummary {
        window_occluded: total_occluding_windows > 0,
        occluding_windows,
        total_occluding_windows,
        system_modal_present,
        primary_interruption,
    })
}

pub(crate) fn analyze_top_windows(rows: &[OnScreenWindow], self_pid: u32) -> Vec<Value> {
    rows.iter()
        .filter(|row| !is_ignored_chrome(row, self_pid) && row.rect.w >= 40.0 && row.rect.h >= 24.0)
        .take(MAX_TOP_WINDOWS)
        .map(|row| {
            let class = classify_interruption(row, None, None);
            let modal = !matches!(class, InterruptionClass::OrdinaryAppInterruption);
            json!({
                "window": format!("cgwindow:{}", row.id),
                "pid": row.pid,
                "owner_name": row.owner_name,
                "title": row.title,
                "layer": row.layer,
                "bounds": [row.rect.x, row.rect.y, row.rect.w, row.rect.h],
                "system_modal_likely": modal,
                "interruption_class": class,
                "requires_human_action": class.requires_human_action(),
                "recommended_action": class.recommended_action(),
            })
        })
        .collect()
}

pub(crate) fn inspect_window(
    target_id: u32,
    target_pid: u32,
    target_rect: Rect,
) -> Option<OcclusionSummary> {
    let rows = on_screen_windows().ok()?;
    analyze_occlusion(
        target_id,
        target_pid,
        target_rect,
        &rows,
        std::process::id(),
    )
}

pub(crate) fn foreground_failure_diagnostics(error: &Fault) -> Value {
    let top_windows = on_screen_windows()
        .map(|rows| analyze_top_windows(&rows, std::process::id()))
        .unwrap_or_default();
    let system_modal_present = top_windows
        .iter()
        .any(|row| row["system_modal_likely"] == true);
    json!({
        "error_code": error.code,
        "message": error.next_step,
        "system_modal_present": system_modal_present,
        "top_on_screen_windows": top_windows,
        "read_only": true,
        "input_authority_granted": false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        id: u32,
        pid: u32,
        owner: Option<&str>,
        title: Option<&str>,
        layer: i64,
        rect: Rect,
    ) -> OnScreenWindow {
        OnScreenWindow {
            id,
            pid,
            owner_name: owner.map(str::to_owned),
            title: title.map(str::to_owned),
            layer,
            alpha: 1.0,
            rect,
        }
    }

    #[test]
    fn z_order_occlusion_detects_system_modal_and_ignores_windows_behind_target() {
        let target = Rect {
            x: 100.0,
            y: 100.0,
            w: 1000.0,
            h: 800.0,
        };
        let rows = vec![
            // Menu bar chrome at layer 25 should be ignored.
            row(
                1,
                10,
                Some("Control Center"),
                None,
                25,
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1512.0,
                    h: 32.0,
                },
            ),
            // Self agent overlay dot should be ignored.
            row(
                2,
                999,
                Some("RWI Agent"),
                Some("Pointer Feedback"),
                1000,
                Rect {
                    x: 200.0,
                    y: 200.0,
                    w: 24.0,
                    h: 24.0,
                },
            ),
            // macOS Local Network / TCC modal floating above target.
            row(
                7414,
                1505,
                Some("UserNotificationCenter"),
                Some("Notification"),
                1000,
                Rect {
                    x: 400.0,
                    y: 300.0,
                    w: 300.0,
                    h: 200.0,
                },
            ),
            // Disjoint window above target should not count.
            row(
                50,
                200,
                Some("Finder"),
                Some("Desktop"),
                0,
                Rect {
                    x: 1200.0,
                    y: 100.0,
                    w: 300.0,
                    h: 300.0,
                },
            ),
            // Target window itself.
            row(100, 500, Some("Krita"), Some("canvas.png"), 0, target),
            // Overlapping window BEHIND target must be ignored.
            row(
                200,
                600,
                Some("Safari"),
                Some("Behind"),
                0,
                Rect {
                    x: 150.0,
                    y: 150.0,
                    w: 800.0,
                    h: 600.0,
                },
            ),
        ];
        let summary = analyze_occlusion(100, 500, target, &rows, 999).unwrap();
        assert!(summary.window_occluded);
        assert!(summary.system_modal_present);
        assert_eq!(summary.total_occluding_windows, 1);
        assert_eq!(summary.occluding_windows.len(), 1);
        let modal = &summary.occluding_windows[0];
        assert_eq!(modal.window, "cgwindow:7414");
        assert_eq!(modal.pid, 1505);
        assert_eq!(modal.owner_name.as_deref(), Some("UserNotificationCenter"));
        assert!(modal.system_modal_likely);
        assert_eq!(
            modal.interruption_class,
            InterruptionClass::ProtectedSecurityModal
        );
        assert!(modal.requires_human_action);
        assert!(!modal.same_pid);
        assert_eq!(modal.overlap_bounds, [400.0, 300.0, 300.0, 200.0]);
        assert!((modal.overlap_ratio - 0.075).abs() < 1e-6);
    }

    #[test]
    fn missing_target_returns_none_instead_of_claiming_unoccluded() {
        let target = Rect {
            x: 0.0,
            y: 0.0,
            w: 500.0,
            h: 400.0,
        };
        let rows = vec![row(1, 10, Some("Finder"), None, 0, target)];
        assert!(analyze_occlusion(999, 500, target, &rows, 1).is_none());
    }

    #[test]
    fn unoccluded_target_and_cap_of_five_occluders_work_cleanly() {
        let target = Rect {
            x: 0.0,
            y: 0.0,
            w: 500.0,
            h: 400.0,
        };
        let clean = analyze_occlusion(
            10,
            50,
            target,
            &[row(10, 50, Some("Krita"), None, 0, target)],
            1,
        )
        .unwrap();
        assert!(!clean.window_occluded);
        assert!(!clean.system_modal_present);
        assert!(clean.occluding_windows.is_empty());

        let mut stacked: Vec<_> = (1..=8)
            .map(|i| {
                row(
                    i,
                    100 + i,
                    Some("App"),
                    Some("Over"),
                    0,
                    Rect {
                        x: 10.0,
                        y: 10.0,
                        w: 100.0,
                        h: 100.0,
                    },
                )
            })
            .collect();
        stacked.push(row(99, 50, Some("Krita"), None, 0, target));
        let crowded = analyze_occlusion(99, 50, target, &stacked, 1).unwrap();
        assert!(crowded.window_occluded);
        assert_eq!(crowded.total_occluding_windows, 8);
        assert_eq!(crowded.occluding_windows.len(), MAX_OCCLUDING_WINDOWS);
    }

    #[test]
    fn top_windows_surfaces_security_agent_for_foreground_diagnostics() {
        let rows = vec![
            row(
                1,
                10,
                Some("Window Server"),
                None,
                0,
                Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 1512.0,
                    h: 982.0,
                },
            ),
            row(
                7414,
                1505,
                Some("SecurityAgent"),
                Some("Authentication"),
                1000,
                Rect {
                    x: 400.0,
                    y: 300.0,
                    w: 420.0,
                    h: 220.0,
                },
            ),
            row(
                100,
                500,
                Some("Photoshop"),
                Some("Doc"),
                0,
                Rect {
                    x: 50.0,
                    y: 50.0,
                    w: 1200.0,
                    h: 800.0,
                },
            ),
        ];
        let top = analyze_top_windows(&rows, 999);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0]["owner_name"], "SecurityAgent");
        assert_eq!(top[0]["system_modal_likely"], true);
        assert_eq!(top[0]["interruption_class"], "protected_security_modal");
        assert_eq!(top[0]["requires_human_action"], true);
        assert_eq!(top[1]["owner_name"], "Photoshop");
        assert_eq!(top[1]["system_modal_likely"], false);
        assert_eq!(top[1]["interruption_class"], "ordinary_app_interruption");
        assert_eq!(top[1]["requires_human_action"], false);
    }
}
