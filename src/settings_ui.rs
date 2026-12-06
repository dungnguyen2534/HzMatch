//! Settings window and the add/edit game dialog (plain Win32 controls, DPI-scaled).

use crate::app::{self, with_state};
use crate::config::Rule;
use crate::display::{wide, Monitor};
use crate::{autostart, log, procs};
use std::cell::{Cell, RefCell};
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MAIN_CLASS: &str = "HzMatchSettings";
const EDIT_CLASS: &str = "HzMatchEditor";
const WM_REFRESH: u32 = WM_APP + 10;

// Settings window control ids.
const ID_MONS: usize = 101;
const ID_RULES: usize = 102;
const ID_ADD: usize = 103;
const ID_EDIT: usize = 104;
const ID_REMOVE: usize = 105;
const ID_HINT: usize = 106;
const ID_NOTIFY: usize = 107;
const ID_AUTOSTART: usize = 108;
const ID_PAUSE: usize = 109;
const ID_CLOSE: usize = 110;
// Editor control ids.
const ID_APP: usize = 201;
const ID_MON: usize = 202;
const ID_RATE: usize = 203;
const ID_EHINT: usize = 204;

const SEP: &str = "  —  ";

thread_local! {
    static MAIN: Cell<HWND> = const { Cell::new(null_mut()) };
    static EDITOR: Cell<HWND> = const { Cell::new(null_mut()) };
    /// UI font per DPI (each monitor can have its own scaling).
    static FONTS: RefCell<Vec<(u32, HFONT)>> = const { RefCell::new(Vec::new()) };
    /// Every child control with its 96-DPI rect, so windows can re-layout on DPI change.
    static LAYOUT: RefCell<Vec<(HWND, HWND, [i32; 4])>> = const { RefCell::new(Vec::new()) };
    /// List-view column widths at 96 DPI.
    static COLUMNS: RefCell<Vec<(HWND, Vec<i32>)>> = const { RefCell::new(Vec::new()) };
    static EDIT_CTX: RefCell<Option<EditCtx>> = const { RefCell::new(None) };
}

struct EditCtx {
    /// (exe, monitor_id) of the rule being edited; None when adding.
    editing: Option<(String, String)>,
    apps: Vec<procs::WindowApp>,
    mons: Vec<Monitor>,
}

/// The window that should get dialog keyboard navigation (Tab, Enter, Esc).
pub fn hwnd() -> HWND {
    let e = EDITOR.with(|c| c.get());
    if !e.is_null() {
        e
    } else {
        MAIN.with(|c| c.get())
    }
}

/// Ask the settings window to reload (posted, so it's safe to call while app state is borrowed).
pub fn refresh() {
    let h = MAIN.with(|c| c.get());
    if !h.is_null() {
        unsafe { PostMessageW(h, WM_REFRESH, 0, 0) };
    }
}

pub fn close() {
    for h in [EDITOR.with(|c| c.get()), MAIN.with(|c| c.get())] {
        if !h.is_null() {
            unsafe { DestroyWindow(h) };
        }
    }
}

// ---------- small Win32 helpers ----------

fn dpi_of(hwnd: HWND) -> u32 {
    unsafe { GetDpiForWindow(hwnd) }.max(96)
}

fn scale(hwnd: HWND, v: i32) -> i32 {
    v * dpi_of(hwnd) as i32 / 96
}

fn font_for(dpi: u32) -> HFONT {
    if let Some(f) = FONTS.with(|c| c.borrow().iter().find(|(d, _)| *d == dpi).map(|(_, f)| *f)) {
        return f;
    }
    unsafe {
        let mut ncm: NONCLIENTMETRICSW = zeroed();
        ncm.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
        windows_sys::Win32::UI::HiDpi::SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, ncm.cbSize, (&mut ncm as *mut NONCLIENTMETRICSW).cast(), 0, dpi);
        let f = CreateFontIndirectW(&ncm.lfMessageFont);
        FONTS.with(|c| c.borrow_mut().push((dpi, f)));
        f
    }
}

