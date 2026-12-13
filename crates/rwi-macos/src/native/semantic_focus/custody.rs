//! Private native foreground-application custody witnesses for semantic focus and set_text.
use super::*;

pub(in crate::native) struct PublicApplicationIdentity {
    pub(super) pid: u32,
    pub(super) process_start: String,
}

pub(in crate::native) struct ForegroundCustodySample {
    pub(super) application: activation::PublicForegroundApplication,
    pub(super) identity: PublicApplicationIdentity,
    pub(super) full_window: Option<rwi_core::ForegroundState>,
}

impl ForegroundCustodySample {
    pub(in crate::native) fn pid(&self) -> u32 {
        self.identity.pid
    }
    pub(in crate::native) fn full_window(&self) -> Option<&rwi_core::ForegroundState> {
        self.full_window.as_ref()
    }
    /// Response only; never a window identity or a global input ticket.
    pub(in crate::native) fn public_application_readback(
        &self,
        after: &Self,
    ) -> Option<FocusPublicApplicationReadback> {
        self.full_window
            .is_none()
            .then(|| FocusPublicApplicationReadback {
                scope: "public_frontmost_application_identity_only",
                before_pid: self.identity.pid,
                before_process_start: self.identity.process_start.clone(),
                after_pid: after.identity.pid,
                after_process_start: after.identity.process_start.clone(),
                retained_application_equal: after.application.same_previous(),
                process_lifetime_equal: Some(
                    self.identity.process_start == after.identity.process_start,
                ),
                full_foreground_window_known: false,
            })
    }
}

pub(super) fn require_public_application_pair(
    before: &PublicApplicationIdentity,
    after: &PublicApplicationIdentity,
    same_application: Option<bool>,
) -> Result<()> {
    if before.pid == 0
        || after.pid != before.pid
        || before.process_start.is_empty()
        || after.process_start != before.process_start
        || same_application != Some(true)
    {
        return Err(fault(
            "focus_public_application_changed",
            "Retained public frontmost application/PID/birth changed or is unknown; no setter or replay.",
        ));
    }
    Ok(())
}

pub(super) fn read_full_foreground_if_same_application(
    bound_pid: u32,
    public_pid: u32,
    read: impl FnOnce() -> Result<rwi_core::ForegroundState>,
) -> Result<Option<rwi_core::ForegroundState>> {
    if bound_pid == 0 || public_pid == 0 {
        return Err(fault(
            "focus_public_application_unknown",
            "No positive native application identity.",
        ));
    }
    if bound_pid != public_pid {
        // A different frontmost app cannot be a sibling of this selected app.
        // Do not ask that unrelated app for its AX window or invent a tuple.
        return Ok(None);
    }
    let full = read()?;
    full.validate()?;
    if full.pid != public_pid {
        return Err(fault(
            "focus_public_application_changed",
            "Full foreground and public application disagree.",
        ));
    }
    Ok(Some(full))
}

pub(in crate::native) fn read_foreground_custody(
    bound_pid: u32,
    previous: Option<&ForegroundCustodySample>,
) -> Result<ForegroundCustodySample> {
    let application = activation::public_foreground_application(
        previous.map(|sample| sample.application.clone()),
    )?;
    let identity = PublicApplicationIdentity {
        pid: application.pid(),
        process_start: process_epoch(application.pid())?,
    };
    if let Some(previous) = previous {
        require_public_application_pair(
            &previous.identity,
            &identity,
            application.same_previous(),
        )?;
    }
    let full_window = read_full_foreground_if_same_application(
        bound_pid,
        identity.pid,
        activation::foreground_state,
    )?;
    if full_window
        .as_ref()
        .is_some_and(|full| full.process_start != identity.process_start)
        || process_epoch(identity.pid)? != identity.process_start
    {
        return Err(fault(
            "focus_public_application_changed",
            "Native application lifetime changed during custody read.",
        ));
    }
    Ok(ForegroundCustodySample {
        application,
        identity,
        full_window,
    })
}
