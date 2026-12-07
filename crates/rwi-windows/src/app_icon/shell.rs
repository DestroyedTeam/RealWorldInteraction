//! Pure-Rust Win32 Shell / AppX (`IShellItemImageFactory` + `GetApplicationUserModelId`)
//! icon extraction helpers for packaged UWP/MSIX/WinUI 3 apps and high-DPI desktop `.exe`s.
#![cfg(windows)]

use super::{ICON_EDGE_PX, bgra_to_straight_rgba, resample_rgba_square};
use std::ffi::c_void;
use std::mem::size_of;
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, RECT, SIZE},
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GetDIBits, GetObjectW, HBITMAP,
        },
        Storage::Packaging::Appx::GetApplicationUserModelId,
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Shell::{
                IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName,
                SIGDN_NORMALDISPLAY, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
            },
            WindowsAndMessaging::{
                EnumChildWindows, EnumWindows, GetClassNameW, GetWindowRect,
                GetWindowThreadProcessId, IsWindowVisible,
            },
        },
    },
    core::{BOOL, Interface, PCWSTR, PWSTR},
};

pub(super) struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    pub(super) fn init_sta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // S_OK (0) or S_FALSE (1) require matching CoUninitialize; RPC_E_CHANGED_MODE means
        // this thread already initialized COM in MTA and must not call CoUninitialize.
        Self {
            should_uninit: hr.0 == 0 || hr.0 == 1,
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub(super) fn is_application_frame_host(exe_path: &str) -> bool {
    exe_path
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("ApplicationFrameHost.exe"))
}

pub(super) fn has_exe_extension(path: &str) -> bool {
    path.len() >= 4 && path[path.len() - 4..].eq_ignore_ascii_case(".exe")
}

/// For PE executables using a non-`.exe` extension (e.g. LibreOffice's `soffice.bin`), locate
/// a sibling launcher `.exe` (`soffice.exe`) so Shell image extraction gets the real app icon
/// rather than a generic `.bin` blank-document file icon.
pub(super) fn sibling_exe_path(path: &str) -> Option<String> {
    if has_exe_extension(path) {
        return None;
    }
    let dot = path.rfind('.')?;
    let sep = path.rfind(['\\', '/']).unwrap_or(0);
    if dot <= sep {
        return None;
    }
    let candidate = format!("{}.exe", &path[..dot]);
    std::path::Path::new(&candidate)
        .is_file()
        .then_some(candidate)
}

/// Find the first visible top-level window belonging to `pid` (read-only `EnumWindows` probe).
/// Used when an app runs inside a generic runtime host (`python.exe`/`javaw.exe`/`node.exe`)
/// or a non-`.exe` PE binary (`soffice.bin`) and an icon is requested by PID without an HWND.
pub(super) fn find_visible_hwnd_for_pid(pid: u32) -> Option<isize> {
    if pid == 0 {
        return None;
    }
    struct Search {
        pid: u32,
        found: isize,
    }
    unsafe extern "system" fn enum_top(hwnd: HWND, lparam: LPARAM) -> BOOL {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(state) = (unsafe { (lparam.0 as *mut Search).as_mut() }) else {
                return BOOL(0);
            };
            if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                return BOOL(1);
            }
            let mut wpid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut wpid));
            }
            if wpid == state.pid {
                let mut rc = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok()
                    && (rc.right - rc.left) >= 16
                    && (rc.bottom - rc.top) >= 16
                {
                    state.found = hwnd.0 as isize;
                    return BOOL(0);
                }
            }
            BOOL(1)
        }))
        .unwrap_or(BOOL(0))
    }
    let mut state = Search { pid, found: 0 };
    let _ = unsafe { EnumWindows(Some(enum_top), LPARAM(&mut state as *mut Search as isize)) };
    (state.found != 0).then_some(state.found)
}

pub(super) fn is_generic_runtime_host(exe_path: &str) -> bool {
    exe_path.rsplit(['\\', '/']).next().is_some_and(|name| {
        [
            "python.exe",
            "pythonw.exe",
            "java.exe",
            "javaw.exe",
            "node.exe",
            "dotnet.exe",
            "pwsh.exe",
            "powershell.exe",
            "conhost.exe",
        ]
        .iter()
        .any(|host| name.eq_ignore_ascii_case(host))
    })
}

