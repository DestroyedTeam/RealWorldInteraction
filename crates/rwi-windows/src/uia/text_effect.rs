//! Bounded readonly UIA `TextEffect` witness for Windows `Intent::Text`
//! (`RWI-PROP-20261209-003`).
//!
//! Strictly aligns with macOS `rwi-macos/src/native/input/text_effect.rs` and
//! `rwi_core::text_effect`: bounded `PREPARE_BUDGET_MS` (100 ms, respecting
//! Windows UIA `Client::MIN_TRANSACTION_TIMEOUT_MS = 50 ms`), bounded
//! `READBACK_BUDGET_MS` (150 ms) with at most one 25 ms readonly settle,
//! zero per-chunk polling, zero replay, and zero raw text leakage into
//! receipts or diagnostics.
use super::{actions::classify_editable_and_writable, *};
use crate::{
    desktop,
    text_effect_policy::{
        PREPARE_BUDGET_MS, READBACK_BUDGET_MS, ValueSource, bracketed_prepare,
        finish_readback_with, require_plain_editable_class, resolve_text_effect,
    },
};
use rwi_core::{
    Resolved,
    operation::{self, checkpoint, native_call},
    text_effect::{ExpectedEdit, MAX_VALUE_BYTES, TextEffect, UnknownReason as Reason},
};

pub(crate) struct Attempt(std::result::Result<Witness, Reason>);

pub(crate) struct Witness {
    window: HWND,
    pid: u32,
    epoch: String,
    wanted: String,
    runtime_id: Vec<i32>,
    provider_pid: i32,
    source: ValueSource,
    expected: ExpectedEdit,
}

struct UiaTxTimeoutRestore<'a>(&'a Client);

impl Drop for UiaTxTimeoutRestore<'_> {
    fn drop(&mut self) {
        let _ = self.0.set_transaction_timeout(250);
    }
}

struct Budget(Instant);

impl Budget {
    fn new(ms: u64) -> Self {
        Self(Instant::now() + Duration::from_millis(ms))
    }
    fn remaining(&self) -> Duration {
        self.0.saturating_duration_since(Instant::now())
    }
    fn deadline(&self) -> Instant {
        self.0
    }
    fn check(&self) -> std::result::Result<(), Reason> {
        if Instant::now() >= self.0 {
            return Err(Reason::ReadbackBudgetExpired);
        }
        // Matches macOS text_effect.rs: pre-dispatch cancellation/deadline is
        // propagated by `windows_after_text_effect_prepare` before SendInput;
        // post-dispatch readonly sampling stops early with ReadbackUnavailable
        // without falsifying a completed SendInput into `dispatch: "uncertain"`.
        checkpoint("windows_text_effect_query").map_err(|_| Reason::ReadbackUnavailable)
    }
    fn query<T>(&self, read: impl FnOnce() -> Result<T>) -> std::result::Result<T, Reason> {
        self.check()?;
        let value = match read() {
            Ok(v) => v,
            Err(err) => {
                if err.code == "uia_ancestry_budget_expired" || Instant::now() >= self.0 {
                    return Err(Reason::ReadbackBudgetExpired);
                }
                return Err(Reason::ReadbackUnavailable);
            }
        };
        self.check()?;
        Ok(value)
    }
}

fn verify_window_epoch(
    w: HWND,
    pid: u32,
    epoch: &str,
    budget: &Budget,
) -> std::result::Result<(), Reason> {
    let live = budget
        .query(|| desktop::record(w, 0))
        .map_err(|r| match r {
            Reason::ReadbackBudgetExpired => r,
            _ => Reason::NativeIdentityChanged,
        })?;
    if live.pid != pid || live.native_epoch.as_deref() != Some(epoch) {
        return Err(Reason::NativeIdentityChanged);
    }
    Ok(())
}

struct CustodyTarget<'a> {
    window: HWND,
    pid: u32,
    epoch: &'a str,
    wanted: &'a str,
    runtime_id: Option<&'a [i32]>,
    provider_pid: Option<i32>,
}