/// WM_DPICHANGED: move/resize to Windows' suggested rect, then rescale every control and font.
fn on_dpi_changed(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    let dpi = ((wp & 0xFFFF) as u32).max(96);
    let s = |v: i32| v * dpi as i32 / 96;
    unsafe {
        let r = &*(lp as *const RECT);
        SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        let font = font_for(dpi);
        let items: Vec<(HWND, [i32; 4])> =
            LAYOUT.with(|c| c.borrow().iter().filter(|(top, _, _)| *top == hwnd).map(|(_, h, r)| (*h, *r)).collect());
        for (h, [x, y, w, ht]) in items {
            SetWindowPos(h, null_mut(), s(x), s(y), s(w), s(ht), SWP_NOZORDER | SWP_NOACTIVATE);
            SendMessageW(h, WM_SETFONT, font as WPARAM, 1);
            let cols = COLUMNS.with(|c| c.borrow().iter().find(|(lv, _)| *lv == h).map(|(_, w)| w.clone()));
            for (i, w) in cols.unwrap_or_default().iter().enumerate() {
                SendMessageW(h, LVM_SETCOLUMNWIDTH, i, s(*w) as LPARAM);
            }
        }
        InvalidateRect(hwnd, null(), 1);
    }
}

/// Forget layout records of a window being destroyed.
fn forget_layout(top: HWND) {
    let children: Vec<HWND> = LAYOUT.with(|c| {
        let mut v = c.borrow_mut();
        let kids = v.iter().filter(|(t, _, _)| *t == top).map(|(_, h, _)| *h).collect();
        v.retain(|(t, _, _)| *t != top);
        kids
    });
    COLUMNS.with(|c| c.borrow_mut().retain(|(lv, _)| !children.contains(lv)));
}

#[allow(clippy::too_many_arguments)]
fn ctl(parent: HWND, class: &str, text: &str, style: u32, x: i32, y: i32, w: i32, h: i32, id: usize) -> HWND {
    unsafe {
        let hwnd = CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            scale(parent, x),
            scale(parent, y),
            scale(parent, w),
            scale(parent, h),
            parent,
            id as HMENU,
            GetModuleHandleW(null()),
            null(),
        );
        SendMessageW(hwnd, WM_SETFONT, font_for(dpi_of(parent)) as WPARAM, 1);
        LAYOUT.with(|c| c.borrow_mut().push((parent, hwnd, [x, y, w, h])));
        hwnd
    }
}

fn item(parent: HWND, id: usize) -> HWND {
    unsafe { GetDlgItem(parent, id as i32) }
}

fn get_text(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn set_text(h: HWND, s: &str) {
    unsafe { SetWindowTextW(h, wide(s).as_ptr()) };
}

fn set_check(h: HWND, on: bool) {
    unsafe { SendMessageW(h, BM_SETCHECK, if on { 1 } else { 0 }, 0) };
}

fn is_checked(h: HWND) -> bool {
    unsafe { SendMessageW(h, BM_GETCHECK, 0, 0) == 1 }
}

fn lv_init(lv: HWND, parent: HWND, cols: &[(&str, i32)]) {
    unsafe {
        let ex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
        SendMessageW(lv, LVM_SETEXTENDEDLISTVIEWSTYLE, ex as WPARAM, ex as LPARAM);
        for (i, (name, w)) in cols.iter().enumerate() {
            let text = wide(name);
            let mut c: LVCOLUMNW = zeroed();
            c.mask = LVCF_TEXT | LVCF_WIDTH;
            c.cx = scale(parent, *w);
            c.pszText = text.as_ptr() as *mut u16;
            SendMessageW(lv, LVM_INSERTCOLUMNW, i, &c as *const _ as LPARAM);
        }
    }
    COLUMNS.with(|c| c.borrow_mut().push((lv, cols.iter().map(|(_, w)| *w).collect())));
}

fn lv_fill(lv: HWND, rows: &[Vec<String>]) {
    unsafe {
        let sel = lv_selected(lv);
        SendMessageW(lv, LVM_DELETEALLITEMS, 0, 0);
        for (r, row) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let text = wide(cell);
                let mut it: LVITEMW = zeroed();
                it.mask = LVIF_TEXT;
                it.iItem = r as i32;
                it.iSubItem = c as i32;
                it.pszText = text.as_ptr() as *mut u16;
                let msg = if c == 0 { LVM_INSERTITEMW } else { LVM_SETITEMTEXTW };
                SendMessageW(lv, msg, r, &it as *const _ as LPARAM);
            }
        }
        if let Some(i) = sel.filter(|&i| i < rows.len()) {
            let mut it: LVITEMW = zeroed();
            it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            it.state = LVIS_SELECTED | LVIS_FOCUSED;
            SendMessageW(lv, LVM_SETITEMSTATE, i, &it as *const _ as LPARAM);
        }
    }
}

