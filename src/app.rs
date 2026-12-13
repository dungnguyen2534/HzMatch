//! The running app: one hidden window that owns the tray icon, a 2-second process timer, the
//! foreground hook and display-change notifications. Engine `Action`s are executed here.

use crate::config::{config_path, Config};
use crate::display::{self, wide, Monitor};
use crate::engine::{Action, Engine, Foreground, UndoToken};
use crate::{autostart, log, procs, settings_ui, tray};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{InitCommonControlsEx, ICC_STANDARD_CLASSES, ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX};
use windows_sys::Win32::UI::Shell::{NIN_BALLOONUSERCLICK, NIN_SELECT};
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const CLASS_NAME: &str = "HzMatchHidden";
/// Posted by a second instance: "open the settings window".
pub const WM_SHOW_SETTINGS: u32 = WM_APP + 2;
const TIMER_ID: usize = 1;
const POLL_MS: u32 = 2000;
const UNDO_WINDOW: Duration = Duration::from_secs(30);

const CMD_PAUSE: usize = 10;
const CMD_AUTOSTART: usize = 11;
const CMD_SETTINGS: usize = 12;
const CMD_EXIT: usize = 13;
const CMD_RATE_BASE: usize = 1000;

/// Last non-shell app the user was in (the "game" candidate for auto-remember).
pub struct LastFg {
    pub exe: String,
    pub hwnd: HWND,
    pub covers: bool,
    /// GDI device (\\.\DISPLAYn) of the monitor the window was on.
    pub device: String,
}

