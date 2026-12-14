//! Fail-closed Win32 `WM_GETOBJECT` wake host for lazy Chromium/Electron/WebView2 UIA trees.
use super::*;
use crate::uia_walk::{ChromiumWakeHost, run_chromium_uia_wake};
use std::{
    collections::HashSet,
    sync::{Mutex, OnceLock},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{GetLastError, SetLastError, WIN32_ERROR},
        UI::WindowsAndMessaging::{
            EnumChildWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindow,
            OBJID_CLIENT, SMTO_ABORTIFHUNG, SMTO_NORMAL, SendMessageTimeoutW, WM_GETOBJECT,
        },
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

    fn window_title(&self) -> Option<String> {
        let mut buf = [0u16; 4096];
        unsafe { SetLastError(WIN32_ERROR(0)) };
        let raw_len = unsafe { GetWindowTextW(self.w, &mut buf) };
        if raw_len < 0 {
            return None;
        }
        let len = raw_len as usize;
        if len == 0 {
            return (unsafe { GetLastError() }.0 == 0).then(String::new);
        }
        // Fail closed when truncated at buffer capacity so a suffix WeChat/WeCom
        // token past index 4094 can never evade exclusion.
        if len >= buf.len() - 1 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    fn is_entry_alive(&self, hwnd_raw: usize, pid: u32) -> bool {
        if hwnd_raw == 0 || pid == 0 {
            return false;
        }
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            return false;
        }
        let mut live_pid = 0u32;
        let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut live_pid)) };
        if tid == 0 || live_pid == 0 {
            // Query failed / uncertain on a still-valid HWND: fail closed and retain entry.
            return true;
        }
        live_pid == pid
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
                    "Chrome_RenderWidgetHostHWND" | "LegacyRenderWidgetHostHWND" | "SALSUBFRAME"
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
