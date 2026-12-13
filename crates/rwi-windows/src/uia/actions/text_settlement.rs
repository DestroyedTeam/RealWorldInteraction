//! Bounded readonly Windows `set_text` context re-attestation and settlement loop.
use super::{
    win32_text::{
        hwnd_has_win32_es_password_within, is_win32_password_edit_hwnd_within, is_win32_text_class,
    },
    *,
};
use crate::{
    desktop,
    set_text_settlement::{
        collect_set_text_settlement, context_changed_unless_aborted, remaining_text_probe_budget,
    },
};
use rwi_core::{
    operation::{self, dispatch_budget},
    set_text::{
        SET_TEXT_SETTLEMENT_BUDGET_MS, SetTextReadback, SetTextSettlement, TextSettlementRead,
        TextValueRead, set_text_settlement_needed,
    },
};

struct UiaTxTimeoutRestore<'a>(&'a Client);

impl Drop for UiaTxTimeoutRestore<'_> {
    fn drop(&mut self) {
        let _ = self.0.set_transaction_timeout(250);
    }
}

fn is_abort_or_lease_fault(err: &rwi_core::Fault) -> bool {
    crate::uia_walk::is_abort_fault(err) || err.code == "lease_expired_during_dispatch"
}

pub(super) fn classify_initial_context_check(res: Result<()>) -> Result<bool> {
    match res {
        Ok(()) => Ok(true),
        Err(err) if is_abort_or_lease_fault(&err) => Err(err),
        Err(_) => Ok(false),
    }
}

fn remaining_probe_budget(deadline: Option<Instant>) -> Result<Duration> {
    remaining_text_probe_budget(
        deadline,
        Duration::from_millis(u64::from(Client::MIN_TRANSACTION_TIMEOUT_MS)),
    )
}

