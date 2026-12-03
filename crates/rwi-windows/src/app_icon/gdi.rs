//! Pure-Rust Win32 GDI / HICON rasterizer (`WM_GETICON`, `GetClassLongPtrW`, `SHGetFileInfoW`,
//! `DrawIconEx` 32bpp DIB with `DI_MASK` legacy alpha fallback).
#![cfg(windows)]

use super::{ICON_EDGE_PX, bgra_to_straight_rgba};
use std::ffi::c_void;
use std::mem::size_of;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HBRUSH, SelectObject,
        },
        Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
        UI::{
            Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW},
            WindowsAndMessaging::{
                DI_MASK, DI_NORMAL, DestroyIcon, DrawIconEx, GCLP_HICON, GCLP_HICONSM,
                GetClassLongPtrW, HICON, ICON_BIG, ICON_SMALL, ICON_SMALL2, SMTO_ABORTIFHUNG,
                SMTO_BLOCK, SendMessageTimeoutW, WM_GETICON,
            },
        },
    },
    core::PCWSTR,
};

pub(super) fn extract_hicon_for_window(hwnd_raw: isize, exe_path: Option<&str>) -> Option<Vec<u8>> {
    let mut owned_icon: Option<HICON> = None;
    let mut icon = HICON::default();

    if hwnd_raw != 0 {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
            let mut result: usize = 0;
            let sent = unsafe {
                SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    WPARAM(kind as usize),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    120,
                    Some(&mut result),
                )
            };
            if sent.0 != 0 && result != 0 {
                icon = HICON(result as *mut c_void);
                break;
            }
        }
        if icon.0.is_null() {
            for idx in [GCLP_HICON, GCLP_HICONSM] {
                let raw = unsafe { GetClassLongPtrW(hwnd, idx) };
                if raw != 0 {
                    icon = HICON(raw as *mut c_void);
                    break;
                }
            }
        }
    }

    if icon.0.is_null()
        && let Some(path) = exe_path
    {
        // SHGetFileInfoW uses STA COM shell icon handlers when reading real disk icons.
        let _com = super::shell::ComGuard::init_sta();
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut shfi = SHFILEINFOW::default();
        // Omit SHGFI_USEFILEATTRIBUTES so Windows reads the real embedded `.exe` icon on disk.
        let ok = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                FILE_ATTRIBUTE_NORMAL,
                Some(&mut shfi),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if ok != 0 && !shfi.hIcon.0.is_null() {
            icon = shfi.hIcon;
            owned_icon = Some(shfi.hIcon);
        }
    }

    if icon.0.is_null() {
        return None;
    }

    let draw_dib = |flags, fill_byte: u8| -> Option<Vec<u8>> {
        let edge = ICON_EDGE_PX as i32;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: edge,
                biHeight: -edge,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return None;
            }
            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
            let Some(hbmp) = hbmp else {
                let _ = DeleteDC(hdc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(hbmp.into());
                let _ = DeleteDC(hdc);
                return None;
            }
            let byte_len = (ICON_EDGE_PX as usize) * (ICON_EDGE_PX as usize) * 4;
            std::ptr::write_bytes(bits.cast::<u8>(), fill_byte, byte_len);
            let old = SelectObject(hdc, hbmp.into());
            let drawn = DrawIconEx(
                hdc,
                0,
                0,
                icon,
                edge,
                edge,
                0,
                Some(HBRUSH::default()),
                flags,
            );
            let pixels = if drawn.is_ok() {
                let _ = GdiFlush();
                Some(std::slice::from_raw_parts(bits.cast::<u8>(), byte_len).to_vec())
            } else {
                None
            };
            let _ = SelectObject(hdc, old);
            let _ = DeleteObject(hbmp.into());
            let _ = DeleteDC(hdc);
            pixels
        }
    };

    let color_bgra = draw_dib(DI_NORMAL, 0);
    let mask_bgra = if color_bgra
        .as_ref()
        .is_some_and(|buf| buf.chunks_exact(4).all(|px| px[3] == 0))
    {
        draw_dib(DI_MASK, 255)
    } else {
        None
    };

    if let Some(owned) = owned_icon {
        unsafe {
            let _ = DestroyIcon(owned);
        }
    }

    bgra_to_straight_rgba(&color_bgra?, mask_bgra.as_deref())
}
