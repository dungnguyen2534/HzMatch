#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod autostart;
mod config;
mod display;
mod engine;
mod log;
mod procs;
mod rates;
mod settings_ui;
mod tray;

use display::wide;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if debug_commands(&args) {
        return;
    }
    // One instance only: a second launch just opens the first one's settings window.
    unsafe {
        CreateMutexW(std::ptr::null(), 0, wide(r"Local\HzMatch.SingleInstance").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = FindWindowW(wide(app::CLASS_NAME).as_ptr(), std::ptr::null());
            if !h.is_null() {
                PostMessageW(h, app::WM_SHOW_SETTINGS, 0, 0);
            }
            return;
        }
    }
    let tray_only = args.iter().any(|a| a == "--tray");
    app::run(!tray_only);
}

/// Troubleshooting commands, run from a terminal: `--list`, `--procs`, `--set <device> <hz>`.
fn debug_commands(args: &[String]) -> bool {
    let Some(cmd) = args.first() else { return false };
    if !matches!(cmd.as_str(), "--list" | "--procs" | "--set") {
        return false;
    }
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
    }
    match cmd.as_str() {
        "--list" => {
            for m in display::list_monitors() {
                println!("{} | {} | primary={} | id={}\n  rates: {:?}", m.label(), m.device, m.primary, m.id, m.rates);
            }
        }
        "--procs" => {
            for a in procs::windowed_apps() {
                println!("{} | {}", a.exe, a.title);
            }
        }
        _ => {
            let hz: u32 = args.get(2).and_then(|h| h.parse().ok()).unwrap_or(60);
            let dev = args.get(1).cloned().unwrap_or_default();
            println!("{:?}", display::set_rate(&dev, hz, false));
        }
    }
    true
}