fn lv_selected(lv: HWND) -> Option<usize> {
    let i = unsafe { SendMessageW(lv, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as LPARAM) };
    (i >= 0).then_some(i as usize)
}

fn cb_add(cb: HWND, s: &str) {
    unsafe { SendMessageW(cb, CB_ADDSTRING, 0, wide(s).as_ptr() as LPARAM) };
}

fn cb_sel(cb: HWND) -> Option<usize> {
    let i = unsafe { SendMessageW(cb, CB_GETCURSEL, 0, 0) };
    (i >= 0).then_some(i as usize)
}

fn cb_set(cb: HWND, i: usize) {
    unsafe { SendMessageW(cb, CB_SETCURSEL, i, 0) };
}

fn register(class: &str, proc_: WNDPROC) {
    unsafe {
        let name = wide(class);
        let mut wc: WNDCLASSEXW = zeroed();
        wc.cbSize = size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = proc_;
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = name.as_ptr();
        wc.hbrBackground = (COLOR_WINDOW + 1) as usize as HBRUSH;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = crate::tray::app_icon(32);
        wc.hIconSm = crate::tray::app_icon(16);
        RegisterClassExW(&wc);
    }
}

/// Creates a top-level window with the given client size (96-DPI units), centered.
fn create_top(class: &str, title: &str, cw: i32, ch: i32, owner: HWND) -> HWND {
    unsafe {
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            wide(class).as_ptr(),
            wide(title).as_ptr(),
            if owner.is_null() { style } else { style & !WS_MINIMIZEBOX },
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            100,
            100,
            owner,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        let dpi = GetDpiForWindow(hwnd).max(96);
        let mut r = RECT { left: 0, top: 0, right: scale(hwnd, cw), bottom: scale(hwnd, ch) };
        windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut r, style, 0, WS_EX_CONTROLPARENT, dpi);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let mut work: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        let x = work.left + ((work.right - work.left) - w) / 2;
        let y = work.top + ((work.bottom - work.top) - h) / 2;
        SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER);
        hwnd
    }
}

// ---------- settings window ----------

