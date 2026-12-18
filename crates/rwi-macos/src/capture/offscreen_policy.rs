//! Fail-closed ScreenCaptureKit target policy (`RWI-TICKET-20261216-001`,
//! `AUDIT-20261216-001`): no offscreen or unproven-on-screen window may reach
//! SCContentFilter creation or SCScreenshotManager capture.
//!
//! The upstream macOS 27.3 regression shows that capturing a logical offscreen
//! `NSAlert` can change physical pointer routing from `_NSAlertPanel` to
//! `_NSGlassEffectWindow`. RWI therefore never enumerates offscreen shareable
//! windows, checks the exact `SCWindow.isOnScreen` immediately before building a
//! filter, and rejects every target whose CG on-screen inventory match or SCK
//! on-screen flag is false. No full-screen, same-ID, substitute-window, raise,
//! focus, layer or input fallback exists here.
use rwi_core::{Result, fault};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxWindowSurface {
    Sheet,
    DialogOrAlert,
    MenuOrPopover,
    OrdinaryWindow,
    Unknown,
}

impl AxWindowSurface {
    pub(crate) fn classify(role: Option<&str>, subrole: Option<&str>) -> Self {
        let values = [role, subrole].into_iter().flatten();
        for value in values.clone() {
            if matches!(value, "AXSheet") {
                return Self::Sheet;
            }
        }
        for value in values.clone() {
            if matches!(
                value,
                "AXDialog" | "AXSystemDialog" | "AXAlert" | "AXSystemAlert" | "AXFloatingWindow"
            ) {
                return Self::DialogOrAlert;
            }
        }
        if values.clone().any(|v| matches!(v, "AXMenu" | "AXPopover")) {
            return Self::MenuOrPopover;
        }
        if role == Some("AXWindow") {
            return match subrole {
                None | Some("") | Some("AXStandardWindow") => Self::OrdinaryWindow,
                _ => Self::Unknown,
            };
        }
        Self::Unknown
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sheet => "ax_sheet",
            Self::DialogOrAlert => "ax_dialog_or_alert",
            Self::MenuOrPopover => "ax_menu_or_popover",
            Self::OrdinaryWindow => "ordinary_window",
            Self::Unknown => "unknown",
        }
    }

    fn is_modal_or_logical_panel(self) -> bool {
        !matches!(self, Self::OrdinaryWindow)
    }

    pub(crate) fn is_sheet(self) -> bool {
        matches!(self, Self::Sheet)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CaptureTargetPolicy {
    pub on_screen_inventory_match: bool,
    pub ax_surface: AxWindowSurface,
}

impl CaptureTargetPolicy {
    #[cfg(test)]
    pub(crate) const fn on_screen(ax_surface: AxWindowSurface) -> Self {
        Self {
            on_screen_inventory_match: true,
            ax_surface,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CaptureTargetFacts {
    pub window: u32,
    pub pid: u32,
    pub on_screen_inventory_match: bool,
    /// `None` means the caller is rejecting from the CG inventory before SCK
    /// has been queried; `Some(false)` means SCK explicitly reports offscreen.
    pub sck_is_on_screen: Option<bool>,
    pub ax_surface: AxWindowSurface,
}

/// Prevent offscreen enumeration entirely; every shareable-content query requests
/// on-screen windows only and the exact SCWindow is additionally checked.
pub(super) fn onscreen_only() -> bool {
    true
}

pub(crate) fn require_capture_safe(facts: CaptureTargetFacts) -> Result<()> {
    let on_screen =
        facts.on_screen_inventory_match && !matches!(facts.sck_is_on_screen, Some(false));
    if on_screen {
        return Ok(());
    }
    let code = if facts.ax_surface.is_modal_or_logical_panel() {
        "visual_capture_offscreen_modal_unsafe"
    } else {
        "visual_capture_offscreen_unsafe"
    };
    let mut error = fault(
        code,
        "Off-screen or unproven-on-screen window capture is skipped before SCContentFilter creation; no filter, stream, capture fallback, raise, focus or input is attempted.",
    );
    error.diagnostic = Some(Box::new(serde_json::json!({
        "window": facts.window,
        "pid": facts.pid,
        "on_screen_inventory_match": facts.on_screen_inventory_match,
        "sck_is_on_screen": facts.sck_is_on_screen,
        "ax_window_surface": facts.ax_surface.name(),
        "capture_attempted": false,
        "filter_created": false,
        "input_authority": false,
        "replay_allowed": false,
        "required_action": "none; AX-only observation can continue without pixels",
    })));
    Err(error)
}

/// Single injectable gate used by the native callback immediately before any
/// `SCContentFilter` allocation/capture call. Unit tests count closure calls to
/// prove the filter/capture stage is never entered for an offscreen target.
pub(crate) fn with_safe_capture<T>(
    facts: CaptureTargetFacts,
    run: impl FnOnce() -> Result<T>,
) -> Result<T> {
    require_capture_safe(facts)?;
    run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(
        on_screen_inventory_match: bool,
        sck_is_on_screen: Option<bool>,
        ax_surface: AxWindowSurface,
    ) -> CaptureTargetFacts {
        CaptureTargetFacts {
            window: 4242,
            pid: 987,
            on_screen_inventory_match,
            sck_is_on_screen,
            ax_surface,
        }
    }

    #[test]
    fn classifies_ax_roles_and_subroles_conservatively() {
        assert_eq!(
            AxWindowSurface::classify(Some("AXSheet"), None),
            AxWindowSurface::Sheet
        );
        assert_eq!(
            AxWindowSurface::classify(Some("AXWindow"), Some("AXDialog")),
            AxWindowSurface::DialogOrAlert
        );
        assert_eq!(
            AxWindowSurface::classify(Some("AXWindow"), Some("AXSheet")),
            AxWindowSurface::Sheet
        );
        assert_eq!(
            AxWindowSurface::classify(Some("AXSystemAlert"), None),
            AxWindowSurface::DialogOrAlert
        );
        assert_eq!(
            AxWindowSurface::classify(Some("AXWindow"), Some("AXStandardWindow")),
            AxWindowSurface::OrdinaryWindow
        );
        assert_eq!(
            AxWindowSurface::classify(Some("AXWindow"), None),
            AxWindowSurface::OrdinaryWindow
        );
        assert_eq!(
            AxWindowSurface::classify(Some("AXWindow"), Some("AXUnknown")),
            AxWindowSurface::Unknown
        );
        assert_eq!(
            AxWindowSurface::classify(Some("AXMenu"), None),
            AxWindowSurface::MenuOrPopover
        );
        assert_eq!(
            AxWindowSurface::classify(None, None),
            AxWindowSurface::Unknown
        );
    }

    #[test]
    fn offscreen_alert_never_reaches_filter_or_capture_stage() {
        let mut filter_calls = 0;
        let mut capture_calls = 0;
        let error = with_safe_capture(
            facts(false, Some(false), AxWindowSurface::DialogOrAlert),
            || {
                filter_calls += 1;
                capture_calls += 1;
                Ok(())
            },
        )
        .unwrap_err();
        assert_eq!(error.code, "visual_capture_offscreen_modal_unsafe");
        assert_eq!(filter_calls, 0);
        assert_eq!(capture_calls, 0);
        let diagnostic = error.diagnostic.unwrap();
        assert_eq!(diagnostic["window"], 4242);
        assert_eq!(diagnostic["pid"], 987);
        assert_eq!(diagnostic["capture_attempted"], false);
        assert_eq!(diagnostic["filter_created"], false);
        assert_eq!(diagnostic["input_authority"], false);
        assert_eq!(diagnostic["replay_allowed"], false);
        assert_eq!(diagnostic["ax_window_surface"], "ax_dialog_or_alert");
    }

    #[test]
    fn either_cg_inventory_miss_or_sck_offscreen_rejects() {
        for (inventory, sck) in [(false, Some(true)), (true, Some(false)), (false, None)] {
            let mut calls = 0;
            let error = with_safe_capture(
                facts(inventory, sck, AxWindowSurface::OrdinaryWindow),
                || {
                    calls += 1;
                    Ok(())
                },
            )
            .unwrap_err();
            assert_eq!(error.code, "visual_capture_offscreen_unsafe");
            assert_eq!(calls, 0);
        }
    }

    #[test]
    fn ordinary_on_screen_window_and_on_screen_sheet_still_capture() {
        for surface in [AxWindowSurface::OrdinaryWindow, AxWindowSurface::Sheet] {
            let mut filter_calls = 0;
            let mut capture_calls = 0;
            let value = with_safe_capture(facts(true, Some(true), surface), || {
                filter_calls += 1;
                capture_calls += 1;
                Ok(7)
            })
            .unwrap();
            assert_eq!(value, 7);
            assert_eq!(filter_calls, 1);
            assert_eq!(capture_calls, 1);
        }
        assert!(onscreen_only());
    }

    #[test]
    fn native_capture_checks_sck_on_screen_before_filter_creation_and_visual_prechecks() {
        let source = include_str!("../capture.rs");
        let on_screen = source
            .find("msg_send![selected, isOnScreen]")
            .expect("exact SCWindow isOnScreen read");
        let gate = source
            .find("with_safe_capture")
            .expect("pre-filter capture gate");
        let filter = source
            .find("build_sheet_filter")
            .expect("sheet/filter path");
        let screenshot = source
            .find("captureScreenshotWithFilter")
            .expect("screenshot capture call");
        assert!(on_screen < gate);
        assert!(gate < filter);
        assert!(gate < screenshot);
        assert!(source.contains("Bool::from(offscreen_policy::onscreen_only())"));
        let visual = include_str!("../native/visual.rs");
        assert!(visual.contains("require_capture_safe"));
        assert!(visual.contains("cached_or_probe_ax_surface(before.rect)"));
    }
}
