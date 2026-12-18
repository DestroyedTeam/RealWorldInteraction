//! Only typed AX proxies may be retained across serialized backend operations.
//! General Cf values intentionally remain !Send/!Sync.
use super::{Objects, require_ancestor};
use crate::ffi::{self, Cf};
use crate::native::{AxElement, delegation, element_description_observed};
use rwi_core::{Result, fault, operation};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

pub(in crate::native) struct Ax(Cf);
impl Ax {
    fn copy(element: &Cf) -> Result<Self> {
        if unsafe { ffi::CFGetTypeID(element.0) != ffi::AXUIElementGetTypeID() } {
            return Err(fault(
                "native_type_mismatch",
                "Expected an AXUIElement proxy, not a general CoreFoundation value.",
            ));
        }
        Ok(Self(element.retained()))
    }
}
// SAFETY: Ax owns a retained, type-checked AXUIElement proxy, not an AppKit
// view/observer/run-loop object or arbitrary mutable CF container. The backend
// serializes AX access, including messaging-timeout changes; this wrapper is
// Send, deliberately not Sync. Registry borrows never escape its mutex; copies
// returned to native callers are ordinary !Send Cf handles. CF retain/release
// and immutable proxy identity may move with the exclusively owned backend.
unsafe impl Send for Ax {}
impl PartialEq for Ax {
    fn eq(&self, other: &Self) -> bool {
        unsafe { ffi::CFEqual(self.0.0, other.0.0) != 0 }
    }
}

pub(in crate::native) fn describe(
    element: &Cf,
    root: &Cf,
    objects: &Mutex<Objects<Ax>>,
) -> Result<AxElement> {
    describe_observed(element, root, objects).map(|(description, _)| description)
}
fn describe_observed(
    element: &Cf,
    root: &Cf,
    objects: &Mutex<Objects<Ax>>,
) -> Result<(AxElement, Option<super::identity::Snapshot>)> {
    let (mut description, evidence) = element_description_observed(element)?;
    let mut registry = objects.lock().map_err(|_| {
        fault(
            "semantic_object_registry_unavailable",
            "Native object registry is unavailable; no substitution.",
        )
    })?;
    description.element.id = registry.identify_observed(
        Ax::copy(root)?,
        Ax::copy(element)?,
        &description.element.id,
        Some(evidence),
    )?;
    let snapshot = registry.snapshot(&description.element.id);
    Ok((description, snapshot))
}

fn check_ancestry_deadline(start: Instant) -> Result<()> {
    operation::checkpoint("macos_semantic_target_ancestry")?;
    if start.elapsed() >= Duration::from_millis(500) {
        return Err(fault(
            "semantic_ancestry_deadline",
            "Target ancestry validation exceeded its bounded read budget; no input.",
        ));
    }
    Ok(())
}

/// Revalidate an already-retained native `AXUIElement` handle for real-time
/// safety (bounded timeout, Apple-signed hosted descendant check, non-hidden,
/// exact window/ancestry membership, and unchanged provider process epoch)
/// without comparing against an initial geometry-derived public element ID.
/// Used for `Kind::Text` continuation batches (`AUDIT-20261214-008` P1-R4-NEW-1)
/// so in-place auto-resizing editors (`text_resized_in_place`) keep full
/// `CFEqual` + XPC/layered-overlay safety without failing on old geometry hashes.
pub(in crate::native) fn revalidate_retained_element(
    root: &Cf,
    pid: u32,
    retained: &Cf,
) -> Result<Cf> {
    revalidate_retained_element_with_start(root, pid, retained, Instant::now())
}

fn revalidate_retained_element_with_start(
    root: &Cf,
    pid: u32,
    retained: &Cf,
    start: Instant,
) -> Result<Cf> {
    operation::checkpoint("macos_semantic_object_lookup")?;
    let element = Ax::copy(retained)?.0;
    // A previous AXPerformAction may have set 0.5s on this same retained
    // proxy. Restore the short probe budget before any metadata/ancestry read.
    let code = unsafe { ffi::AXUIElementSetMessagingTimeout(element.0, 0.05) };
    if code != 0 {
        return Err(fault(
            "semantic_probe_timeout_configuration_failed",
            "Cannot configure bounded retained-object readback; no action dispatched.",
        ));
    }
    let owner = element.pid()?;
    let epoch = delegation::validate_hosted_descendant(pid, owner)?;
    if element.attr("AXHidden").ok().and_then(|v| v.boolean()) == Some(true) {
        return Err(fault(
            "semantic_target_hidden",
            "The retained native target is explicitly hidden; no action dispatched.",
        ));
    }
    let checkpoint = || check_ancestry_deadline(start);
    // AXWindow is an authoritative native relationship for standard windows,
    // not a geometry/PID guess. Sheets/popovers require their own parent chain.
    let same_window = element
        .attr("AXWindow")
        .ok()
        .is_some_and(|w| unsafe { ffi::CFEqual(w.0, root.0) != 0 });
    if !same_window {
        require_ancestor(
            Ax::copy(&element)?,
            &Ax::copy(root)?,
            |node| {
                let parent = node.0.attr("AXParent")?;
                delegation::validate_hosted_descendant(pid, parent.pid()?)?;
                Ax::copy(&parent)
            },
            checkpoint,
        )?;
    }
    checkpoint()?;
    if crate::native::process_epoch(owner)? != epoch {
        return Err(fault(
            "delegate_process_changed",
            "The exact retained provider changed during ancestry validation; no input.",
        ));
    }
    Ok(element)
}