pub fn show() {
    let existing = MAIN.with(|c| c.get());
    if !existing.is_null() {
        unsafe {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
        }
        return;
    }
    register(MAIN_CLASS, Some(main_proc));
    let hwnd = create_top(MAIN_CLASS, "HzMatch Settings", 640, 520, null_mut());
    MAIN.with(|c| c.set(hwnd));
    let label = |text: &str, y: i32, h: i32| ctl(hwnd, "STATIC", text, 0, 16, y, 608, h, 0);
    label("Monitors", 12, 18);
    let mons = ctl(hwnd, WC_LISTVIEW_S, "", WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_NOSORTHEADER, 16, 32, 608, 96, ID_MONS);
    lv_init(mons, hwnd, &[("Monitor", 230), ("Resolution", 110), ("Refresh rate", 100), ("Controlled by", 160)]);
    label("Game rules: when one of these apps starts, its monitor switches to the chosen refresh rate.\nIt switches back when the app closes (Alt-Tab keeps the game's rate).", 142, 36);
    let rules = ctl(
        hwnd,
        WC_LISTVIEW_S,
        "",
        WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS | LVS_NOSORTHEADER,
        16,
        182,
        608,
        170,
        ID_RULES,
    );
    lv_init(rules, hwnd, &[("Game (exe)", 250), ("Monitor", 230), ("Refresh rate", 100)]);
    ctl(hwnd, "BUTTON", "Add game…", WS_TABSTOP | BS_PUSHBUTTON as u32, 16, 362, 120, 28, ID_ADD);
    ctl(hwnd, "BUTTON", "Edit…", WS_TABSTOP | BS_PUSHBUTTON as u32, 144, 362, 90, 28, ID_EDIT);
    ctl(hwnd, "BUTTON", "Remove", WS_TABSTOP | BS_PUSHBUTTON as u32, 242, 362, 90, 28, ID_REMOVE);
    ctl(hwnd, "STATIC", "", 0, 16, 400, 608, 36, ID_HINT);
    let cb = |text: &str, x: i32, w: i32, id: usize| ctl(hwnd, "BUTTON", text, WS_TABSTOP | BS_AUTOCHECKBOX as u32, x, 444, w, 22, id);
    cb("Show notifications", 16, 170, ID_NOTIFY);
    cb("Start with Windows", 196, 170, ID_AUTOSTART);
    cb("Pause auto-switching", 376, 200, ID_PAUSE);
    ctl(hwnd, "BUTTON", "Close", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 534, 480, 90, 28, ID_CLOSE);
    reload(hwnd);
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

const WC_LISTVIEW_S: &str = "SysListView32";

fn reload(hwnd: HWND) {
    let Some((mon_rows, rule_rows, notify, paused)) = with_state(|s| {
        let mon_rows: Vec<Vec<String>> = s
            .mons
            .iter()
            .map(|m| {
                vec![
                    m.name.clone(),
                    format!("{}×{}", m.w, m.h),
                    format!("{} Hz", m.hz),
                    s.engine.active_app(&m.id).unwrap_or_else(|| "—".into()),
                ]
            })
            .collect();
        let rule_rows: Vec<Vec<String>> = s
            .cfg
            .rules
            .iter()
            .map(|r| {
                let connected = s.mons.iter().find(|m| m.id == r.monitor_id);
                let mon = match connected {
                    Some(m) => m.name.clone(),
                    None => format!("{} (not connected)", r.monitor_name),
                };
                let ok = connected.map(|m| m.rates.contains(&r.hz)).unwrap_or(true);
                let hz = if ok { format!("{} Hz", r.hz) } else { format!("{} Hz ⚠ not available", r.hz) };
                vec![r.exe.clone(), mon, hz]
            })
            .collect();
        (mon_rows, rule_rows, s.cfg.settings.notifications, s.cfg.settings.paused)
    }) else {
        return;
    };
    lv_fill(item(hwnd, ID_MONS), &mon_rows);
    lv_fill(item(hwnd, ID_RULES), &rule_rows);
    set_check(item(hwnd, ID_NOTIFY), notify);
    set_check(item(hwnd, ID_AUTOSTART), autostart::is_enabled());
    set_check(item(hwnd, ID_PAUSE), paused);
    update_hint(hwnd);
}

fn selected_rule(hwnd: HWND) -> Option<Rule> {
    let i = lv_selected(item(hwnd, ID_RULES))?;
    with_state(|s| s.cfg.rules.get(i).cloned()).flatten()
}

fn update_hint(hwnd: HWND) {
    let sel = selected_rule(hwnd);
    let text = match &sel {
        Some(r) => format!("Tip: turn on V-Sync in game and cap fps to {} for the smoothest frame pacing.", r.hz),
        None if with_state(|s| s.cfg.rules.is_empty()).unwrap_or(true) => {
            "No games yet. Click “Add game…”, or just change the refresh rate from the tray icon while your game is running in fullscreen: HzMatch remembers it.".into()
        }
        None => "Select a game to edit or remove it. Double-click to edit.".into(),
    };
    set_text(item(hwnd, ID_HINT), &text);
    unsafe {
        EnableWindow(item(hwnd, ID_EDIT), sel.is_some() as i32);
        EnableWindow(item(hwnd, ID_REMOVE), sel.is_some() as i32);
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_REFRESH => {
            reload(hwnd);
            0
        }
        WM_CTLCOLORSTATIC => {
            SetBkMode(wp as HDC, TRANSPARENT as i32);
            GetSysColorBrush(COLOR_WINDOW) as LRESULT
        }
        WM_NOTIFY => {
            let nm = &*(lp as *const NMHDR);
            if nm.idFrom == ID_RULES {
                if nm.code == LVN_ITEMCHANGED {
                    update_hint(hwnd);
                } else if nm.code == NM_DBLCLK {
                    if let Some(r) = selected_rule(hwnd) {
                        open_editor(hwnd, Some(r));
                    }
                }
            }
            0
        }
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            match id {
                ID_ADD => open_editor(hwnd, None),
                ID_EDIT => {
                    if let Some(r) = selected_rule(hwnd) {
                        open_editor(hwnd, Some(r));
                    }
                }
                ID_REMOVE => {
                    if let Some(r) = selected_rule(hwnd) {
                        with_state(|s| {
                            s.cfg.remove_rule(&r.exe, &r.monitor_id);
                            app::save(s);
                        });
                        reload(hwnd);
                    }
                }
                ID_NOTIFY => {
                    let on = is_checked(item(hwnd, ID_NOTIFY));
                    with_state(|s| {
                        s.cfg.settings.notifications = on;
                        app::save(s);
                    });
                }
                ID_AUTOSTART => {
                    if let Err(e) = autostart::set(is_checked(item(hwnd, ID_AUTOSTART))) {
                        log::write(&e);
                    }
                }
                ID_PAUSE => {
                    let on = is_checked(item(hwnd, ID_PAUSE));
                    with_state(|s| app::set_paused(s, on));
                    reload(hwnd);
                }
                ID_CLOSE | 2 /* IDCANCEL (Esc) */ => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_DPICHANGED => {
            on_dpi_changed(hwnd, wp, lp);
            0
        }
        WM_DESTROY => {
            forget_layout(hwnd);
            MAIN.with(|c| c.set(null_mut()));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ---------- add / edit dialog ----------

fn open_editor(owner: HWND, rule: Option<Rule>) {
    if !EDITOR.with(|c| c.get()).is_null() {
        return;
    }
    let mons = with_state(|s| s.mons.clone()).unwrap_or_default();
    if mons.is_empty() {
        return;
    }
    let apps = procs::windowed_apps();
    register(EDIT_CLASS, Some(edit_proc));
    let title = if rule.is_some() { "Edit game" } else { "Add game" };
    let hwnd = create_top(EDIT_CLASS, title, 440, 270, owner);
    EDITOR.with(|c| c.set(hwnd));
    let label = |text: &str, y: i32| ctl(hwnd, "STATIC", text, 0, 16, y, 408, 18, 0);
    label("Game: pick a running app, or type its .exe name (Task Manager → Details)", 14);
    let app = ctl(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWN as u32 | CBS_AUTOHSCROLL as u32, 16, 36, 408, 240, ID_APP);
    label("Monitor", 74);
    let mon = ctl(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, 16, 96, 408, 200, ID_MON);
    label("Refresh rate", 134);
    ctl(hwnd, "COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, 16, 156, 200, 240, ID_RATE);
    ctl(hwnd, "STATIC", "", 0, 16, 194, 408, 34, ID_EHINT);
    ctl(hwnd, "BUTTON", "Save", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 236, 232, 90, 28, 1 /* IDOK */);
    ctl(hwnd, "BUTTON", "Cancel", WS_TABSTOP | BS_PUSHBUTTON as u32, 334, 232, 90, 28, 2 /* IDCANCEL */);

    for a in &apps {
        cb_add(app, &format!("{}{SEP}{}", a.exe, a.title));
    }
    for m in &mons {
        cb_add(mon, &format!("{} ({}×{})", m.name, m.w, m.h));
    }
    let (mi, hz) = match &rule {
        Some(r) => {
            set_text(app, &r.exe);
            (mons.iter().position(|m| m.id == r.monitor_id).unwrap_or(0), Some(r.hz))
        }
        None => (0, None),
    };
    cb_set(mon, mi);
    EDIT_CTX.with(|c| {
        *c.borrow_mut() = Some(EditCtx { editing: rule.map(|r| (r.exe, r.monitor_id)), apps, mons });
    });
    fill_rates(hwnd, hz);
    unsafe {
        EnableWindow(owner, 0);
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(app);
    }
}

/// Fill the refresh-rate list for the selected monitor and select `want` (or 60, or current).
fn fill_rates(hwnd: HWND, want: Option<u32>) {
    let rate = item(hwnd, ID_RATE);
    let Some(mi) = cb_sel(item(hwnd, ID_MON)) else { return };
    let Some(m) = EDIT_CTX.with(|c| c.borrow().as_ref().and_then(|x| x.mons.get(mi).cloned())) else { return };
    unsafe { SendMessageW(rate, CB_RESETCONTENT, 0, 0) };
    for hz in &m.rates {
        let mut text = format!("{hz} Hz");
        if *hz >= 90 && hz % 2 == 0 {
            text.push_str(&format!("  (also smooth at {} fps)", hz / 2));
        }
        cb_add(rate, &text);
    }
    let pick = want
        .and_then(|w| m.rates.iter().position(|r| *r == w))
        .or_else(|| m.rates.iter().position(|r| *r == 60))
        .or_else(|| m.rates.iter().position(|r| *r == m.hz))
        .unwrap_or(0);
    cb_set(rate, pick);
    update_editor_hint(hwnd);
}

fn selected_hz(hwnd: HWND) -> Option<(Monitor, u32)> {
    let mi = cb_sel(item(hwnd, ID_MON))?;
    let ri = cb_sel(item(hwnd, ID_RATE))?;
    EDIT_CTX.with(|c| {
        let ctx = c.borrow();
        let m = ctx.as_ref()?.mons.get(mi)?.clone();
        let hz = *m.rates.get(ri)?;
        Some((m, hz))
    })
}

fn update_editor_hint(hwnd: HWND) {
    if let Some((_, hz)) = selected_hz(hwnd) {
        set_text(item(hwnd, ID_EHINT), &format!("Tip: turn on V-Sync in game and cap fps to {hz}."));
    }
}

/// "Game.exe  —  Window title" or a typed name -> "game.exe".
fn parse_exe(text: &str) -> Option<String> {
    let name = text.split(SEP).next()?.trim().trim_matches('"');
    let name = name.rsplit(['\\', '/']).next()?.trim();
    if name.is_empty() {
        return None;
    }
    let mut name = name.to_lowercase();
    if !name.ends_with(".exe") {
        name.push_str(".exe");
    }
    Some(name)
}

fn save_editor(hwnd: HWND) {
    let Some(exe) = parse_exe(&get_text(item(hwnd, ID_APP))) else {
        set_text(item(hwnd, ID_EHINT), "Please pick a game or type its .exe name.");
        return;
    };
    let Some((m, hz)) = selected_hz(hwnd) else { return };
    let editing = EDIT_CTX.with(|c| c.borrow().as_ref().and_then(|x| x.editing.clone()));
    with_state(|s| {
        if let Some((old_exe, old_mon)) = editing {
            s.cfg.remove_rule(&old_exe, &old_mon);
        }
        s.cfg.upsert_rule(Rule { exe: exe.clone(), monitor_id: m.id.clone(), monitor_name: m.name.clone(), hz });
        app::save(s);
    });
    // If the game is already running, switch now instead of waiting for the next launch.
    app::apply_if_running(&exe);
    unsafe { DestroyWindow(hwnd) };
}

unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CTLCOLORSTATIC => {
            SetBkMode(wp as HDC, TRANSPARENT as i32);
            GetSysColorBrush(COLOR_WINDOW) as LRESULT
        }
        WM_COMMAND => {
            let id = wp & 0xFFFF;
            let code = ((wp >> 16) & 0xFFFF) as u32;
            match (id, code) {
                (ID_APP, CBN_SELCHANGE) => {
                    // Default the monitor to where the picked app's window is.
                    let ai = cb_sel(item(hwnd, ID_APP));
                    let mi = EDIT_CTX.with(|c| {
                        let ctx = c.borrow();
                        let ctx = ctx.as_ref()?;
                        let a = ctx.apps.get(ai?)?;
                        let dev = crate::display::device_of_hmonitor(a.hmonitor)?;
                        ctx.mons.iter().position(|m| m.device.eq_ignore_ascii_case(&dev))
                    });
                    if let Some(mi) = mi {
                        cb_set(item(hwnd, ID_MON), mi);
                        fill_rates(hwnd, None);
                    }
                }
                (ID_MON, CBN_SELCHANGE) => fill_rates(hwnd, None),
                (ID_RATE, CBN_SELCHANGE) => update_editor_hint(hwnd),
                (1, _) => save_editor(hwnd),
                (2, _) => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DPICHANGED => {
            on_dpi_changed(hwnd, wp, lp);
            0
        }
        WM_DESTROY => {
            forget_layout(hwnd);
            EDITOR.with(|c| c.set(null_mut()));
            EDIT_CTX.with(|c| *c.borrow_mut() = None);
            let main = MAIN.with(|c| c.get());
            if !main.is_null() {
                EnableWindow(main, 1);
                SetForegroundWindow(main);
                reload(main);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_exe;

    #[test]
    fn parse_exe_variants() {
        assert_eq!(parse_exe("EldenRing.exe  —  ELDEN RING™").as_deref(), Some("eldenring.exe"));
        assert_eq!(parse_exe("re9").as_deref(), Some("re9.exe"));
        assert_eq!(parse_exe("  Ghost of Tsushima.exe ").as_deref(), Some("ghost of tsushima.exe"));
        assert_eq!(parse_exe("\"C:\\Games\\x\\game.exe\"").as_deref(), Some("game.exe"));
        assert_eq!(parse_exe("   "), None);
    }
}
