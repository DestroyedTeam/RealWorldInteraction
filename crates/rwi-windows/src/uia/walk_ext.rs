//! Win32/UIA COM adapters for bounded traversal extensions: fail-closed
//! Chromium wake-up, transparent Web wrapper skipping, and scoped-root walk.
use super::*;
use crate::{
    uia_semantics::{
        UIA_ACTION_EXPAND_COLLAPSE, UIA_ACTION_INVOKE, UIA_ACTION_SCROLL_INTO_VIEW,
        UIA_ACTION_SELECT, UIA_ACTION_TOGGLE, UIA_TREE_MAX_DURATION_MS, is_transparent_web_wrapper,
    },
    uia_walk::{
        ChromiumWakeHost, ScopedRootHost, UiaWalkHost, WalkOutcome, is_abort_fault,
        needs_chromium_uia_wake, resolve_scoped_root_bfs, run_bounded_uia_walk,
        run_chromium_uia_wake, run_scoped_walk_sequence, should_adopt_wake_retry,
    },
};
use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use windows::{
    Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetClassNameW, GetWindowThreadProcessId, IsWindow, OBJID_CLIENT,
        SMTO_ABORTIFHUNG, SMTO_NORMAL, SendMessageTimeoutW, WM_GETOBJECT,
    },
    core::BOOL,
};

static WAKE_PROBED: OnceLock<Mutex<HashSet<(usize, u32, String)>>> = OnceLock::new();

struct NativeWakeHost {
    w: HWND,
    pid: u32,
    pinned_process: Option<crate::desktop::integrity::PinnedProcessHandle>,
}

impl ChromiumWakeHost for NativeWakeHost {
    fn is_window(&self) -> bool {
        unsafe { IsWindow(Some(self.w)) }.as_bool()
    }

    fn process_identity(&mut self) -> Option<String> {
        let mut live_pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(self.w, Some(&mut live_pid));
        }
        if live_pid == 0 || live_pid != self.pid {
            return None;
        }
        let (path, pinned) =
            crate::desktop::integrity::pinned_process_image_path_for_pid(live_pid)?;
        // Re-check HWND PID AFTER opening the kernel handle so the PID could not
        // have recycled between the first GetWindowThreadProcessId and OpenProcess.
        let mut verify_pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(self.w, Some(&mut verify_pid));
        }
        if verify_pid != live_pid {
            return None;
        }
        self.pinned_process = Some(pinned);
        Some(path)
    }

    fn window_class(&self) -> Option<String> {
        let mut class_buf = [0u16; 128];
        let class_len = unsafe { GetClassNameW(self.w, &mut class_buf) } as usize;
        if class_len == 0 || class_len >= class_buf.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&class_buf[..class_len]))
    }

    fn send_wm_getobject(&mut self) -> bool {
        if self.pinned_process.is_none() {
            return false;
        }
        // Modern Chromium/Edge hosts web content inside a child `Chrome_RenderWidgetHostHWND`
        // (backed by `LegacyRenderWidgetHostHWND::OnGetObject`) and activates native UIA on
        // `UiaRootObjectId` (-25) as well as legacy MSAA `OBJID_CLIENT` (-4). Probe `self.w`
        // and up to 4 same-PID render children while `self.pinned_process` pins `self.pid`.
        const UIA_ROOT_OBJECT_ID: isize = -25;
        let mut targets = vec![self.w];
        collect_same_pid_chromium_render_children(self.w, self.pid, &mut targets);
        let mut any_sent = false;
        for hwnd in targets {
            if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
                continue;
            }
            let mut target_pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut target_pid));
            }
            if target_pid != self.pid {
                continue;
            }
            for obj_id in [OBJID_CLIENT.0 as isize, UIA_ROOT_OBJECT_ID] {
                let mut result = 0usize;
                let sent = unsafe {
                    SendMessageTimeoutW(
                        hwnd,
                        WM_GETOBJECT,
                        WPARAM(0),
                        LPARAM(obj_id),
                        SMTO_ABORTIFHUNG | SMTO_NORMAL,
                        250,
                        Some(&mut result),
                    )
                };
                if sent.0 != 0 {
                    any_sent = true;
                }
            }
        }
        any_sent
    }

    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