pub(in crate::native) fn exact(
    root: &Cf,
    pid: u32,
    id: &str,
    objects: &Mutex<Objects<Ax>>,
) -> Result<Cf> {
    operation::checkpoint("macos_semantic_object_lookup")?;
    let (retained, before_identity) = {
        let registry = objects.lock().map_err(|_| {
            fault(
                "semantic_object_registry_unavailable",
                "Native object registry is unavailable; no substitution.",
            )
        })?;
        let original = registry.get(&Ax::copy(root)?, id)?;
        (original.0.retained(), registry.snapshot(id))
    };
    let start = Instant::now();
    let element = revalidate_retained_element_with_start(root, pid, &retained, start)?;
    // Read-only re-check before mutating the object registry: if Chromium/Vivaldi
    // reports a transient pure-translation AXPosition glitch, one bounded 25ms settle
    // re-read can recover without bumping `entry.serial` or relaxing bounds safety.
    let expected_attrs = {
        let registry = objects.lock().map_err(|_| {
            fault(
                "semantic_object_registry_unavailable",
                "Native object registry is unavailable; no substitution.",
            )
        })?;
        registry.attributes_for(id)
    };
    let (mut probe_desc, mut probe_evidence) = element_description_observed(&element)?;
    if expected_attrs.as_deref() != Some(probe_desc.element.id.as_str())
        && let Some(be) = before_identity.as_ref().and_then(|s| s.evidence.as_ref())
        && probe_evidence.pure_translation_from(be)
    {
        check_ancestry_deadline(start)?;
        std::thread::sleep(Duration::from_millis(25));
        check_ancestry_deadline(start)?;
        let retried = element_description_observed(&element)?;
        probe_desc = retried.0;
        probe_evidence = retried.1;
    }
    if expected_attrs.as_deref() != Some(probe_desc.element.id.as_str()) {
        // Report accurate serial equality (same retained object, no spurious serial bump)
        // when only geometry shifted.
        let same_serial = before_identity.as_ref().map(|s| s.serial).unwrap_or(0);
        let after_snapshot = super::identity::Snapshot {
            evidence: Some(probe_evidence),
            serial: same_serial,
        };
        return Err(super::identity::changed_fault(
            before_identity.as_ref(),
            Some(&after_snapshot),
        ));
    }
    // Exact attributes & geometry match; confirm full object-qualified ID via registry.
    let (fresh, after_identity) = describe_observed(&element, root, objects)?;
    if fresh.element.id != id {
        return Err(super::identity::changed_fault(
            before_identity.as_ref(),
            after_identity.as_ref(),
        ));
    }
    Ok(element)
}

/// Revalidate a previously observed container `root_element` for read-only
/// scoped subtree drill-down on the exact same bound window/PID/epoch.
/// Fails closed with `stale_reference` on any expiry, hidden state, or window/epoch mismatch.
pub(in crate::native) fn exact_container(
    root: &Cf,
    pid: u32,
    id: &str,
    objects: &Mutex<Objects<Ax>>,
) -> Result<Cf> {
    operation::checkpoint("macos_scoped_root_lookup")?;
    let stale = |detail: &str| {
        fault(
            "stale_reference",
            &format!(
                "root_element is expired, hidden, or does not belong to this bound window/epoch: {detail}"
            ),
        )
    };
    let element = {
        let registry = objects.lock().map_err(|_| stale("registry unavailable"))?;
        let original = registry
            .get(&Ax::copy(root).map_err(|e| stale(&e.next_step))?, id)
            .map_err(|e| stale(&e.next_step))?;
        original.0.retained()
    };
    if unsafe { ffi::AXUIElementSetMessagingTimeout(element.0, 0.05) } != 0 {
        return Err(stale("probe timeout configuration failed"));
    }
    let owner = element.pid().map_err(|e| stale(&e.next_step))?;
    let epoch =
        delegation::validate_hosted_descendant(pid, owner).map_err(|e| stale(&e.next_step))?;
    if element.attr("AXHidden").ok().and_then(|v| v.boolean()) == Some(true) {
        return Err(stale("element is hidden"));
    }
    let start = Instant::now();
    let checkpoint = || {
        operation::checkpoint("macos_scoped_root_ancestry")?;
        if start.elapsed() >= Duration::from_millis(500) {
            return Err(stale("ancestry budget exceeded"));
        }
        Ok(())
    };
    let same_window = element
        .attr("AXWindow")
        .ok()
        .is_some_and(|w| unsafe { ffi::CFEqual(w.0, root.0) != 0 });
    if !same_window {
        require_ancestor(
            Ax::copy(&element).map_err(|e| stale(&e.next_step))?,
            &Ax::copy(root).map_err(|e| stale(&e.next_step))?,
            |node| {
                let parent = node.0.attr("AXParent")?;
                delegation::validate_hosted_descendant(pid, parent.pid()?)?;
                Ax::copy(&parent)
            },
            checkpoint,
        )
        .map_err(|e| stale(&e.next_step))?;
    }
    checkpoint()?;
    if crate::native::process_epoch(owner).map_err(|e| stale(&e.next_step))? != epoch {
        return Err(stale("provider process epoch changed"));
    }
    Ok(element)
}

#[cfg(test)]
mod deadline_tests {
    use super::*;

    #[test]
    fn ancestry_deadline_enforces_500ms_budget_across_translation_retry() {
        assert!(check_ancestry_deadline(Instant::now()).is_ok());
        let expired = Instant::now() - Duration::from_millis(505);
        assert_eq!(
            check_ancestry_deadline(expired).unwrap_err().code,
            "semantic_ancestry_deadline"
        );
    }
}
