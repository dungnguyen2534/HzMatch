//! Settings window (filled in by Task 7).

use windows_sys::Win32::Foundation::HWND;

pub fn show() {}
pub fn refresh() {}
pub fn close() {}
pub fn hwnd() -> HWND {
    std::ptr::null_mut()
}