fn locate_focused_custody(
    client: &Client,
    root: &IUIAutomationElement,
    target: &CustodyTarget<'_>,
    budget: &Budget,
) -> std::result::Result<(IUIAutomationElement, Vec<i32>, i32), Reason> {
    verify_window_epoch(target.window, target.pid, target.epoch, budget)?;
    let focused = budget.query(|| {
        api("uia_focus_unavailable", unsafe {
            client.automation.GetFocusedElementBuildCache(&client.cache)
        })
    })?;
    budget
        .query(|| client.under_root_until(root, &focused, budget.deadline()))
        .map_err(|r| match r {
            Reason::ReadbackBudgetExpired => r,
            _ => Reason::NativeIdentityChanged,
        })?;
    let rid = budget.query(|| runtime_id(&focused))?;
    let id = actions::element_id(target.window, target.pid, target.epoch, &rid);
    let provider_pid =
        budget.query(|| api("uia_provider_unknown", unsafe { focused.CachedProcessId() }))?;
    let has_focus = budget
        .query(|| {
            api("uia_focus_unknown", unsafe {
                focused.CachedHasKeyboardFocus()
            })
        })?
        .as_bool();
    let enabled = budget
        .query(|| api("uia_enabled_unknown", unsafe { focused.CachedIsEnabled() }))?
        .as_bool();
    if id != target.wanted
        || provider_pid <= 0
        || !has_focus
        || !enabled
        || target.runtime_id.is_some_and(|r| r != rid.as_slice())
        || target.provider_pid.is_some_and(|p| p != provider_pid)
    {
        return Err(Reason::NativeIdentityChanged);
    }
    Ok((focused, rid, provider_pid))
}

fn classify_plain_field(
    client: &Client,
    e: &IUIAutomationElement,
    pid: u32,
    budget: &Budget,
) -> std::result::Result<(), Reason> {
    let (class, _, _) = budget
        .query(|| classify_editable_and_writable(client, e, pid, Some(budget.remaining())))?;
    require_plain_editable_class(class)
}

fn decode_bounded_bstr(bstr: &windows::core::BSTR) -> std::result::Result<(String, u64), Reason> {
    let utf16_len = bstr.len();
    if utf16_len > MAX_VALUE_BYTES {
        return Err(Reason::ValueTooLarge);
    }
    let text = String::from_utf16(bstr).map_err(|_| Reason::ReadbackUnavailable)?;
    if text.len() > MAX_VALUE_BYTES {
        return Err(Reason::ValueTooLarge);
    }
    Ok((text, utf16_len as u64))
}

fn read_value_by_source(
    e: &IUIAutomationElement,
    source: ValueSource,
    budget: &Budget,
) -> std::result::Result<String, Reason> {
    let limit = (MAX_VALUE_BYTES + 1) as i32;
    let bstr = match source {
        ValueSource::ValuePattern => {
            let pat = budget
                .query(|| pattern::<IUIAutomationValuePattern>(e, UIA_ValuePatternId))?
                .ok_or(Reason::ReadbackUnavailable)?;
            budget.query(|| api("uia_value_read", unsafe { pat.CurrentValue() }))?
        }
        ValueSource::TextPattern => {
            let pat = budget
                .query(|| pattern::<IUIAutomationTextPattern>(e, UIA_TextPatternId))?
                .ok_or(Reason::ReadbackUnavailable)?;
            let doc = budget.query(|| api("uia_doc_range", unsafe { pat.DocumentRange() }))?;
            budget.query(|| api("uia_doc_text", unsafe { doc.GetText(limit) }))?
        }
    };
    Ok(decode_bounded_bstr(&bstr)?.0)
}