/// For UWP windows hosted inside `ApplicationFrameHost.exe`, find the real hosted
/// `Windows.UI.Core.CoreWindow` child process PID (e.g. `CalculatorApp.exe`, `SystemSettings.exe`).
pub(super) fn resolve_hosted_uwp_pid(hwnd_raw: isize, host_pid: u32) -> Option<u32> {
    if hwnd_raw != 0 {
        let h = HWND(hwnd_raw as *mut c_void);
        return find_foreign_child_pid(h, host_pid);
    }
    // Lookup by PID only (e.g. `rwi://icon/win11-vm/pid/<host_pid>`): inspect visible
    // `ApplicationFrameWindow` top-level windows owned by `host_pid`.
    struct Search {
        host_pid: u32,
        found_pid: u32,
    }
    unsafe extern "system" fn enum_top(hwnd: HWND, lparam: LPARAM) -> BOOL {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(state) = (unsafe { (lparam.0 as *mut Search).as_mut() }) else {
                return BOOL(0);
            };
            if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                return BOOL(1);
            }
            let mut wpid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut wpid));
            }
            if wpid != state.host_pid {
                return BOOL(1);
            }
            let mut cls = [0u16; 64];
            let n = unsafe { GetClassNameW(hwnd, &mut cls) };
            let class_name = if n > 0 {
                String::from_utf16_lossy(&cls[..n as usize])
            } else {
                String::new()
            };
            if class_name == "ApplicationFrameWindow"
                && let Some(child_pid) = find_foreign_child_pid(hwnd, state.host_pid)
            {
                state.found_pid = child_pid;
                return BOOL(0);
            }
            BOOL(1)
        }))
        .unwrap_or(BOOL(0))
    }
    let mut state = Search {
        host_pid,
        found_pid: 0,
    };
    let _ = unsafe { EnumWindows(Some(enum_top), LPARAM(&mut state as *mut Search as isize)) };
    (state.found_pid != 0).then_some(state.found_pid)
}

/// Authoritative hosted UWP CoreWindow `(child_hwnd, child_pid)` for identity attestation.
/// Never falls back to arbitrary IME/broker child windows.
pub(super) fn resolve_hosted_uwp_core_window(
    hwnd_raw: isize,
    host_pid: u32,
) -> Option<(isize, u32)> {
    if hwnd_raw == 0 || host_pid == 0 {
        return None;
    }
    find_foreign_child_with_mode(HWND(hwnd_raw as *mut std::ffi::c_void), host_pid, true)
}

/// Authoritative hosted UWP CoreWindow child PID for discovery attribution.
/// Never falls back to arbitrary IME/broker child windows.
pub(super) fn resolve_hosted_uwp_core_pid(hwnd_raw: isize, host_pid: u32) -> Option<u32> {
    resolve_hosted_uwp_core_window(hwnd_raw, host_pid).map(|(_, pid)| pid)
}

fn find_foreign_child_pid(parent: HWND, host_pid: u32) -> Option<u32> {
    find_foreign_child_with_mode(parent, host_pid, false).map(|(_, pid)| pid)
}