pub struct State {
    pub hwnd: HWND,
    pub cfg: Config,
    pub engine: Engine,
    pub mons: Vec<Monitor>,
    running: HashSet<String>,
    /// Rate changes HzMatch made itself: (monitor_id, hz), so WM_DISPLAYCHANGE ignores them.
    expected: Vec<(String, u32)>,
    undo: Option<(UndoToken, Instant)>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    /// Kept outside `STATE` so the foreground hook still records it while STATE is busy.
    /// The current game on each monitor (one entry per monitor device).
    static LAST_FG: RefCell<Vec<LastFg>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` with the app state. Returns None if the state is busy (re-entrant message during a
/// display change) — callers just skip in that case.
pub fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

pub fn save(s: &mut State) {
    s.cfg.overrides = s.engine.saved();
    if let Err(e) = s.cfg.save_to(&config_path()) {
        log::write(&format!("save config failed: {e}"));
    }
}

const UNDO_SUFFIX: &str = "Click to undo.";

/// Shows a balloon. Any balloon other than the "Saved … Click to undo." one cancels a pending
/// undo, because a click on it reports the same event (NIN_BALLOONUSERCLICK).
fn balloon(s: &mut State, text: &str) {
    if !text.ends_with(UNDO_SUFFIX) {
        s.undo = None;
    }
    tray::balloon(s.hwnd, "HzMatch", text);
}

fn notify(s: &mut State, text: &str) {
    if s.cfg.settings.notifications {
        balloon(s, text);
    } else {
        s.undo = None;
    }
}

fn exec(s: &mut State, actions: Vec<Action>) {
    let mut switched = false;
    for a in actions {
        match a {
            Action::SetRate { monitor_id, hz, persist } => {
                let Some(m) = s.mons.iter().find(|m| m.id == monitor_id) else { continue };
                let (device, name) = (m.device.clone(), m.name.clone());
                s.expected.push((monitor_id.clone(), hz));
                match display::set_rate(&device, hz, persist) {
                    Ok(()) => log::write(&format!("{name} -> {hz} Hz (persist={persist})")),
                    Err(e) => {
                        log::write(&e);
                        balloon(s, &format!("Couldn't switch {name} to {hz} Hz."));
                    }
                }
                switched = true;
            }
            Action::Notify(t) => notify(s, &t),
            Action::SaveConfig => save(s),
        }
    }
    if switched {
        refresh_monitors(s);
    }
}

fn refresh_monitors(s: &mut State) {
    s.mons = display::list_monitors();
    update_tip(s);
    settings_ui::refresh();
}

fn update_tip(s: &State) {
    let parts: Vec<String> = s.mons.iter().map(|m| format!("{} {} Hz", m.name, m.hz)).collect();
    let mut tip = format!("HzMatch — {}", parts.join(", "));
    if s.cfg.settings.paused {
        tip.push_str(" (paused)");
    }
    tray::set_tip(s.hwnd, &tip);
}

fn tick(s: &mut State) {
    s.expected.clear();
    let now = procs::running_exes();
    let started: Vec<String> = now.difference(&s.running).cloned().collect();
    let exited: Vec<String> = s.running.difference(&now).cloned().collect();
    s.running = now;
    for exe in exited {
        let a = s.engine.on_exited(&exe, &display_states(s));
        exec(s, a);
    }
    if started.iter().any(|e| !s.cfg.rules_for(e).is_empty()) {
        s.mons = display::list_monitors();
        for exe in started {
            let a = s.engine.on_started(&exe, &s.cfg, &display_states(s));
            exec(s, a);
        }
    }
}

/// A game often goes fullscreen a moment after it gets focus: re-check the window in front.
/// (Called from the timer, outside the STATE borrow.)
fn recheck_foreground() {
    let fg = unsafe { GetForegroundWindow() };
    if !fg.is_null() && procs::covers_monitor(fg) {
        let known = LAST_FG.with(|c| c.borrow().iter().any(|l| l.hwnd == fg && l.covers));
        if !known {
            track_if_game(fg);
        }
    }
}

fn display_states(s: &State) -> Vec<crate::engine::MonitorState> {
    s.mons.iter().map(|m| m.state()).collect()
}

fn on_foreground(hwnd: HWND) {
    track_if_game(hwnd);
}

/// Remember `hwnd` as the current game if it is one (fullscreen, or has a rule). Ordinary
/// windows the user Alt-Tabs to don't replace it.
fn track_if_game(hwnd: HWND) {
    let Some(exe) = procs::exe_of_window(hwnd) else { return };
    let covers = procs::covers_monitor(hwnd);
    let candidate = with_state(|s| crate::engine::is_game_candidate(&exe, covers, &s.cfg))
        // State busy (mid display change): decide without the rule list.
        .unwrap_or_else(|| crate::engine::is_game_candidate(&exe, covers, &Config::default()));
    if candidate {
        let device = display::device_of_hmonitor(procs::hmonitor_of(hwnd)).unwrap_or_default();
        LAST_FG.with(|c| {
            let mut v = c.borrow_mut();
            let changed = v.iter().find(|l| l.device == device).map(|l| l.exe != exe).unwrap_or(true);
            if changed {
                log::write(&format!("current game on {device}: {exe} (fullscreen={covers})"));
            }
            v.retain(|l| l.device != device);
            v.push(LastFg { exe, hwnd, covers, device });
        });
    }
}

/// The user changed `m` from `old_hz` to `m.hz`: let the engine remember it for the last game.
fn manual_change(s: &mut State, m: &Monitor, old_hz: u32) {
    // The current game on THIS monitor (a fullscreen app on another screen doesn't count).
    let fg = LAST_FG.with(|c| c.borrow().iter().find(|l| l.device.eq_ignore_ascii_case(&m.device)).map(|l| {
        let alive = unsafe { IsWindow(l.hwnd) } != 0;
        Foreground {
            exe: l.exe.clone(),
            monitor_id: display::monitor_id_for_hmonitor(procs::hmonitor_of(l.hwnd), &s.mons).unwrap_or_default(),
            covers_monitor: l.covers || (alive && procs::covers_monitor(l.hwnd)),
            running: procs::running_exes().contains(&l.exe),
        }
    }));
    let (acts, undo) = s.engine.on_manual_change(&m.state(), old_hz, m.hz, fg.as_ref(), &mut s.cfg);
    log::write(&match &fg {
        Some(f) => format!(
            "manual change {} {}->{} Hz; current game {} (running={}, fullscreen={}, same monitor={}) -> {}",
            m.name, old_hz, m.hz, f.exe, f.running, f.covers_monitor, f.monitor_id == m.id,
            if undo.is_some() { "saved for game" } else { "not saved" }
        ),
        None => format!("manual change {} {}->{} Hz; no current game -> not saved", m.name, old_hz, m.hz),
    });
    if let Some(u) = undo {
        s.undo = Some((u, Instant::now()));
    }
    exec(s, acts);
}

fn on_display_change(s: &mut State) {
    let new = display::list_monitors();
    for m in &new {
        let Some(old) = s.mons.iter().find(|o| o.id == m.id) else { continue };
        if old.hz == m.hz || old.w != m.w || old.h != m.h {
            continue;
        }
        if let Some(i) = s.expected.iter().position(|(id, hz)| *id == m.id && *hz == m.hz) {
            s.expected.remove(i);
            continue;
        }
        // A user change (Windows Settings, GPU control panel) is saved as the new Windows
        // default. A game switching modes in exclusive fullscreen is not, so it's ignored.
        if m.reg_hz != old.reg_hz && m.reg_hz == m.hz {
            let old_hz = old.hz;
            manual_change(s, m, old_hz);
        }
    }
    s.mons = new;
    update_tip(s);
    settings_ui::refresh();
}

/// Tray menu: pick a refresh rate for monitor `mi`.
fn choose_rate(s: &mut State, mi: usize, ri: usize) {
    let Some(m) = s.mons.get(mi).cloned() else { return };
    let Some(&hz) = m.rates.get(ri) else { return };
    if hz == m.hz {
        return;
    }
    let mut changed = m.clone();
    changed.hz = hz;
    manual_change(s, &changed, m.hz);
    let persist = !s.engine.has_override(&m.id);
    s.expected.push((m.id.clone(), hz));
    if let Err(e) = display::set_rate(&m.device, hz, persist) {
        log::write(&e);
        balloon(s, &format!("Couldn't switch {} to {hz} Hz.", m.name));
    }
    refresh_monitors(s);
}

/// A rule was just added/edited: if that game is already running, switch now.
pub fn apply_if_running(exe: &str) {
    with_state(|s| {
        if procs::running_exes().contains(exe) {
            let a = s.engine.on_started(exe, &s.cfg, &display_states(s));
            exec(s, a);
        }
    });
}

pub fn set_paused(s: &mut State, paused: bool) {
    s.cfg.settings.paused = paused;
    let acts = if paused {
        s.engine.take_all()
    } else {
        let running: Vec<String> = s.running.iter().cloned().collect();
        s.engine.reconcile_startup(&running, &s.cfg, &display_states(s))
    };
    exec(s, acts);
    save(s);
    update_tip(s);
}

fn undo_last(s: &mut State) {
    let Some((u, t)) = s.undo.take() else { return };
    if t.elapsed() > UNDO_WINDOW {
        return;
    }
    let msg = match s.cfg.apply_undo(&u.exe, &u.monitor_id, u.previous.clone()) {
        Some(prev) => format!("Undone. {} is back to {} Hz.", u.exe, prev),
        None => format!("Undone. Removed the rule for {}.", u.exe),
    };
    save(s);
    settings_ui::refresh();
    balloon(s, &msg);
}

fn show_menu(hwnd: HWND) {
    let Some(menu) = with_state(|s| unsafe {
        let menu = CreatePopupMenu();
        for (mi, m) in s.mons.iter().enumerate() {
            let sub = CreatePopupMenu();
            let first = CMD_RATE_BASE + mi * 100;
            let mut checked = 0;
            for (ri, hz) in m.rates.iter().enumerate() {
                AppendMenuW(sub, MF_STRING, first + ri, wide(&format!("{hz} Hz")).as_ptr());
                if *hz == m.hz {
                    checked = first + ri;
                }
            }
            if checked != 0 {
                CheckMenuRadioItem(sub, first as u32, (first + m.rates.len() - 1) as u32, checked as u32, MF_BYCOMMAND);
            }
            let mut label = m.label();
            if let Some(app) = s.engine.active_app(&m.id) {
                label.push_str(&format!("  ·  {app}"));
            }
            AppendMenuW(menu, MF_STRING | MF_POPUP, sub as usize, wide(&label).as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let flag = |on: bool| if on { MF_STRING | MF_CHECKED } else { MF_STRING };
        AppendMenuW(menu, flag(s.cfg.settings.paused), CMD_PAUSE, wide("Pause auto-switching").as_ptr());
        AppendMenuW(menu, flag(autostart::is_enabled()), CMD_AUTOSTART, wide("Start with Windows").as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_SETTINGS, wide("Settings…").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, CMD_EXIT, wide("Exit").as_ptr());
        menu
    }) else {
        return;
    };
    let cmd = unsafe {
        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        cmd as usize
    };
    match cmd {
        0 => {}
        CMD_PAUSE => {
            with_state(|s| set_paused(s, !s.cfg.settings.paused));
        }
        CMD_AUTOSTART => {
            if let Err(e) = autostart::set(!autostart::is_enabled()) {
                log::write(&e);
            }
            settings_ui::refresh();
        }
        CMD_SETTINGS => settings_ui::show(),
        CMD_EXIT => quit(hwnd),
        c if c >= CMD_RATE_BASE => {
            with_state(|s| choose_rate(s, (c - CMD_RATE_BASE) / 100, (c - CMD_RATE_BASE) % 100));
        }
        _ => {}
    }
}

pub fn quit(hwnd: HWND) {
    with_state(|s| {
        let a = s.engine.take_all();
        exec(s, a);
        save(s);
    });
    tray::remove(hwnd);
    settings_ui::close();
    unsafe { DestroyWindow(hwnd) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER if wp == TIMER_ID => {
            with_state(tick);
            recheck_foreground();
            0
        }
        WM_DISPLAYCHANGE => {
            with_state(on_display_change);
            0
        }
        tray::WM_TRAY => {
            match (lp & 0xFFFF) as u32 {
                WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT => show_menu(hwnd),
                NIN_BALLOONUSERCLICK => {
                    with_state(undo_last);
                }
                _ => {}
            }
            0
        }
        WM_SHOW_SETTINGS => {
            settings_ui::show();
            0
        }
        // Closed by Windows or another program (taskkill, sign-out): restore monitors like Exit.
        WM_CLOSE => {
            quit(hwnd);
            0
        }
        WM_QUERYENDSESSION => 1,
        // Shutting down / restarting / signing out: put monitors back before the process ends.
        WM_ENDSESSION if wp != 0 => {
            with_state(|s| {
                let a = s.engine.take_all();
                exec(s, a);
                save(s);
            });
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.with(|c| c.get()) => {
            with_state(|s| {
                tray::add(hwnd, "HzMatch");
                update_tip(s);
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn run(open_settings: bool) {
    unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES | ICC_LISTVIEW_CLASSES,
        };
        InitCommonControlsEx(&icc);
        let hinst = GetModuleHandleW(null());
        let class = wide(CLASS_NAME);
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        // A real (never shown) top-level window: message-only windows miss broadcasts such as
        // WM_DISPLAYCHANGE and TaskbarCreated.
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("HzMatch").as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        TASKBAR_CREATED.with(|c| c.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())));

        crate::config::migrate_from(&crate::config::old_config_dir(), &crate::config::config_dir());
        autostart::migrate_old_name();
        let path = config_path();
        let first_run = !path.exists();
        let cfg = Config::load_from(&path);
        let engine = Engine::new(&cfg.overrides);
        let running = procs::running_exes();
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                hwnd,
                cfg,
                engine,
                mons: display::list_monitors(),
                running,
                expected: Vec::new(),
                undo: None,
            })
        });
        tray::add(hwnd, "HzMatch");
        with_state(|s| {
            let running: Vec<String> = s.running.iter().cloned().collect();
            let a = s.engine.reconcile_startup(&running, &s.cfg, &display_states(s));
            exec(s, a);
            if first_run {
                save(s);
            }
            update_tip(s);
        });
        procs::install_foreground_hook(on_foreground);
        SetTimer(hwnd, TIMER_ID, POLL_MS, None);
        // Start with Windows is on by default: HzMatch is only useful while it's running.
        // (Only on a brand-new install; afterwards the user's choice is kept.)
        if first_run {
            if let Err(e) = autostart::set(true) {
                log::write(&e);
            }
        }
        autostart::refresh();
        log::write("started");

        if open_settings {
            settings_ui::show();
        }
        if first_run {
            tray::balloon(hwnd, "HzMatch is running", "It runs in the background from the tray (^ by the clock) and starts with Windows. Click the icon for options.");
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let dlg = settings_ui::hwnd();
            if !dlg.is_null() && IsDialogMessageW(dlg, &msg) != 0 {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
