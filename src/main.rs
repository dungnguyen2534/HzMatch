#![cfg_attr(not(test), windows_subsystem = "windows")]

mod autostart;
mod config;
mod display;
mod engine;
mod log;
mod procs;
mod rates;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--list") {
        debug_console();
        for m in display::list_monitors() {
            println!("{} | {} | primary={} | id={}\n  rates: {:?}", m.label(), m.device, m.primary, m.id, m.rates);
        }
    }
    if args.iter().any(|a| a == "--procs") {
        debug_console();
        println!("running: {}", procs::running_exes().len());
        for a in procs::windowed_apps() {
            println!("{} | {}", a.exe, a.title);
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--set") {
        debug_console();
        let hz: u32 = args.get(i + 2).and_then(|h| h.parse().ok()).unwrap_or(60);
        println!("{:?}", display::set_rate(&args[i + 1], hz, false));
    }
}

/// Attach to the parent console so debug output is visible from a terminal.
fn debug_console() {
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
    }
}