fn collect_same_pid_chromium_render_children(parent: HWND, expected_pid: u32, out: &mut Vec<HWND>) {
    struct State<'a> {
        expected_pid: u32,
        out: &'a mut Vec<HWND>,
    }
    unsafe extern "system" fn enum_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let raw = lparam.0 as *mut State<'_>;
        if raw.is_null() {
            return BOOL(0);
        }
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let state = unsafe { &mut *raw };
            if state.out.len() >= 5 {
                return BOOL(0);
            }
            let mut cpid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut cpid));
            }
            if cpid != state.expected_pid {
                return BOOL(1);
            }
            let mut buf = [0u16; 128];
            let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
            if len > 0 && len < buf.len() {
                let cls = String::from_utf16_lossy(&buf[..len]);
                if matches!(
                    cls.as_str(),
                    "Chrome_RenderWidgetHostHWND" | "LegacyRenderWidgetHostHWND"
                ) {
                    state.out.push(hwnd);
                }
            }
            BOOL(1)
        }))
        .unwrap_or(BOOL(0))
    }
    let mut state = State { expected_pid, out };
    let _ = unsafe {
        EnumChildWindows(
            Some(parent),
            Some(enum_child),
            LPARAM(&mut state as *mut State<'_> as isize),
        )
    };
}

pub(super) fn maybe_wake_chromium_uia(w: HWND, pid: u32, epoch: &str) -> bool {
    let probes = WAKE_PROBED.get_or_init(|| Mutex::new(HashSet::new()));
    let mut host = NativeWakeHost {
        w,
        pid,
        pinned_process: None,
    };
    run_chromium_uia_wake(probes, w.0 as usize, pid, epoch, &mut host)
}

fn cached_bool(e: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> Option<bool> {
    let variant = unsafe { e.GetCachedPropertyValueEx(property, true) }.ok()?;
    (unsafe { variant.Anonymous.Anonymous.vt } == VT_BOOL)
        .then(|| unsafe { variant.Anonymous.Anonymous.Anonymous.boolVal }.as_bool())
}

fn cached_text(e: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> Option<String> {
    unsafe { e.GetCachedPropertyValueEx(property, true) }
        .ok()
        .filter(|variant| unsafe { variant.Anonymous.Anonymous.vt } == VT_BSTR)
        .map(|variant| unsafe { variant.Anonymous.Anonymous.Anonymous.bstrVal.to_string() })
}

fn cached_actions(e: &IUIAutomationElement) -> Vec<String> {
    [
        (UIA_IsInvokePatternAvailablePropertyId, UIA_ACTION_INVOKE),
        (UIA_IsTogglePatternAvailablePropertyId, UIA_ACTION_TOGGLE),
        (
            UIA_IsExpandCollapsePatternAvailablePropertyId,
            UIA_ACTION_EXPAND_COLLAPSE,
        ),
        (
            UIA_IsSelectionItemPatternAvailablePropertyId,
            UIA_ACTION_SELECT,
        ),
        (
            UIA_IsScrollItemPatternAvailablePropertyId,
            UIA_ACTION_SCROLL_INTO_VIEW,
        ),
    ]
    .into_iter()
    .filter(|(property, _)| cached_bool(e, *property) == Some(true))
    .map(|(_, action)| action.to_owned())
    .collect()
}

fn cached_role(e: &IUIAutomationElement) -> Option<String> {
    unsafe { e.CachedControlType() }
        .ok()
        .map(|control| crate::uia_semantics::control_type_role(control.0))
}

fn cached_offscreen(e: &IUIAutomationElement) -> Option<bool> {
    unsafe { e.CachedIsOffscreen() }.ok().map(|v| v.as_bool())
}

pub(super) fn is_cached_transparent_web_wrapper(e: &IUIAutomationElement) -> bool {
    if unsafe { e.CachedIsPassword() }
        .ok()
        .map(|value| value.as_bool())
        == Some(true)
    {
        return false;
    }
    let role = cached_role(e);
    let name = cached_text(e, UIA_NamePropertyId);
    let automation_id = cached_text(e, UIA_AutomationIdPropertyId);
    let help_text = cached_text(e, UIA_HelpTextPropertyId);
    let value = cached_text(e, UIA_ValueValuePropertyId);
    is_transparent_web_wrapper(
        role.as_deref(),
        name.as_deref(),
        automation_id.as_deref(),
        help_text.as_deref(),
        value.as_deref(),
        &cached_actions(e),
    )
}

struct NativeScopedRootHost<'a> {
    client: &'a Client,
    window_root: &'a IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &'a str,
    start: Instant,
}

impl ScopedRootHost for NativeScopedRootHost<'_> {
    type Node = IUIAutomationElement;

    fn checkpoint(&mut self, stage: &'static str) -> Result<()> {
        checkpoint(stage)
    }

    fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    fn focused_if_matches(&mut self, wanted: &str) -> Result<Option<Self::Node>> {
        match focus::read(self.client, self.window_root) {
            Ok(sample) => {
                if actions::element_id(self.w, self.pid, self.epoch, &sample.runtime) == wanted {
                    Ok(Some(sample.element))
                } else {
                    Ok(None)
                }
            }
            Err(error) if is_abort_fault(&error) => Err(error),
            Err(_) => Ok(None),
        }
    }

    fn is_transparent(&mut self, node: &Self::Node) -> bool {
        is_cached_transparent_web_wrapper(node)
    }

    fn node_role(&mut self, node: &Self::Node) -> Option<String> {
        cached_role(node)
    }

    fn node_offscreen(&mut self, node: &Self::Node) -> Option<bool> {
        cached_offscreen(node)
    }

    fn element_id(&mut self, node: &Self::Node) -> Option<String> {
        runtime_id(node)
            .ok()
            .map(|rid| actions::element_id(self.w, self.pid, self.epoch, &rid))
    }

    fn verify_under_root(&mut self, node: &Self::Node) -> Result<()> {
        self.client.under_root(self.window_root, node)
    }

    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>> {
        let _call = native_call("uia_scoped_first_child")?;
        self.client.related(node, 0)
    }

    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>> {
        let _call = native_call("uia_scoped_next_sibling")?;
        self.client.related(node, 1)
    }
}