fn context_changed(deadline: Option<Instant>, detail: &str) -> rwi_core::Fault {
    context_changed_unless_aborted(
        deadline,
        Duration::from_millis(u64::from(Client::MIN_TRANSACTION_TIMEOUT_MS)),
        detail,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn verify_windows_text_context(
    client: &Client,
    root: &IUIAutomationElement,
    e: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    text_hwnd: Option<HWND>,
    probe_deadline: Option<Instant>,
) -> Result<()> {
    let _ = remaining_probe_budget(probe_deadline)?;
    let live = desktop::record(w, 0).map_err(|err| {
        if is_abort_or_lease_fault(&err) {
            err
        } else {
            context_changed(
                probe_deadline,
                "Bound target window disappeared during readonly set_text readback; no replay.",
            )
        }
    })?;
    if live.pid != pid || live.native_epoch.as_deref() != Some(epoch) {
        return Err(context_changed(
            probe_deadline,
            "Bound window PID or native epoch changed during readonly set_text readback; no replay.",
        ));
    }
    let under_res = match probe_deadline {
        Some(dl) => client.under_root_until(root, e, dl),
        None => client.under_root(root, e),
    };
    let id_ok = match under_res {
        Ok(()) => {
            let _ = remaining_probe_budget(probe_deadline)?;
            runtime_id(e)
                .ok()
                .is_some_and(|rid| element_id(w, pid, epoch, &rid) == wanted)
        }
        Err(err) if err.code == "uia_ancestry_budget_expired" && probe_deadline.is_some() => {
            return Err(fault(
                "set_text_settlement_budget_expired",
                "Readonly settlement budget expired; no replay.",
            ));
        }
        Err(err) if is_abort_or_lease_fault(&err) => return Err(err),
        Err(_) => false,
    };
    let _ = remaining_probe_budget(probe_deadline)?;
    let non_password = unsafe { e.CurrentIsPassword() }.ok().map(|b| b.as_bool()) == Some(false)
        && !is_win32_password_edit_hwnd_within(
            client,
            e,
            pid,
            remaining_probe_budget(probe_deadline)?,
        );
    let _ = remaining_probe_budget(probe_deadline)?;
    let enabled = unsafe { e.CurrentIsEnabled() }.ok().map(|b| b.as_bool()) == Some(true);
    let hwnd_ok = match text_hwnd {
        Some(h) => {
            is_win32_text_class(h, pid)
                && !hwnd_has_win32_es_password_within(
                    h,
                    pid,
                    remaining_probe_budget(probe_deadline)?,
                )
        }
        None => true,
    };
    // Unconditionally re-check cooperative cancellation and lease/probe budget
    // after `CurrentIsEnabled()` / Win32 class probes so the `probe_deadline == None`
    // initial fast path can never drop an abort or lease fault.
    if !id_ok || !non_password || !enabled || !hwnd_ok {
        return Err(context_changed(
            probe_deadline,
            "Target element identity, password class, enabled state, or HWND changed during readonly set_text readback; no replay.",
        ));
    }
    checkpoint("windows_set_text_context_verify")?;
    let _ = remaining_probe_budget(probe_deadline)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn verify_windows_settlement_context(
    client: &Client,
    root: &IUIAutomationElement,
    e: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    text_hwnd: Option<HWND>,
    deadline: Instant,
) -> Result<()> {
    checkpoint("windows_set_text_settlement_context")?;
    let _ = remaining_probe_budget(Some(deadline))?;
    let _restore = UiaTxTimeoutRestore(client);
    client.set_transaction_timeout(Client::MIN_TRANSACTION_TIMEOUT_MS)?;
    verify_windows_text_context(
        client,
        root,
        e,
        w,
        pid,
        epoch,
        wanted,
        text_hwnd,
        Some(deadline),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_windows_set_text_settlement(
    client: &Client,
    root: &IUIAutomationElement,
    e: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    text_hwnd: Option<HWND>,
    initial: &SetTextReadback,
    setter_returned: Instant,
    mut read_once: impl FnMut(Duration) -> TextValueRead,
) -> Result<Option<SetTextSettlement>> {
    if !set_text_settlement_needed(initial) {
        return Ok(None);
    }
    let started = Instant::now();
    let remaining = dispatch_budget()?;
    let deadline = started + remaining.min(Duration::from_millis(SET_TEXT_SETTLEMENT_BUDGET_MS));
    collect_set_text_settlement(
        initial,
        || started.elapsed(),
        |delay| {
            checkpoint("before_windows_set_text_settlement_pause")?;
            let rem = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_default()
                .min(dispatch_budget()?);
            if rem <= delay {
                return Err(fault(
                    "set_text_settlement_budget_expired",
                    "No operation budget for paced readonly settlement pause; no replay.",
                ));
            }
            std::thread::sleep(delay);
            checkpoint("after_windows_set_text_settlement_pause")
        },
        |extra_remaining| {
            checkpoint("before_windows_set_text_settlement_read")?;
            verify_windows_settlement_context(
                client, root, e, w, pid, epoch, wanted, text_hwnd, deadline,
            )?;
            let value_remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|d| !d.is_zero())
                .ok_or_else(|| {
                    fault(
                        "set_text_settlement_budget_expired",
                        "Context re-attestation exhausted readonly settlement budget; no read or replay.",
                    )
                })?
                .min(extra_remaining)
                .min(dispatch_budget()?);
            let capped = value_remaining.min(Duration::from_millis(u64::from(
                Client::MIN_TRANSACTION_TIMEOUT_MS,
            )));
            let read_started = Instant::now();
            let value = {
                let _call = operation::native_call("windows_set_text_readonly_settlement")?;
                let _restore = UiaTxTimeoutRestore(client);
                // Windows `IUIAutomation2::SetTransactionTimeout` enforces a 50ms floor (`E_INVALIDARG` below 50ms);
                // Win32 `SendMessageTimeoutW` still receives exact `capped`, and `collect_set_text_settlement`
                // enforces the strict 150ms post-read deadline (`spent >= budget`).
                client.set_transaction_timeout(
                    (capped.as_millis() as u32).max(Client::MIN_TRANSACTION_TIMEOUT_MS),
                )?;
                read_once(capped)
            };
            let read_completed = Instant::now();
            let observed = TextSettlementRead {
                value,
                offset_since_setter_return_ms: read_completed
                    .duration_since(setter_returned)
                    .as_secs_f64()
                    * 1000.0,
                read_elapsed_ms: read_completed.duration_since(read_started).as_secs_f64() * 1000.0,
            };
            verify_windows_settlement_context(
                client, root, e, w, pid, epoch, wanted, text_hwnd, deadline,
            )
            .map_err(|mut error| {
                let context_error = error.clone();
                error.diagnostic = Some(Box::new(serde_json::json!({
                    "unconfirmed_value_read": observed,
                    "context_error": context_error,
                    "context_verified": false,
                    "replay_allowed": false,
                })));
                error
            })?;
            Ok(observed)
        },
    )
}
