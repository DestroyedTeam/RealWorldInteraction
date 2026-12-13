//! Host-app-scoped visibility for macOS native Companion Live panels (`RWI-TICKET-20261213-003`).
//! Resolves the MCP client process PID upward to its owning macOS GUI Harness application
//! (e.g. T3 Code, Codex, Claude, Antigravity, Terminal) so the floating Companion Live panel
//! hides automatically when the user switches to an unrelated app, unless explicitly pinned.
use objc2::{
    msg_send,
    rc::autoreleasepool,
    runtime::{AnyClass, AnyObject},
};
use std::mem;

const MAX_PARENT_HOPS: usize = 16;
/// `NSApplicationActivationPolicyRegular` in AppKit (`NSRunningApplication.h`).
const ACTIVATION_POLICY_REGULAR: isize = 0;

/// Pure visibility policy for native Companion Live panels (unit-testable offline).
/// Manual panels, pinned panels, and sessions without a resolved Host GUI app stay visible.
/// When operating a local macOS window (`source_pid`), bringing the controlled app itself
/// to the foreground also keeps the panel and emerald completion animation visible (P2-2).
pub(super) fn host_scope_visible(
    companion: bool,
    pinned: bool,
    host_app_pid: Option<u32>,
    source_pid: Option<u32>,
    frontmost_pid: Option<u32>,
    self_pid: u32,
) -> bool {
    if !companion || pinned {
        return true;
    }
    let Some(host_pid) = host_app_pid else {
        return true;
    };
    let Some(front) = frontmost_pid else {
        return true;
    };
    front == host_pid || front == self_pid || source_pid == Some(front)
}

/// Resolve and cache `(client_pid, resolved_gui_app_pid)` once per distinct client PID.
pub(super) fn init_host_scope(client_pid: Option<u32>) -> Option<(u32, Option<u32>)> {
    client_pid.map(|pid| (pid, resolve_host_app_pid(Some(pid))))
}

fn parent_pid(pid: u32) -> Option<u32> {
    if pid <= 1 || pid > i32::MAX as u32 {
        return None;
    }
    let mut info: libc::proc_bsdinfo = unsafe { mem::zeroed() };
    let size = mem::size_of::<libc::proc_bsdinfo>() as i32;
    let ret = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    if ret != size || info.pbi_ppid <= 1 || info.pbi_ppid == pid {
        return None;
    }
    Some(info.pbi_ppid)
}

fn is_regular_gui_app(pid: u32) -> bool {
    if pid == 0 || pid > i32::MAX as u32 {
        return false;
    }
    autoreleasepool(|_| {
        let Some(cls) = AnyClass::get(c"NSRunningApplication") else {
            return false;
        };
        unsafe {
            let app: *mut AnyObject =
                msg_send![cls, runningApplicationWithProcessIdentifier: pid as i32];
            if app.is_null() {
                return false;
            }
            let policy: isize = msg_send![app, activationPolicy];
            policy == ACTIVATION_POLICY_REGULAR
        }
    })
}

/// Walk ancestors of `client_pid` (up to `MAX_PARENT_HOPS`) to find the owning regular
/// macOS GUI Harness application PID. Returns `None` for headless/non-GUI callers.
pub(super) fn resolve_host_app_pid(client_pid: Option<u32>) -> Option<u32> {
    let mut cur = client_pid.filter(|&p| p > 1)?;
    let self_pid = std::process::id();
    for _ in 0..MAX_PARENT_HOPS {
        if cur != self_pid && is_regular_gui_app(cur) {
            return Some(cur);
        }
        cur = parent_pid(cur)?;
    }
    None
}

/// Read the currently frontmost macOS GUI application's PID via `NSWorkspace`.
pub(super) fn frontmost_app_pid() -> Option<u32> {
    autoreleasepool(|_| {
        let cls = AnyClass::get(c"NSWorkspace")?;
        unsafe {
            let ws: *mut AnyObject = msg_send![cls, sharedWorkspace];
            if ws.is_null() {
                return None;
            }
            let front: *mut AnyObject = msg_send![ws, frontmostApplication];
            if front.is_null() {
                return None;
            }
            let pid: i32 = msg_send![front, processIdentifier];
            u32::try_from(pid).ok().filter(|&p| p > 0)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn companion_panel_hides_on_unrelated_app_and_shows_for_host_source_self_or_pinned() {
        let self_pid = 999;
        let host_pid = 4200;
        let source_pid = 5500;
        let other_app = 7777;

        // Unpinned companion panel follows Host Harness app, controlled local app, or self.
        assert!(host_scope_visible(
            true,
            false,
            Some(host_pid),
            Some(source_pid),
            Some(host_pid),
            self_pid
        ));
        assert!(host_scope_visible(
            true,
            false,
            Some(host_pid),
            Some(source_pid),
            Some(source_pid),
            self_pid
        ));
        assert!(host_scope_visible(
            true,
            false,
            Some(host_pid),
            None,
            Some(self_pid),
            self_pid
        ));
        assert!(!host_scope_visible(
            true,
            false,
            Some(host_pid),
            Some(source_pid),
            Some(other_app),
            self_pid
        ));

        // Pinned companion or manual Live panel stays visible across apps.
        assert!(host_scope_visible(
            true,
            true,
            Some(host_pid),
            None,
            Some(other_app),
            self_pid
        ));
        assert!(host_scope_visible(
            false,
            false,
            Some(host_pid),
            None,
            Some(other_app),
            self_pid
        ));

        // Unknown Host app or unknown frontmost PID fails open for visibility.
        assert!(host_scope_visible(
            true,
            false,
            None,
            None,
            Some(other_app),
            self_pid
        ));
        assert!(host_scope_visible(
            true,
            false,
            Some(host_pid),
            None,
            None,
            self_pid
        ));
    }
}