fn read_before_and_selection(
    text_pat: &IUIAutomationTextPattern,
    val_pat: Option<&IUIAutomationValuePattern>,
    budget: &Budget,
) -> std::result::Result<(String, (u64, u64), ValueSource), Reason> {
    let sel_arr = budget
        .query(|| {
            api("uia_selection_unavailable", unsafe {
                text_pat.GetSelection()
            })
        })
        .map_err(|r| match r {
            Reason::ReadbackBudgetExpired => r,
            _ => Reason::SelectionUnknown,
        })?;
    let sel_count = budget
        .query(|| api("uia_selection_len", unsafe { sel_arr.Length() }))
        .map_err(|r| match r {
            Reason::ReadbackBudgetExpired => r,
            _ => Reason::SelectionUnknown,
        })?;
    if sel_count != 1 {
        return Err(Reason::SelectionUnknown);
    }
    let sel_range = budget
        .query(|| api("uia_selection_elem", unsafe { sel_arr.GetElement(0) }))
        .map_err(|r| match r {
            Reason::ReadbackBudgetExpired => r,
            _ => Reason::SelectionUnknown,
        })?;
    let doc_range = budget.query(|| api("uia_doc_range", unsafe { text_pat.DocumentRange() }))?;
    let prefix_range = budget.query(|| api("uia_range_clone", unsafe { doc_range.Clone() }))?;
    budget
        .query(|| {
            api("uia_range_move", unsafe {
                prefix_range.MoveEndpointByRange(
                    TextPatternRangeEndpoint_End,
                    &sel_range,
                    TextPatternRangeEndpoint_Start,
                )
            })
        })
        .map_err(|r| match r {
            Reason::ReadbackBudgetExpired => r,
            _ => Reason::SelectionUnknown,
        })?;
    let limit = (MAX_VALUE_BYTES + 1) as i32;
    let doc_bstr = budget.query(|| api("uia_doc_text", unsafe { doc_range.GetText(limit) }))?;
    let prefix_bstr =
        budget.query(|| api("uia_prefix_text", unsafe { prefix_range.GetText(limit) }))?;
    let sel_bstr = budget.query(|| api("uia_sel_text", unsafe { sel_range.GetText(limit) }))?;
    let (doc_text, _) = decode_bounded_bstr(&doc_bstr)?;
    let (_, location) = decode_bounded_bstr(&prefix_bstr)?;
    let (_, length) = decode_bounded_bstr(&sel_bstr)?;

    // Prefer ValuePattern only when it is available and matches the exact
    // DocumentRange text; otherwise keep TextPattern for both before and after
    // so RichEdit/Notepad newline conventions stay identical across reads.
    let (before, source) = match val_pat {
        Some(vp) => {
            let val_bstr = budget.query(|| api("uia_value_read", unsafe { vp.CurrentValue() }))?;
            let (val_text, _) = decode_bounded_bstr(&val_bstr)?;
            if val_text == doc_text {
                (val_text, ValueSource::ValuePattern)
            } else {
                (doc_text, ValueSource::TextPattern)
            }
        }
        None => (doc_text, ValueSource::TextPattern),
    };
    Ok((before, (location, length), source))
}

fn prepare_inner(
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    text: &str,
) -> std::result::Result<Witness, Reason> {
    let _call =
        native_call("windows_text_effect_prepare").map_err(|_| Reason::ReadbackUnavailable)?;
    let budget = Budget::new(PREPARE_BUDGET_MS);
    let client = budget.query(Client::new)?;
    let _restore = UiaTxTimeoutRestore(&client);
    budget.query(|| client.set_transaction_timeout(Client::MIN_TRANSACTION_TIMEOUT_MS))?;
    let root = budget.query(|| client.root(w))?;
    let initial_target = CustodyTarget {
        window: w,
        pid,
        epoch,
        wanted,
        runtime_id: None,
        provider_pid: None,
    };
    let (focused, rid, provider_pid) =
        locate_focused_custody(&client, &root, &initial_target, &budget)?;
    classify_plain_field(&client, &focused, pid, &budget)?;
    let text_pat = budget
        .query(|| pattern::<IUIAutomationTextPattern>(&focused, UIA_TextPatternId))?
        .ok_or(Reason::SelectionUnknown)?;
    let val_pat =
        budget.query(|| pattern::<IUIAutomationValuePattern>(&focused, UIA_ValuePatternId))?;
    let (expected, source) = bracketed_prepare(text, || {
        read_before_and_selection(&text_pat, val_pat.as_ref(), &budget)
    })?;
    classify_plain_field(&client, &focused, pid, &budget)?;
    let pinned_target = CustodyTarget {
        window: w,
        pid,
        epoch,
        wanted,
        runtime_id: Some(&rid),
        provider_pid: Some(provider_pid),
    };
    let _ = locate_focused_custody(&client, &root, &pinned_target, &budget)?;
    Ok(Witness {
        window: w,
        pid,
        epoch: epoch.to_owned(),
        wanted: wanted.to_owned(),
        runtime_id: rid,
        provider_pid,
        source,
        expected,
    })
}

