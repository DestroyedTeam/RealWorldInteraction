//! Positive exact-window facts for a bounded read-only AX relay.
use super::*;

pub(super) struct RelayFacts<'a> {
    pub(super) native_type: bool,
    pub(super) pid: Option<u32>,
    pub(super) window: Option<u32>,
    pub(super) rect: Option<Rect>,
    pub(super) role: Option<&'a str>,
}

pub(super) fn exact_relay_matches(
    pid: u32,
    window: u32,
    expected: Rect,
    facts: RelayFacts<'_>,
) -> bool {
    facts.native_type
        && facts.pid == Some(pid)
        && facts.window == Some(window)
        && facts.rect.is_some_and(|r| r.same(expected))
        && matches!(facts.role, Some("AXWindow" | "AXSheet"))
}

/// Match an `application.AXChildren` candidate either with full onscreen rect verification
/// (`expected == Some(rect)`, accepting `AXWindow | AXSheet`) or exact minimized-compatible
/// window identity (`expected == None`, strictly `AXWindow` with matching PID and `CGWindowID`,
/// used by `resolve_exact_ax_window` for `window_state` / `resize_window`; `AUDIT-20261214-011` P1-2).
pub(super) fn exact_window_child_matches(
    pid: u32,
    window: u32,
    expected: Option<Rect>,
    facts: RelayFacts<'_>,
) -> bool {
    match expected {
        Some(rect) => exact_relay_matches(pid, window, rect, facts),
        None => {
            facts.native_type
                && facts.pid == Some(pid)
                && facts.window == Some(window)
                && facts.role == Some("AXWindow")
        }
    }
}

/// A focused element from another provider cannot introduce a top-level object.
pub(super) fn focused_provider_matches(pid: u32, native_type: bool, observed: Option<u32>) -> bool {
    native_type && observed == Some(pid)
}

/// Only one read-only AXWindows messaging failure with no positive alias may
/// get a separately bounded inventory read. Never retry a mutation or resolve
/// an ambiguous alias by selecting another surface.
pub(super) fn inventory_retry_allowed(error: &rwi_core::Fault, aliases: usize) -> bool {
    aliases == 0 && ffi::observation_read_can_settle(error)
}

/// Exclusion, cooperative cancellation, operation deadline/finishing, and lease expiry
/// errors must propagate immediately rather than being swallowed into relay diagnostics
/// (`AUDIT-20261214-011` P1-3).
pub(super) fn relay_error_must_propagate(err: &rwi_core::Fault) -> bool {
    matches!(
        err.code.as_str(),
        "excluded_application"
            | "operation_cancelled"
            | "operation_deadline"
            | "operation_finishing"
            | "lease_expired_during_dispatch"
    )
}

const APP_CHILDREN_RELAY_MAX: usize = 64;
const APP_CHILDREN_RELAY_BUDGET: Duration = Duration::from_millis(500);

pub(super) struct RelayTarget {
    pub(super) pid: u32,
    pub(super) window: u32,
    pub(super) expected: Option<Rect>,
}

pub(super) struct OwnedRelayFacts {
    pub(super) native_type: bool,
    pub(super) pid: Option<u32>,
    pub(super) window: Option<u32>,
    pub(super) rect: Option<Rect>,
    pub(super) role: Option<String>,
}

/// Pure, bounded, fail-closed selector for `application.AXChildren` secondary-window
/// recovery when `AXWindows` returns `AXError -25204` in a multi-window process
/// (`RWI-TICKET-20261214-008` BUG-C3B-02, `AUDIT-20261214-011` P1-2). Enforces
/// zero-WeChat pre-check BEFORE reading any child, bounded child count, per-child
/// cancellation & deadline checks, exact identity matching, and deduplicated
/// uniqueness (0 or >=2 distinct matches fail closed).
pub(super) fn select_app_children_relay_candidate<K: PartialEq>(
    process_allowed: bool,
    target: RelayTarget,
    children: impl IntoIterator<Item = K>,
    mut read_facts: impl FnMut(&K) -> Result<OwnedRelayFacts>,
    mut checkpoint: impl FnMut() -> Result<()>,
    mut elapsed: impl FnMut() -> Duration,
) -> Result<K> {
    if !process_allowed {
        return Err(fault(
            "excluded_application",
            "Target process is excluded from accessibility relay; no AXChildren read performed.",
        ));
    }
    let mut candidates: Vec<K> = Vec::new();
    for child in children.into_iter().take(APP_CHILDREN_RELAY_MAX) {
        checkpoint()?;
        if elapsed() >= APP_CHILDREN_RELAY_BUDGET {
            return Err(fault(
                "ax_app_children_relay_budget",
                "Application AXChildren relay budget exhausted; no window selection.",
            ));
        }
        let facts = read_facts(&child)?;
        if exact_window_child_matches(
            target.pid,
            target.window,
            target.expected,
            RelayFacts {
                native_type: facts.native_type,
                pid: facts.pid,
                window: facts.window,
                rect: facts.rect,
                role: facts.role.as_deref(),
            },
        ) && !candidates.iter().any(|prior| prior == &child)
        {
            candidates.push(child);
        }
    }
    match candidates.len() {
        1 => Ok(candidates.remove(0)),
        0 => Err(fault(
            "ax_app_children_relay_no_exact_window",
            "Bounded application AXChildren has no exact matching native window; no sibling or geometry substitution.",
        )),
        _ => Err(fault(
            "ax_app_children_relay_ambiguous",
            "Multiple distinct application AXChildren match the pinned window identity and bounds; fail closed.",
        )),
    }
}

