//! Notification-area (tray) icon, tooltip and balloon notifications.

use std::mem::{size_of, zeroed};
use std::ptr::null;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Callback message the tray icon sends to our hidden window.
pub const WM_TRAY: u32 = WM_APP + 1;
const ID: u32 = 1;

fn copy_into(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

thread_local! {
    /// Loaded icons by pixel size. Loaded once and reused: loading per use leaks GDI/USER handles.
    static ICONS: std::cell::RefCell<Vec<(i32, HICON)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The app icon (resource 1) at the given size, falling back to the stock application icon.
pub fn app_icon(size: i32) -> HICON {
    if let Some(h) = ICONS.with(|c| c.borrow().iter().find(|(s, _)| *s == size).map(|(_, h)| *h)) {
        return h;
    }
    let h = unsafe {
        let h = LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
        if h.is_null() {
            LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
        } else {
            h
        }
    };
    ICONS.with(|c| c.borrow_mut().push((size, h)));
    h
}

fn base(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = ID;
    d
}

pub fn add(hwnd: HWND, tip: &str) {
    let mut d = base(hwnd);
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = app_icon(unsafe { GetSystemMetrics(SM_CXSMICON) });
    copy_into(&mut d.szTip, tip);
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &d);
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &d);
    }
}

pub fn set_tip(hwnd: HWND, tip: &str) {
    let mut d = base(hwnd);
    d.uFlags = NIF_TIP | NIF_SHOWTIP;
    copy_into(&mut d.szTip, tip);
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &d);
    }
}

pub fn remove(hwnd: HWND) {
    let d = base(hwnd);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &d);
    }
}

/// Small Windows notification from the tray icon (no sound).
pub fn balloon(hwnd: HWND, title: &str, text: &str) {
    let mut d = base(hwnd);
    d.uFlags = NIF_INFO;
    copy_into(&mut d.szInfoTitle, title);
    copy_into(&mut d.szInfo, text);
    d.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND;
    d.hBalloonIcon = app_icon(32);
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &d);
    }
}
