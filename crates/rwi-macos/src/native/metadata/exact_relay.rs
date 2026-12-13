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

#[cfg(test)]
mod tests {
    use super::*;
    fn rect() -> Rect {
        Rect {
            x: 1800.,
            y: 24.,
            w: 660.,
            h: 552.,
        }
    }
    fn facts() -> RelayFacts<'static> {
        RelayFacts {
            native_type: true,
            pid: Some(42),
            window: Some(7),
            rect: Some(rect()),
            role: Some("AXWindow"),
        }
    }
    #[test]
    fn exact_relay_requires_all_positive_facts_not_geometry_or_pid_alone() {
        assert!(exact_relay_matches(42, 7, rect(), facts()));
        assert!(exact_relay_matches(
            42,
            7,
            rect(),
            RelayFacts {
                role: Some("AXSheet"),
                ..facts()
            }
        ));
        for candidate in [
            RelayFacts {
                native_type: false,
                ..facts()
            },
            RelayFacts {
                pid: None,
                ..facts()
            },
            RelayFacts {
                pid: Some(43),
                ..facts()
            },
            RelayFacts {
                window: None,
                ..facts()
            },
            RelayFacts {
                window: Some(8),
                ..facts()
            },
            RelayFacts {
                rect: None,
                ..facts()
            },
            RelayFacts {
                rect: Some(Rect {
                    x: rect().x + 9.,
                    ..rect()
                }),
                ..facts()
            },
            RelayFacts {
                role: None,
                ..facts()
            },
            RelayFacts {
                role: Some("AXButton"),
                ..facts()
            },
        ] {
            assert!(!exact_relay_matches(42, 7, rect(), candidate));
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

const APP_CHILDREN_RELAY_MAX: usize = 64;
const APP_CHILDREN_RELAY_BUDGET: Duration = Duration::from_millis(500);

pub(super) struct RelayTarget {
    pub(super) pid: u32,
    pub(super) window: u32,
    pub(super) expected: Rect,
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
/// (`RWI-TICKET-20261214-008` BUG-C3B-02). Enforces zero-WeChat pre-check BEFORE
/// reading any child, bounded child count, per-child cancellation & deadline checks,
/// exact `(native_type, pid, CGWindowID, rect, AXWindow|AXSheet)` matching, and
/// deduplicated uniqueness (0 or >=2 distinct matches fail closed).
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
        if exact_relay_matches(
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

struct CfEq(Cf);
impl PartialEq for CfEq {
    fn eq(&self, other: &Self) -> bool {
        unsafe { ffi::CFEqual(self.0.0, other.0.0) != 0 }
    }
}

impl NativeMac {
    /// Bounded, fail-closed `application.AXChildren` secondary-window relay when
    /// `AXWindows` returns `AXError -25204` and `AXFocusedWindow`/`AXMainWindow`
    /// point to a frontmost sibling window (`RWI-TICKET-20261214-008` BUG-C3B-02).
    pub(super) fn exact_app_children_relay(&self, expected: Rect) -> Result<Cf> {
        let started = Instant::now();
        operation::checkpoint("macos_ax_app_children_relay")?;
        let record = self.window_record()?;
        let allowed = super::chromium_ax::process_not_excluded_five_field(
            self.pid,
            record.owner_name.as_deref(),
            record.title.as_deref(),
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
                let id = ffi::window_number_for_ax_element(&child.0);
                if id != Some(self.window) {
                    return Ok(OwnedRelayFacts {
                        native_type: true,
                        pid: None,
                        window: id,
                        rect: None,
                        role: None,
                    });
                }
                let role = child.0.attr("AXRole").ok().and_then(|v| v.string().ok());
                Ok(OwnedRelayFacts {
                    native_type: true,
                    pid: child.0.pid().ok(),
                    window: id,
                    rect: ax_rect(&child.0).ok(),
                    role,
                })
            },
            || operation::checkpoint("macos_ax_app_children_relay_candidate"),
            || started.elapsed(),
        )?;
        Ok(selected.0)
    }
    pub(super) fn try_app_children_relay_with_note(
        &self,
        expected: Rect,
        note: &mut serde_json::Value,
    ) -> Result<Option<Cf>> {
        note["app_children_relay_attempted"] = serde_json::json!(true);
        match self.exact_app_children_relay(expected) {
            Ok(candidate) => {
                note["route"] =
                    serde_json::json!("bounded_exact_AXChildren_read_after_window_list_failure");
                note["resolved_attribute"] = serde_json::json!("AXChildren");
                note["candidate_count"] = serde_json::json!(1);
                Ok(Some(candidate))
            }
            Err(err) if matches!(err.code.as_str(), "excluded_application" | "cancelled") => {
                Err(err)
            }
            Err(err) => {
                note["app_children_relay_error"] = serde_json::json!(err);
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod app_children_relay_tests {
    use super::*;

    fn frame(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            w: 1280.,
            h: 800.,
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct FakeChild {
        obj: u32,
        native_type: bool,
        pid: Option<u32>,
        window: Option<u32>,
        rect: Option<Rect>,
        role: Option<&'static str>,
    }

    impl FakeChild {
        fn to_facts(self) -> OwnedRelayFacts {
            OwnedRelayFacts {
                native_type: self.native_type,
                pid: self.pid,
                window: self.window,
                rect: self.rect,
                role: self.role.map(str::to_owned),
            }
        }
    }

    #[test]
    fn multi_window_secondary_child_resolves_when_frontmost_sibling_does_not_match() {
        let target_rect = frame(1920., 40.);
        let menu_bar = FakeChild {
            obj: 1,
            native_type: true,
            pid: Some(77),
            window: None,
            rect: None,
            role: Some("AXMenuBar"),
        };
        let frontmost_sibling = FakeChild {
            obj: 2,
            native_type: true,
            pid: Some(77),
            window: Some(1001),
            rect: Some(frame(0., 40.)),
            role: Some("AXWindow"),
        };
        let secondary_target = FakeChild {
            obj: 3,
            native_type: true,
            pid: Some(77),
            window: Some(1002),
            rect: Some(target_rect),
            role: Some("AXWindow"),
        };
        let duplicate_ref = FakeChild {
            obj: 3,
            ..secondary_target
        };
        let selected = select_app_children_relay_candidate(
            true,
            RelayTarget {
                pid: 77,
                window: 1002,
                expected: target_rect,
            },
            [menu_bar, frontmost_sibling, secondary_target, duplicate_ref],
            |c| Ok(c.to_facts()),
            || Ok(()),
            || Duration::from_millis(5),
        )
        .unwrap();
        assert_eq!(selected.obj, 3);
    }

    #[test]
    fn app_children_relay_enforces_exclusion_ambiguity_budget_and_cancellation() {
        let target_rect = frame(100., 100.);
        let a = FakeChild {
            obj: 10,
            native_type: true,
            pid: Some(77),
            window: Some(1002),
            rect: Some(target_rect),
            role: Some("AXWindow"),
        };
        let b = FakeChild { obj: 11, ..a };

        let target = || RelayTarget {
            pid: 77,
            window: 1002,
            expected: target_rect,
        };

        // 1. Excluded app (WeChat/WXWork/WeCom) fails closed with ZERO child reads.
        let mut reads = 0usize;
        let err = select_app_children_relay_candidate(
            false,
            target(),
            [a],
            |c| {
                reads += 1;
                Ok(c.to_facts())
            },
            || Ok(()),
            || Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(err.code, "excluded_application");
        assert_eq!(reads, 0);

        // 2. Two distinct matching children -> fail closed ambiguous.
        let amb = select_app_children_relay_candidate(
            true,
            target(),
            [a, b],
            |c| Ok(c.to_facts()),
            || Ok(()),
            || Duration::from_millis(10),
        )
        .unwrap_err();
        assert_eq!(amb.code, "ax_app_children_relay_ambiguous");

        // 3. Budget exhausted -> fail closed.
        let budget = select_app_children_relay_candidate(
            true,
            target(),
            [a],
            |c| Ok(c.to_facts()),
            || Ok(()),
            || Duration::from_millis(500),
        )
        .unwrap_err();
        assert_eq!(budget.code, "ax_app_children_relay_budget");

        // 4. Cancellation propagates immediately.
        let cancelled = select_app_children_relay_candidate(
            true,
            target(),
            [a],
            |c| Ok(c.to_facts()),
            || Err(fault("cancelled", "stop")),
            || Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(cancelled.code, "cancelled");

        // 5. Wrong CGWindowID / wrong frame / non-window role -> no exact window.
        let wrong_id = FakeChild {
            window: Some(9999),
            ..a
        };
        let wrong_rect = FakeChild {
            rect: Some(frame(500., 500.)),
            ..a
        };
        let wrong_role = FakeChild {
            role: Some("AXGroup"),
            ..a
        };
        let none = select_app_children_relay_candidate(
            true,
            target(),
            [wrong_id, wrong_rect, wrong_role],
            |c| Ok(c.to_facts()),
            || Ok(()),
            || Duration::ZERO,
        )
        .unwrap_err();
        assert_eq!(none.code, "ax_app_children_relay_no_exact_window");
    }
}
#[cfg(test)]
mod inventory_retry_tests {
    use super::*;
    fn original() -> rwi_core::Fault {
        let mut error = fault("ax_attribute_unavailable", "test inventory read");
        error.diagnostic = Some(Box::new(serde_json::json!({
            "api":"AXUIElementCopyAttributeValue", "attribute":"AXWindows",
            "ax_error":-25204,"operation_kind":"read","replay_allowed":false
        })));
        error
    }
    #[test]
    fn inventory_recovery_never_retries_input_denial_unknown_or_ambiguous_aliases() {
        assert!(inventory_retry_allowed(&original(), 0));
        assert!(!inventory_retry_allowed(&original(), 1));
        assert!(!inventory_retry_allowed(&original(), 2));
        for (key, value) in [
            ("api", serde_json::json!("AXUIElementPerformAction")),
            ("attribute", serde_json::json!("AXValue")),
            ("ax_error", serde_json::json!(-25211)),
            ("operation_kind", serde_json::json!("write")),
            ("replay_allowed", serde_json::json!(true)),
        ] {
            let mut error = original();
            error.diagnostic.as_mut().unwrap()[key] = value;
            assert!(!inventory_retry_allowed(&error, 0));
        }
        assert!(!inventory_retry_allowed(
            &fault("native_action_unconfirmed", "unknown"),
            0
        ));
    }
}
#[cfg(test)]
mod focused_provider_tests {
    #[test]
    fn missing_foreign_or_non_ax_provider_never_introduces_a_top_level_candidate() {
        use super::focused_provider_matches;
        assert!(focused_provider_matches(17, true, Some(17)));
        assert!(!focused_provider_matches(17, false, Some(17)));
        assert!(!focused_provider_matches(17, true, None));
        assert!(!focused_provider_matches(17, true, Some(18)));
    }
}