pub(super) fn classify_app_children_relay_outcome<T>(
    result: Result<T>,
    note: &mut serde_json::Value,
) -> Result<Option<T>> {
    match result {
        Ok(candidate) => {
            note["route"] =
                serde_json::json!("bounded_exact_AXChildren_read_after_window_list_failure");
            note["resolved_attribute"] = serde_json::json!("AXChildren");
            note["candidate_count"] = serde_json::json!(1);
            Ok(Some(candidate))
        }
        Err(err) if relay_error_must_propagate(&err) => Err(err),
        Err(err) => {
            note["app_children_relay_error"] = serde_json::json!(err);
            Ok(None)
        }
    }
}

struct CfEq(Cf);
impl PartialEq for CfEq {
    fn eq(&self, other: &Self) -> bool {
        unsafe { ffi::CFEqual(self.0.0, other.0.0) != 0 }
    }
}

impl NativeMac {
    fn exact_app_children_relay_inner(&self, expected: Option<Rect>) -> Result<Cf> {
        let started = Instant::now();
        operation::checkpoint("macos_ax_app_children_relay")?;
        let (owner_name, title) = match expected {
            Some(_) => {
                let record = self.window_record()?;
                (record.owner_name, record.title)
            }
            None => crate::native::exact_window_inventory(self.window)
                .ok()
                .and_then(|inv| {
                    inv.windows
                        .into_iter()
                        .find(|w| w.id == self.window)
                        .map(|w| (w.owner_name, w.title))
                })
                .unwrap_or((None, None)),
        };
        let allowed = super::chromium_ax::process_not_excluded_five_field(
            self.pid,
            owner_name.as_deref(),
            title.as_deref(),
        );
        if !allowed {
            return Err(fault(
                "excluded_application",
                "Target process is excluded from accessibility relay; no AXChildren read performed.",
            ));
        }
        let application = unsafe { Cf::owned(ffi::AXUIElementCreateApplication(self.pid as i32))? };
        let status = unsafe { ffi::AXUIElementSetMessagingTimeout(application.0, 0.25) };
        if status != 0 {
            return Err(fault(
                "ax_app_children_timeout_unavailable",
                "Cannot set the bounded application AXChildren read timeout.",
            ));
        }
        let value = application.attr("AXChildren")?;
        let children = unsafe { ffi::array(value.0, APP_CHILDREN_RELAY_MAX)? };
        let selected = select_app_children_relay_candidate(
            allowed,
            RelayTarget {
                pid: self.pid,
                window: self.window,
                expected,
            },
            children.into_iter().map(CfEq),
            |child| {
                let native_type =
                    unsafe { ffi::CFGetTypeID(child.0.0) == ffi::AXUIElementGetTypeID() };
                if !native_type {
                    return Ok(OwnedRelayFacts {
                        native_type: false,
                        pid: None,
                        window: None,
                        rect: None,
                        role: None,
                    });
                }
                let code = unsafe { ffi::AXUIElementSetMessagingTimeout(child.0.0, 0.05) };
                if code != 0 {
                    return Err(fault(
                        "ax_app_children_timeout_unavailable",
                        "Cannot bound candidate AXChildren reads.",
                    ));
                }
                // Local in-process PID check before any AX IPC (`AUDIT-20261214-011` P3-1):
                // foreign-PID children emit zero `_AXUIElementGetWindow`/`AXRole` IPC.
                let child_pid = child.0.pid().ok();
                if child_pid != Some(self.pid) {
                    return Ok(OwnedRelayFacts {
                        native_type: true,
                        pid: child_pid,
                        window: None,
                        rect: None,
                        role: None,
                    });
                }
                let id = ffi::window_number_for_ax_element(&child.0);
                if id != Some(self.window) {
                    return Ok(OwnedRelayFacts {
                        native_type: true,
                        pid: child_pid,
                        window: id,
                        rect: None,
                        role: None,
                    });
                }
                let role = child.0.attr("AXRole").ok().and_then(|v| v.string().ok());
                let rect = if expected.is_some() {
                    ax_rect(&child.0).ok()
                } else {
                    None
                };
                Ok(OwnedRelayFacts {
                    native_type: true,
                    pid: child_pid,
                    window: id,
                    rect,
                    role,
                })
            },
            || operation::checkpoint("macos_ax_app_children_relay_candidate"),
            || started.elapsed(),
        )?;
        Ok(selected.0)
    }

    /// Bounded, fail-closed `application.AXChildren` secondary-window relay when
    /// `AXWindows` returns `AXError -25204` and `AXFocusedWindow`/`AXMainWindow`
    /// point to a frontmost sibling window (`RWI-TICKET-20261214-008` BUG-C3B-02).
    pub(super) fn exact_app_children_relay(&self, expected: Rect) -> Result<Cf> {
        self.exact_app_children_relay_inner(Some(expected))
    }

    /// Minimized-window-compatible `application.AXChildren` exact `AXWindow` relay
    /// for `resolve_exact_ax_window` (`window_state` / `resize_window`; `AUDIT-20261214-011` P1-2).
    pub(super) fn exact_app_children_window_relay(&self) -> Result<Cf> {
        self.exact_app_children_relay_inner(None)
    }

    pub(super) fn try_app_children_relay_with_note(
        &self,
        expected: Rect,
        note: &mut serde_json::Value,
    ) -> Result<Option<Cf>> {
        note["app_children_relay_attempted"] = serde_json::json!(true);
        classify_app_children_relay_outcome(self.exact_app_children_relay(expected), note)
    }
}

#[cfg(test)]
#[path = "exact_relay_tests.rs"]
mod tests;
