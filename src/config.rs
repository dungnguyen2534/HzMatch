//! Persistent settings: per-app rules, preferences, and active overrides (for crash recovery).

use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Rule {
    /// Executable name, always lowercase (e.g. `eldenring.exe`).
    pub exe: String,
    /// Stable monitor device id.
    pub monitor_id: String,
    /// Friendly monitor name, for display only.
    pub monitor_name: String,
    pub hz: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub notifications: bool,
    pub paused: bool,
    /// Extra exe names never auto-remembered.
    pub ignore: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { notifications: true, paused: false, ignore: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SavedOverride {
    pub monitor_id: String,
    pub original_hz: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    pub rules: Vec<Rule>,
    pub settings: Settings,
    pub overrides: Vec<SavedOverride>,
    /// The file exists but couldn't be read (locked, permissions). Never overwrite it.
    #[serde(skip)]
    pub read_only: bool,
}

impl Config {
    /// Loads config. Missing file -> defaults. Corrupt file -> defaults, and the bad file is
    /// copied to `<name>.bak` so the user can recover it.
    pub fn load_from(path: &Path) -> Config {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Config::default(),
            Err(_) => return Config { read_only: true, ..Config::default() },
        };
        let text = String::from_utf8_lossy(&bytes);
        // Editors like Notepad may save a UTF-8 BOM.
        match serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
            Ok(mut c) => {
                for r in &mut c.rules {
                    r.exe = r.exe.to_lowercase();
                }
                c
            }
            Err(_) => {
                let mut bak = path.as_os_str().to_owned();
                bak.push(".bak");
                let _ = std::fs::copy(path, PathBuf::from(bak));
                Config::default()
            }
        }
    }

    /// Atomic-ish save: write a temp file then rename over the target.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        if self.read_only {
            return Err(io::Error::other("config.json could not be read at startup; not overwriting it"));
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    /// Inserts or replaces the rule keyed by (exe, monitor_id). Returns the replaced rule.
    pub fn upsert_rule(&mut self, mut r: Rule) -> Option<Rule> {
        r.exe = r.exe.to_lowercase();
        if let Some(existing) =
            self.rules.iter_mut().find(|x| x.exe == r.exe && x.monitor_id == r.monitor_id)
        {
            return Some(std::mem::replace(existing, r));
        }
        self.rules.push(r);
        None
    }

    pub fn remove_rule(&mut self, exe: &str, monitor_id: &str) -> Option<Rule> {
        let exe = exe.to_lowercase();
        let i = self.rules.iter().position(|x| x.exe == exe && x.monitor_id == monitor_id)?;
        Some(self.rules.remove(i))
    }

    /// Undo an auto-remembered rule: restore `previous` (returns its hz) or remove the rule.
    pub fn apply_undo(&mut self, exe: &str, monitor_id: &str, previous: Option<Rule>) -> Option<u32> {
        match previous {
            Some(prev) => {
                let hz = prev.hz;
                self.upsert_rule(prev);
                Some(hz)
            }
            None => {
                self.remove_rule(exe, monitor_id);
                None
            }
        }
    }

    pub fn rules_for(&self, exe: &str) -> Vec<&Rule> {
        let exe = exe.to_lowercase();
        self.rules.iter().filter(|r| r.exe == exe).collect()
    }
}

/// `%APPDATA%\HzMatch`
pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("HzMatch")
}

/// One-time move from the app's old name (AutoHz): copies `config.json` from `old_dir` to
/// `new_dir` if the new one doesn't exist yet. Returns true if it copied.
pub fn migrate_from(old_dir: &Path, new_dir: &Path) -> bool {
    let (old, new) = (old_dir.join("config.json"), new_dir.join("config.json"));
    if new.exists() || !old.exists() {
        return false;
    }
    std::fs::create_dir_all(new_dir).is_ok() && std::fs::copy(&old, &new).is_ok()
}