fn find_foreign_child_with_mode(
    parent: HWND,
    host_pid: u32,
    core_window_only: bool,
) -> Option<(isize, u32)> {
    struct ChildSearch {
        host_pid: u32,
        core_window_hwnd: isize,
        core_window_pid: u32,
        fallback_hwnd: isize,
        fallback_pid: u32,
    }
    unsafe extern "system" fn enum_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(state) = (unsafe { (lparam.0 as *mut ChildSearch).as_mut() }) else {
                return BOOL(0);
            };
            let mut cpid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut cpid));
            }
            if cpid != 0 && cpid != state.host_pid {
                let mut cls = [0u16; 64];
                let n = unsafe { GetClassNameW(hwnd, &mut cls) };
                if n > 0
                    && String::from_utf16_lossy(&cls[..n as usize]) == "Windows.UI.Core.CoreWindow"
                {
                    state.core_window_hwnd = hwnd.0 as isize;
                    state.core_window_pid = cpid;
                    return BOOL(0);
                }
                if state.fallback_pid == 0 {
                    state.fallback_hwnd = hwnd.0 as isize;
                    state.fallback_pid = cpid;
                }
            }
            BOOL(1)
        }))
        .unwrap_or(BOOL(0))
    }
    let mut state = ChildSearch {
        host_pid,
        core_window_hwnd: 0,
        core_window_pid: 0,
        fallback_hwnd: 0,
        fallback_pid: 0,
    };
    let _ = unsafe {
        EnumChildWindows(
            Some(parent),
            Some(enum_child),
            LPARAM(&mut state as *mut ChildSearch as isize),
        )
    };
    if state.core_window_pid != 0 && state.core_window_hwnd != 0 {
        Some((state.core_window_hwnd, state.core_window_pid))
    } else if core_window_only {
        None
    } else if state.fallback_pid != 0 && state.fallback_hwnd != 0 {
        Some((state.fallback_hwnd, state.fallback_pid))
    } else {
        None
    }
}

/// Query the Application User Model ID (AUMID) of a packaged MSIX/Store/UWP/WinUI 3 process.
pub(super) fn query_process_aumid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    let err = unsafe { GetApplicationUserModelId(handle, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if err != ERROR_SUCCESS || len <= 1 {
        return None;
    }
    let slice = &buf[..(len as usize).saturating_sub(1)];
    let s = String::from_utf16_lossy(slice).trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// Extract a crisp 48x48 straight-RGBA8 icon (and optional localized Shell display name)
/// via `IShellItemImageFactory::GetImage` for either:
/// - `shell:AppsFolder\<AUMID>` (packaged MSIX/UWP/WinUI 3 apps)
/// - an existing filesystem `.exe` path (high-res 48x48/256x256 Vista+ icons).
pub(super) fn extract_via_shell_item(
    parsing_name: &str,
    want_display_name: bool,
) -> Option<(Vec<u8>, Option<String>)> {
    let _com = ComGuard::init_sta();
    let wide: Vec<u16> = parsing_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;

    let display_name = if want_display_name {
        factory.cast::<IShellItem>().ok().and_then(|item| {
            let pwstr = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok()?;
            let name = unsafe { pwstr.to_string() }.ok();
            unsafe {
                CoTaskMemFree(Some(pwstr.0.cast()));
            }
            name.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
        })
    } else {
        None
    };

    let desired = SIZE {
        cx: ICON_EDGE_PX as i32,
        cy: ICON_EDGE_PX as i32,
    };
    let hbmp = unsafe { factory.GetImage(desired, SIIGBF_ICONONLY) }
        .or_else(|_| unsafe { factory.GetImage(desired, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK) })
        .ok()?;
    let rgba = hbitmap_to_square_rgba(hbmp);
    unsafe {
        let _ = DeleteObject(hbmp.into());
    }
    Some((rgba?, display_name))
}

fn hbitmap_to_square_rgba(hbmp: HBITMAP) -> Option<Vec<u8>> {
    let mut bm = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            hbmp.into(),
            size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast()),
        )
    };
    if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 || bm.bmWidth > 1024 || bm.bmHeight > 1024 {
        return None;
    }
    let w = bm.bmWidth as u32;
    let h = bm.bmHeight as u32;
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bm.bmWidth,
            biHeight: -bm.bmHeight, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
    let ok = unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            false
        } else {
            let lines = GetDIBits(
                hdc,
                hbmp,
                0,
                h,
                Some(bgra.as_mut_ptr().cast::<c_void>()),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(hdc);
            lines > 0
        }
    };
    if !ok {
        return None;
    }
    let rgba = bgra_to_straight_rgba(&bgra, None)?;
    if w == ICON_EDGE_PX && h == ICON_EDGE_PX {
        Some(rgba)
    } else {
        resample_rgba_square(&rgba, w, h, ICON_EDGE_PX)
    }
}