struct NativeWalkHost<'a, 'b> {
    client: &'a Client,
    window_root: &'b IUIAutomationElement,
    reader: &'b mut observation::Reader<'a>,
    start: Instant,
}

impl UiaWalkHost for NativeWalkHost<'_, '_> {
    type Node = IUIAutomationElement;
    type FocusSample = focus::Sample;

    fn checkpoint(&mut self, stage: &'static str) -> Result<()> {
        checkpoint(stage)
    }

    fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }

    fn read_window_focused(&mut self) -> Result<(Option<Self::FocusSample>, Option<String>)> {
        match focus::read(self.client, self.window_root) {
            Ok(sample) => Ok((Some(sample), None)),
            Err(error) if is_abort_fault(&error) => Err(error),
            Err(error) => Ok((None, Some(error.code))),
        }
    }

    fn record_window_focus(&mut self, sample: &Self::FocusSample) {
        self.reader.set_focus(sample.runtime.clone());
    }

    fn focus_is_under_scope(
        &mut self,
        scope_root: &Self::Node,
        sample: &Self::FocusSample,
    ) -> Result<bool> {
        match self.client.under_root(scope_root, &sample.element) {
            Ok(()) => Ok(true),
            Err(error) if is_abort_fault(&error) => Err(error),
            Err(_) => Ok(false),
        }
    }

    fn append_focused(&mut self, sample: Self::FocusSample) -> Result<()> {
        let _ = self.reader.append(&sample.element, None)?;
        Ok(())
    }

    fn append_node(&mut self, node: &Self::Node, depth: Option<usize>) -> Result<Option<usize>> {
        self.reader.append(node, depth)
    }

    fn details_len(&self) -> usize {
        self.reader.details.len()
    }

    fn elements_len(&self) -> usize {
        self.reader.elements.len()
    }

    fn mark_children_truncated(&mut self, idx: usize) {
        self.reader.mark_children_truncated(idx);
    }

    fn is_transparent(&mut self, node: &Self::Node) -> bool {
        is_cached_transparent_web_wrapper(node)
    }

    fn node_role(&mut self, node: &Self::Node) -> Option<String> {
        cached_role(node)
    }

    fn node_offscreen(&mut self, node: &Self::Node) -> Option<bool> {
        cached_offscreen(node)
    }

    fn first_child(&mut self, node: &Self::Node) -> Result<Option<Self::Node>> {
        let _call = native_call("uia_first_child")?;
        self.client.related(node, 0)
    }

    fn next_sibling(&mut self, node: &Self::Node) -> Result<Option<Self::Node>> {
        let _call = native_call("uia_next_sibling")?;
        self.client.related(node, 1)
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_once<'a>(
    client: &'a Client,
    w: HWND,
    pid: u32,
    epoch: &'a str,
    window_root: &IUIAutomationElement,
    traversal_root: IUIAutomationElement,
    scoped: bool,
    blocked_by_modal: Option<bool>,
    start: Instant,
) -> Result<(observation::Reader<'a>, WalkOutcome)> {
    let (window_bounds, window_blocked) = root_window_context(w, blocked_by_modal);
    let mut reader = observation::Reader::new(
        client,
        w,
        pid,
        epoch,
        start,
        None,
        window_bounds,
        window_blocked,
    );
    let mut host = NativeWalkHost {
        client,
        window_root,
        reader: &mut reader,
        start,
    };
    let outcome = run_bounded_uia_walk(traversal_root, scoped, &mut host)?;
    Ok((reader, outcome))
}