/// `%APPDATA%\AutoHz` (the app's previous name).
pub fn old_config_dir() -> PathBuf {
    config_dir().with_file_name("AutoHz")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(exe: &str, mon: &str, hz: u32) -> Rule {
        Rule { exe: exe.into(), monitor_id: mon.into(), monitor_name: "M".into(), hz }
    }

    fn tempdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hzmatch-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn upsert_replaces_same_exe_and_monitor() {
        let mut c = Config::default();
        assert_eq!(c.upsert_rule(rule("game.exe", "m1", 60)), None);
        let old = c.upsert_rule(rule("game.exe", "m1", 50));
        assert_eq!(old.unwrap().hz, 60);
        assert_eq!(c.rules.len(), 1);
        assert_eq!(c.rules[0].hz, 50);
    }

    #[test]
    fn upsert_case_insensitive() {
        let mut c = Config::default();
        c.upsert_rule(rule("Game.EXE", "m1", 60));
        c.upsert_rule(rule("game.exe", "m1", 75));
        assert_eq!(c.rules.len(), 1);
        assert_eq!(c.rules[0].exe, "game.exe");
        assert_eq!(c.rules_for("GAME.exe").len(), 1);
    }

    #[test]
    fn separate_monitors_separate_rules() {
        let mut c = Config::default();
        c.upsert_rule(rule("game.exe", "m1", 60));
        c.upsert_rule(rule("game.exe", "m2", 75));
        assert_eq!(c.rules_for("game.exe").len(), 2);
        assert_eq!(c.remove_rule("GAME.EXE", "m1").unwrap().hz, 60);
        assert_eq!(c.rules.len(), 1);
    }

    #[test]
    fn apply_undo_restores_or_removes() {
        let mut c = Config::default();
        c.upsert_rule(rule("game.exe", "m1", 50));
        assert_eq!(c.apply_undo("game.exe", "m1", Some(rule("game.exe", "m1", 60))), Some(60));
        assert_eq!(c.rules[0].hz, 60);
        assert_eq!(c.apply_undo("GAME.exe", "m1", None), None);
        assert!(c.rules.is_empty());
    }

    #[test]
    fn roundtrip_save_load() {
        let d = tempdir("roundtrip");
        let p = d.join("config.json");
        let mut c = Config::default();
        c.upsert_rule(rule("a.exe", "m1", 60));
        c.settings.paused = true;
        c.overrides.push(SavedOverride { monitor_id: "m1".into(), original_hz: 144 });
        c.save_to(&p).unwrap();
        assert_eq!(Config::load_from(&p), c);
    }

    #[test]
    fn corrupt_file_gives_default_and_bak() {
        let d = tempdir("corrupt");
        let p = d.join("config.json");
        std::fs::write(&p, "{nope").unwrap();
        assert_eq!(Config::load_from(&p), Config::default());
        assert!(d.join("config.json.bak").exists());
    }

    #[test]
    fn missing_file_gives_default() {
        let d = tempdir("missing");
        let c = Config::load_from(&d.join("config.json"));
        assert!(c.settings.notifications);
        assert!(!c.settings.paused);
        assert!(c.rules.is_empty());
    }

    #[test]
    fn invalid_utf8_backs_up_instead_of_silent_reset() {
        let d = tempdir("ansi");
        let p = d.join("config.json");
        std::fs::write(&p, [b'{', 0xff, 0xfe, b'x']).unwrap();
        assert_eq!(Config::load_from(&p).rules.len(), 0);
        assert!(d.join("config.json.bak").exists());
    }

    #[test]
    fn unreadable_config_is_never_overwritten() {
        let d = tempdir("unreadable");
        let p = d.join("config.json");
        std::fs::create_dir_all(&p).unwrap(); // reading a directory fails like a locked file
        let c = Config::load_from(&p);
        assert!(c.read_only);
        assert!(c.save_to(&p).is_err());
    }

    #[test]
    fn migrate_copies_old_config_once() {
        let d = tempdir("migrate");
        let (old, new) = (d.join("AutoHz"), d.join("HzMatch"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("config.json"), "{\"rules\":[]}").unwrap();
        assert!(migrate_from(&old, &new));
        assert!(new.join("config.json").exists());
        std::fs::write(new.join("config.json"), "new").unwrap();
        assert!(!migrate_from(&old, &new), "never overwrites an existing new config");
        assert_eq!(std::fs::read_to_string(new.join("config.json")).unwrap(), "new");
        assert!(!migrate_from(&d.join("missing"), &d.join("x")));
    }

    #[test]
    fn utf8_bom_is_tolerated() {
        let d = tempdir("bom");
        let p = d.join("config.json");
        std::fs::write(&p, "\u{feff}{\"rules\":[{\"exe\":\"Game.exe\",\"monitor_id\":\"m1\",\"hz\":60}]}").unwrap();
        let c = Config::load_from(&p);
        assert_eq!(c.rules.len(), 1);
        assert_eq!(c.rules[0].exe, "game.exe");
        assert!(!d.join("config.json.bak").exists());
    }
}
