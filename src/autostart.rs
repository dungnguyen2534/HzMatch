//! "Start with Windows": HKCU\Software\Microsoft\Windows\CurrentVersion\Run\HzMatch

use crate::display::{from_wide, wide};
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "HzMatch";

fn get_value(name: &str) -> Option<String> {
    let (key, name) = (wide(RUN_KEY), wide(name));
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr().cast(), &mut size)
    };
    (r == 0).then(|| from_wide(&buf))
}

fn set_value(name: &str, data: Option<&str>) -> Result<(), String> {
    let (key, name_w) = (wide(RUN_KEY), wide(name));
    let r = unsafe {
        match data {
            Some(d) => {
                let d = wide(d);
                RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name_w.as_ptr(), REG_SZ, d.as_ptr().cast(), (d.len() * 2) as u32)
            }
            None => match RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name_w.as_ptr()) {
                2 => 0, // ERROR_FILE_NOT_FOUND: already absent
                r => r,
            },
        }
    };
    if r == 0 {
        Ok(())
    } else {
        Err(format!("registry error {r} for {name}"))
    }
}

fn command() -> String {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    format!("\"{exe}\" --tray")
}

pub fn is_enabled() -> bool {
    get_value(VALUE).is_some()
}

pub fn set(enabled: bool) -> Result<(), String> {
    set_value(VALUE, enabled.then(command).as_deref())
}

/// Carry "Start with Windows" over from the app's old name (AutoHz).
pub fn migrate_old_name() {
    if get_value("AutoHz").is_some() {
        let _ = set_value("AutoHz", None);
        let _ = set(true);
    }
}

/// If enabled but pointing at an old location (exe was moved), point it at this exe.
pub fn refresh() {
    if let Some(v) = get_value(VALUE) {
        if v != command() {
            let _ = set(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_roundtrip() {
        let n = "HzMatchTest";
        set_value(n, None).unwrap();
        assert_eq!(get_value(n), None);
        set_value(n, Some("\"C:\\x y\\a.exe\" --tray")).unwrap();
        assert_eq!(get_value(n).as_deref(), Some("\"C:\\x y\\a.exe\" --tray"));
        set_value(n, None).unwrap();
        assert_eq!(get_value(n), None);
    }
}