impl Witness {
    fn sample_once(
        &self,
        client: &Client,
        root: &IUIAutomationElement,
        budget: &Budget,
    ) -> TextEffect {
        let actual: std::result::Result<String, Reason> = (|| {
            let _call = native_call("windows_text_effect_readback")
                .map_err(|_| Reason::ReadbackUnavailable)?;
            let pinned = CustodyTarget {
                window: self.window,
                pid: self.pid,
                epoch: &self.epoch,
                wanted: &self.wanted,
                runtime_id: Some(&self.runtime_id),
                provider_pid: Some(self.provider_pid),
            };
            let (focused, _, _) = locate_focused_custody(client, root, &pinned, budget)?;
            classify_plain_field(client, &focused, self.pid, budget)?;
            let observed = read_value_by_source(&focused, self.source, budget)?;
            classify_plain_field(client, &focused, self.pid, budget)?;
            let _ = locate_focused_custody(client, root, &pinned, budget)?;
            Ok(observed)
        })();
        self.expected.sample(actual.as_deref().map_err(|e| *e))
    }

    fn finish(self) -> TextEffect {
        let budget = Budget::new(READBACK_BUDGET_MS);
        let client = match budget.query(Client::new) {
            Ok(c) => c,
            Err(reason) => return self.expected.sample(Err(reason)),
        };
        let _restore = UiaTxTimeoutRestore(&client);
        if let Err(reason) =
            budget.query(|| client.set_transaction_timeout(Client::MIN_TRANSACTION_TIMEOUT_MS))
        {
            return self.expected.sample(Err(reason));
        }
        let root = match budget.query(|| client.root(self.window)) {
            Ok(r) => r,
            Err(reason) => return self.expected.sample(Err(reason)),
        };
        finish_readback_with(
            &self.expected,
            || self.sample_once(&client, &root, &budget),
            || budget.remaining(),
            || checkpoint("windows_text_effect_settle").is_ok(),
            std::thread::sleep,
        )
    }
}

/// Prepare an invocation-local readonly `TextEffect` witness before `Intent::Text`
/// dispatch. Optional readback failures never block valid typing, but operation
/// cancellation / deadline expiry is never swallowed.
pub(crate) fn prepare(
    w: HWND,
    pid: u32,
    epoch: Option<&str>,
    target: &Resolved,
    text: &str,
) -> Result<Attempt> {
    let attempt = match (epoch, target.scope.element.as_deref()) {
        (Some(epoch), Some(wanted)) => Attempt(prepare_inner(w, pid, epoch, wanted, text)),
        _ => Attempt(Err(Reason::ReadbackUnavailable)),
    };
    operation::checkpoint("windows_after_text_effect_prepare")?;
    Ok(attempt)
}

/// Complete the witness after `Intent::Text` dispatch returns.
pub(crate) fn finish(attempt: Attempt, dispatch_complete: bool) -> TextEffect {
    resolve_text_effect(attempt.0, dispatch_complete, Witness::finish)
}