pub(super) fn resolve_element_under_root(
    client: &Client,
    window_root: &IUIAutomationElement,
    w: HWND,
    pid: u32,
    epoch: &str,
    wanted: &str,
    start: Instant,
) -> Result<IUIAutomationElement> {
    let mut host = NativeScopedRootHost {
        client,
        window_root,
        w,
        pid,
        epoch,
        start,
    };
    resolve_scoped_root_bfs(window_root.clone(), wanted, &mut host)
}

pub(super) fn walk_scoped(
    w: HWND,
    pid: u32,
    epoch: &str,
    root_element: Option<&str>,
) -> Result<Walk> {
    let start = Instant::now();
    let client = Client::new()?;
    let window_root = client.root(w)?;
    let mut root_runtime_id = runtime_id(&window_root)?;
    let (mut reader, mut outcome, mut window_state) = run_scoped_walk_sequence(
        window_root.clone(),
        root_element,
        |root, wanted| {
            let _ = root;
            resolve_element_under_root(&client, &window_root, w, pid, epoch, wanted, start)
        },
        || root_window_state(&window_root),
        |traversal_root, state| {
            let (reader, outcome) = walk_once(
                &client,
                w,
                pid,
                epoch,
                &window_root,
                traversal_root,
                root_element.is_some(),
                state.2,
                start,
            )?;
            Ok((reader, outcome, state))
        },
    )?;
    let mut chromium_uia_wake_attempted = false;
    let enough_budget_for_wake = start.elapsed() + Duration::from_millis(600)
        < Duration::from_millis(UIA_TREE_MAX_DURATION_MS);
    if root_element.is_none()
        && (outcome.truncation.is_none()
            || outcome.truncation.as_deref() == Some("offscreen_rows_omitted"))
        && needs_chromium_uia_wake(&reader.elements)
        && enough_budget_for_wake
        && maybe_wake_chromium_uia(w, pid, epoch)
    {
        chromium_uia_wake_attempted = true;
        let retry_root = client.root(w)?;
        let retry_runtime_id = runtime_id(&retry_root)?;
        let retry_window_state = root_window_state(&retry_root);
        let (retry_reader, retry_outcome) = walk_once(
            &client,
            w,
            pid,
            epoch,
            &retry_root,
            retry_root.clone(),
            false,
            retry_window_state.2,
            start,
        )?;
        if should_adopt_wake_retry(
            &reader.elements,
            outcome.offscreen_rows_omitted,
            &retry_reader.elements,
            retry_outcome.offscreen_rows_omitted,
        ) {
            root_runtime_id = retry_runtime_id;
            window_state = retry_window_state;
            reader = retry_reader;
            outcome = retry_outcome;
        }
    }
    checkpoint("uia_walk_returned")?;
    let (modal, interaction_state, blocked_by_modal) = window_state;
    let complete = outcome.truncation.is_none() && outcome.offscreen_rows_omitted == 0;
    let document_state = reader.documents.finish(complete);
    Ok(Walk {
        root_runtime_id,
        root_element: root_element.map(str::to_owned),
        elements: reader.elements,
        details: reader.details,
        modal,
        interaction_state,
        blocked_by_modal,
        complete,
        truncation: outcome.truncation,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.,
        focus_unavailable: outcome.focus_unavailable,
        document_state,
        document_context_unavailable: reader.documents.unavailable,
        chromium_uia_wake_attempted,
        skipped_transparent_wrappers: outcome.skipped_transparent_wrappers,
        offscreen_rows_omitted: outcome.offscreen_rows_omitted,
    })
}
