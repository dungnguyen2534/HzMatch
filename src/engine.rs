//! Pure override state machine. No Win32 calls: it receives events and returns `Action`s
//! that the app shell executes.
//!
//! Per monitor we keep the "original" refresh rate (what the user had before any game took
//! over) and a stack of running ruled apps targeting that monitor, in start order. The top of
//! the stack decides the rate; when the stack empties, the original is restored.

use crate::config::{Config, Rule, SavedOverride};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    SetRate { monitor_id: String, hz: u32, persist: bool },
    Notify(String),
    SaveConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorState {
    pub id: String,
    pub name: String,
    pub current_hz: u32,
    /// The user's saved Windows default (registry). Game switches are dynamic and never change
    /// it, so it's the true baseline to restore. 0 = unknown.
    pub registry_hz: u32,
    pub available: Vec<u32>,
}

/// The last non-shell app the user was in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreground {
    pub exe: String,
    pub monitor_id: String,
    /// Its window covers the whole monitor (exclusive or borderless fullscreen).
    pub covers_monitor: bool,
    pub running: bool,
}

/// Lets the user undo an auto-remembered rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoToken {
    pub exe: String,
    pub monitor_id: String,
    pub previous: Option<Rule>,
}

/// Exe names that never get auto-remembered.
pub const SHELL_EXES: &[&str] = &[
    "explorer.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "systemsettings.exe",
    "applicationframehost.exe",
    "taskmgr.exe",
    "hzmatch.exe",
];

/// Can this foreground app be "the current game" that a manual refresh change is remembered for?
/// Only fullscreen apps, or apps that already have a rule. An ordinary window the user Alt-Tabs
/// to (terminal, browser, Steam) must not replace the game.
pub fn is_game_candidate(exe: &str, covers_monitor: bool, cfg: &Config) -> bool {
    let exe = exe.to_lowercase();
    if SHELL_EXES.contains(&exe.as_str()) || cfg.settings.ignore.iter().any(|x| x.eq_ignore_ascii_case(&exe)) {
        return false;
    }
    covers_monitor || !cfg.rules_for(&exe).is_empty()
}

#[derive(Debug, Clone)]
struct Override {
    monitor_id: String,
    original_hz: u32,
    stack: Vec<(String, u32)>,
}

#[derive(Debug, Default)]
pub struct Engine {
    ovrs: Vec<Override>,
}

impl Engine {
    pub fn new(saved: &[SavedOverride]) -> Engine {
        Engine {
            ovrs: saved
                .iter()
                .map(|o| Override { monitor_id: o.monitor_id.clone(), original_hz: o.original_hz, stack: Vec::new() })
                .collect(),
        }
    }

    pub fn saved(&self) -> Vec<SavedOverride> {
        self.ovrs
            .iter()
            .map(|o| SavedOverride { monitor_id: o.monitor_id.clone(), original_hz: o.original_hz })
            .collect()
    }

    pub fn has_override(&self, monitor_id: &str) -> bool {
        self.ovrs.iter().any(|o| o.monitor_id == monitor_id)
    }

    /// Restore every overridden monitor (used on Exit and Pause).
    pub fn take_all(&mut self) -> Vec<Action> {
        let mut out: Vec<Action> = self
            .ovrs
            .drain(..)
            .map(|o| Action::SetRate { monitor_id: o.monitor_id, hz: o.original_hz, persist: true })
            .collect();
        if !out.is_empty() {
            out.push(Action::SaveConfig);
        }
        out
    }

    /// The game currently controlling `monitor_id`, if any.
    pub fn active_app(&self, monitor_id: &str) -> Option<String> {
        self.ovrs.iter().find(|o| o.monitor_id == monitor_id)?.stack.last().map(|(e, _)| e.clone())
    }

    fn ovr_mut(&mut self, monitor_id: &str) -> Option<&mut Override> {
        self.ovrs.iter_mut().find(|o| o.monitor_id == monitor_id)
    }

    /// A ruled app started: switch each of its monitors to the rule's rate.
    pub fn on_started(&mut self, exe: &str, cfg: &Config, mons: &[MonitorState]) -> Vec<Action> {
        let mut out = Vec::new();
        if cfg.settings.paused {
            return out;
        }
        let exe = exe.to_lowercase();
        for rule in cfg.rules_for(&exe) {
            let Some(m) = mons.iter().find(|m| m.id == rule.monitor_id) else { continue };
            if !m.available.contains(&rule.hz) {
                continue;
            }
            if self.ovr_mut(&m.id).is_none() {
                // Baseline = the saved Windows default if known (a game may already have changed
                // the live mode), else the current rate.
                let original =
                    if m.available.contains(&m.registry_hz) { m.registry_hz } else { m.current_hz };
                self.ovrs.push(Override { monitor_id: m.id.clone(), original_hz: original, stack: Vec::new() });
            }
            let o = self.ovr_mut(&m.id).expect("just inserted");
            if o.stack.iter().any(|(e, _)| *e == exe) {
                continue;
            }
            o.stack.push((exe.clone(), rule.hz));
            if m.current_hz != rule.hz {
                out.push(Action::SetRate { monitor_id: m.id.clone(), hz: rule.hz, persist: false });
                out.push(Action::Notify(format!("{} switched to {} Hz for {}", m.name, rule.hz, exe)));
            }
            out.push(Action::SaveConfig);
        }
        dedup_save(out)
    }

    /// An app exited: hand its monitors to the next running game, or restore the original.
    pub fn on_exited(&mut self, exe: &str, mons: &[MonitorState]) -> Vec<Action> {
        let exe = exe.to_lowercase();
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.ovrs.len() {
            let o = &mut self.ovrs[i];
            let before = o.stack.len();
            o.stack.retain(|(e, _)| *e != exe);
            if o.stack.len() == before {
                i += 1;
                continue;
            }
            let cur = mons.iter().find(|m| m.id == o.monitor_id);
            if let Some(&(_, hz)) = o.stack.last() {
                if cur.map(|m| m.current_hz) != Some(hz) {
                    out.push(Action::SetRate { monitor_id: o.monitor_id.clone(), hz, persist: false });
                }
                i += 1;
            } else {
                let o = self.ovrs.remove(i);
                out.push(Action::SetRate { monitor_id: o.monitor_id.clone(), hz: o.original_hz, persist: true });
                if let Some(m) = cur {
                    if m.current_hz != o.original_hz {
                        out.push(Action::Notify(format!("{} restored to {} Hz", m.name, o.original_hz)));
                    }
                }
            }
            out.push(Action::SaveConfig);
        }
        dedup_save(out)
    }

    /// The user changed `mon` from `old_hz` to `new_hz` (tray or Windows Settings). If the last
    /// foreground app is a running fullscreen game (or already has a rule), remember the rate.
    pub fn on_manual_change(
        &mut self,
        mon: &MonitorState,
        old_hz: u32,
        new_hz: u32,
        fg: Option<&Foreground>,
        cfg: &mut Config,
    ) -> (Vec<Action>, Option<UndoToken>) {
        let none = (Vec::new(), None);
        let Some(fg) = fg else { return none };
        if old_hz == new_hz || !fg.running || cfg.settings.paused {
            return none;
        }
        let exe = fg.exe.to_lowercase();
        let ignored = SHELL_EXES.contains(&exe.as_str())
            || cfg.settings.ignore.iter().any(|x| x.eq_ignore_ascii_case(&exe));
        // Only for the monitor the game is on (fullscreen), or one it already has a rule for.
        let has_rule_here = cfg.rules_for(&exe).iter().any(|r| r.monitor_id == mon.id);
        let fullscreen_here = fg.covers_monitor && fg.monitor_id == mon.id;
        if ignored || !(fullscreen_here || has_rule_here) {
            return none;
        }
        let previous = cfg.upsert_rule(Rule {
            exe: exe.clone(),
            monitor_id: mon.id.clone(),
            monitor_name: mon.name.clone(),
            hz: new_hz,
        });
        if self.ovr_mut(&mon.id).is_none() {
            self.ovrs.push(Override { monitor_id: mon.id.clone(), original_hz: old_hz, stack: Vec::new() });
        }
        let o = self.ovr_mut(&mon.id).expect("just inserted");
        match o.stack.iter_mut().find(|(e, _)| *e == exe) {
            Some(entry) => entry.1 = new_hz,
            None => o.stack.push((exe.clone(), new_hz)),
        }
        let actions = vec![
            Action::Notify(format!("Saved {new_hz} Hz for {exe}. Click to undo.")),
            Action::SaveConfig,
        ];
        (actions, Some(UndoToken { exe, monitor_id: mon.id.clone(), previous }))
    }

    /// At launch: restore monitors left overridden by a previous run whose game is gone, then
    /// apply rules for games that are already running.
    pub fn reconcile_startup(
        &mut self,
        running: &[String],
        cfg: &Config,
        mons: &[MonitorState],
    ) -> Vec<Action> {
        let running: Vec<String> = running.iter().map(|r| r.to_lowercase()).collect();
        let mut out = Vec::new();
        for exe in &running {
            if !cfg.rules_for(exe).is_empty() {
                out.extend(self.on_started(exe, cfg, mons));
            }
        }
        let mut i = 0;
        while i < self.ovrs.len() {
            if self.ovrs[i].stack.is_empty() {
                let o = self.ovrs.remove(i);
                out.push(Action::SetRate { monitor_id: o.monitor_id, hz: o.original_hz, persist: true });
                out.push(Action::SaveConfig);
            } else {
                i += 1;
            }
        }
        dedup_save(out)
    }
}

/// Keep a single trailing SaveConfig.
fn dedup_save(mut v: Vec<Action>) -> Vec<Action> {
    let had = v.iter().any(|a| *a == Action::SaveConfig);
    v.retain(|a| *a != Action::SaveConfig);
    if had {
        v.push(Action::SaveConfig);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(id: &str, cur: u32) -> MonitorState {
        MonitorState { id: id.into(), name: format!("Mon {id}"), current_hz: cur, registry_hz: 0, available: vec![48, 50, 60, 75, 120, 144] }
    }

    fn cfg_with(rules: &[(&str, &str, u32)]) -> Config {
        let mut c = Config::default();
        for (exe, m, hz) in rules {
            c.upsert_rule(Rule { exe: exe.to_string(), monitor_id: m.to_string(), monitor_name: String::new(), hz: *hz });
        }
        c
    }

    fn set(m: &str, hz: u32, persist: bool) -> Action {
        Action::SetRate { monitor_id: m.into(), hz, persist }
    }

    fn sets(a: &[Action]) -> Vec<Action> {
        a.iter().filter(|x| matches!(x, Action::SetRate { .. })).cloned().collect()
    }

    fn fg(exe: &str, covers: bool) -> Foreground {
        Foreground { exe: exe.into(), monitor_id: "m1".into(), covers_monitor: covers, running: true }
    }

    #[test]
    fn start_switches_and_records_original() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("game.exe", "m1", 60)]);
        let a = e.on_started("GAME.exe", &c, &[mon("m1", 144)]);
        assert_eq!(sets(&a), vec![set("m1", 60, false)]);
        assert!(a.contains(&Action::SaveConfig));
        assert_eq!(e.saved(), vec![SavedOverride { monitor_id: "m1".into(), original_hz: 144 }]);
    }

    #[test]
    fn exit_reverts_persisted() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("game.exe", "m1", 60)]);
        e.on_started("game.exe", &c, &[mon("m1", 144)]);
        let a = e.on_exited("game.exe", &[mon("m1", 60)]);
        assert_eq!(sets(&a), vec![set("m1", 144, true)]);
        assert!(e.saved().is_empty());
        assert!(!e.has_override("m1"));
    }

    #[test]
    fn unrelated_exit_does_nothing() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("game.exe", "m1", 60)]);
        e.on_started("game.exe", &c, &[mon("m1", 144)]);
        assert!(e.on_exited("notepad.exe", &[mon("m1", 60)]).is_empty());
    }

    #[test]
    fn two_games_same_monitor_revert_after_both() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("a.exe", "m1", 60), ("b.exe", "m1", 50)]);
        e.on_started("a.exe", &c, &[mon("m1", 144)]);
        let a = e.on_started("b.exe", &c, &[mon("m1", 60)]);
        assert_eq!(sets(&a), vec![set("m1", 50, false)]);
        let a = e.on_exited("a.exe", &[mon("m1", 50)]);
        assert!(sets(&a).is_empty(), "b still running at 50, nothing to change");
        let a = e.on_exited("b.exe", &[mon("m1", 50)]);
        assert_eq!(sets(&a), vec![set("m1", 144, true)]);
    }

    #[test]
    fn top_game_exit_falls_back_to_other_game_rate() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("a.exe", "m1", 60), ("b.exe", "m1", 50)]);
        e.on_started("a.exe", &c, &[mon("m1", 144)]);
        e.on_started("b.exe", &c, &[mon("m1", 60)]);
        let a = e.on_exited("b.exe", &[mon("m1", 50)]);
        assert_eq!(sets(&a), vec![set("m1", 60, false)]);
    }

    #[test]
    fn unavailable_rate_skipped() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("game.exe", "m1", 165)]);
        assert!(e.on_started("game.exe", &c, &[mon("m1", 144)]).is_empty());
        assert!(!e.has_override("m1"));
    }

    #[test]
    fn disconnected_monitor_skipped() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("game.exe", "m9", 60)]);
        assert!(e.on_started("game.exe", &c, &[mon("m1", 144)]).is_empty());
    }

    #[test]
    fn paused_does_nothing() {
        let mut e = Engine::new(&[]);
        let mut c = cfg_with(&[("game.exe", "m1", 60)]);
        c.settings.paused = true;
        assert!(e.on_started("game.exe", &c, &[mon("m1", 144)]).is_empty());
    }

    #[test]
    fn already_at_target_rate_no_set_but_still_reverts_nothing() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("game.exe", "m1", 60)]);
        let a = e.on_started("game.exe", &c, &[mon("m1", 60)]);
        assert!(sets(&a).is_empty());
        let a = e.on_exited("game.exe", &[mon("m1", 60)]);
        assert_eq!(sets(&a), vec![set("m1", 60, true)]);
    }

    #[test]
    fn manual_change_creates_rule_for_fullscreen_game() {
        let mut e = Engine::new(&[]);
        let mut c = Config::default();
        let (a, undo) = e.on_manual_change(&mon("m1", 60), 144, 60, Some(&fg("Game.exe", true)), &mut c);
        assert_eq!(c.rules.len(), 1);
        assert_eq!(c.rules[0].exe, "game.exe");
        assert_eq!(c.rules[0].hz, 60);
        assert_eq!(c.rules[0].monitor_name, "Mon m1");
        assert!(a.contains(&Action::SaveConfig));
        assert!(a.iter().any(|x| matches!(x, Action::Notify(_))));
        assert_eq!(undo.unwrap().previous, None);
        assert!(e.has_override("m1"));
    }

    #[test]
    fn manual_change_updates_existing_rule_even_if_windowed() {
        let mut e = Engine::new(&[]);
        let mut c = cfg_with(&[("game.exe", "m1", 60)]);
        e.on_started("game.exe", &c.clone(), &[mon("m1", 144)]);
        let (_, undo) = e.on_manual_change(&mon("m1", 50), 60, 50, Some(&fg("game.exe", false)), &mut c);
        assert_eq!(c.rules[0].hz, 50);
        assert_eq!(undo.unwrap().previous.unwrap().hz, 60);
        let a = e.on_exited("game.exe", &[mon("m1", 50)]);
        assert_eq!(sets(&a), vec![set("m1", 144, true)], "original kept across manual change");
    }

    #[test]
    fn manual_change_ignored_for_shell_or_windowed() {
        let mut e = Engine::new(&[]);
        let mut c = Config::default();
        let (a, u) = e.on_manual_change(&mon("m1", 60), 144, 60, Some(&fg("explorer.exe", true)), &mut c);
        assert!(a.is_empty() && u.is_none());
        let (a, u) = e.on_manual_change(&mon("m1", 60), 144, 60, Some(&fg("chrome.exe", false)), &mut c);
        assert!(a.is_empty() && u.is_none());
        c.settings.ignore.push("Discord.exe".into());
        let (a, u) = e.on_manual_change(&mon("m1", 60), 144, 60, Some(&fg("discord.exe", true)), &mut c);
        assert!(a.is_empty() && u.is_none());
        let (a, u) = e.on_manual_change(&mon("m1", 60), 144, 60, None, &mut c);
        assert!(a.is_empty() && u.is_none());
        let mut not_running = fg("game.exe", true);
        not_running.running = false;
        let (a, u) = e.on_manual_change(&mon("m1", 60), 144, 60, Some(&not_running), &mut c);
        assert!(a.is_empty() && u.is_none());
        assert!(c.rules.is_empty());
        assert!(!e.has_override("m1"));
    }

    #[test]
    fn manual_change_mid_game_then_exit_reverts_to_pre_change() {
        let mut e = Engine::new(&[]);
        let mut c = Config::default();
        e.on_manual_change(&mon("m1", 60), 144, 60, Some(&fg("game.exe", true)), &mut c);
        let a = e.on_exited("game.exe", &[mon("m1", 60)]);
        assert_eq!(sets(&a), vec![set("m1", 144, true)]);
    }

    #[test]
    fn reconcile_reverts_stale_override() {
        let mut e = Engine::new(&[SavedOverride { monitor_id: "m1".into(), original_hz: 144 }]);
        let c = cfg_with(&[("game.exe", "m1", 60)]);
        let a = e.reconcile_startup(&[], &c, &[mon("m1", 60)]);
        assert_eq!(sets(&a), vec![set("m1", 144, true)]);
        assert!(e.saved().is_empty());
    }

    #[test]
    fn reconcile_keeps_override_when_game_running() {
        let mut e = Engine::new(&[SavedOverride { monitor_id: "m1".into(), original_hz: 144 }]);
        let c = cfg_with(&[("game.exe", "m1", 60)]);
        let a = e.reconcile_startup(&["game.exe".into()], &c, &[mon("m1", 60)]);
        assert!(sets(&a).is_empty());
        let a = e.on_exited("game.exe", &[mon("m1", 60)]);
        assert_eq!(sets(&a), vec![set("m1", 144, true)], "original from before the crash");
    }

    #[test]
    fn reconcile_starts_games_already_running() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("game.exe", "m1", 60)]);
        let a = e.reconcile_startup(&["game.exe".into(), "x.exe".into()], &c, &[mon("m1", 144)]);
        assert_eq!(sets(&a), vec![set("m1", 60, false)]);
    }

    #[test]
    fn alt_tab_keeps_rate() {
        // Focus changes are not engine events: with no manual change and no exit, nothing reverts.
        let mut e = Engine::new(&[]);
        let mut c = cfg_with(&[("game.exe", "m1", 60)]);
        e.on_started("game.exe", &c.clone(), &[mon("m1", 144)]);
        let (a, u) = e.on_manual_change(&mon("m1", 60), 60, 60, None, &mut c);
        assert!(a.is_empty() && u.is_none());
        assert!(e.has_override("m1"));
    }

    #[test]
    fn take_all_restores_every_monitor() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("a.exe", "m1", 60), ("a.exe", "m2", 50)]);
        e.on_started("a.exe", &c, &[mon("m1", 144), mon("m2", 75)]);
        let mut a = sets(&e.take_all());
        a.sort_by_key(|x| format!("{x:?}"));
        assert_eq!(a, vec![set("m1", 144, true), set("m2", 75, true)]);
        assert!(e.saved().is_empty());
        assert!(e.on_exited("a.exe", &[mon("m1", 144)]).is_empty());
    }

    #[test]
    fn active_app_is_top_of_stack() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("a.exe", "m1", 60), ("b.exe", "m1", 50)]);
        assert_eq!(e.active_app("m1"), None);
        e.on_started("a.exe", &c, &[mon("m1", 144)]);
        e.on_started("b.exe", &c, &[mon("m1", 60)]);
        assert_eq!(e.active_app("m1").as_deref(), Some("b.exe"));
    }

    #[test]
    fn start_uses_registry_rate_as_original() {
        let mut e = Engine::new(&[]);
        let c = cfg_with(&[("game.exe", "m1", 50)]);
        let mut m = mon("m1", 60); // a game already changed the live mode
        m.registry_hz = 144;
        e.on_started("game.exe", &c, &[m]);
        assert_eq!(e.saved()[0].original_hz, 144);
    }

    #[test]
    fn manual_change_on_other_monitor_ignored() {
        let mut e = Engine::new(&[]);
        let mut c = cfg_with(&[("game.exe", "m1", 60)]);
        // Game is fullscreen on m1; the user changes m2.
        let (a, u) = e.on_manual_change(&mon("m2", 60), 144, 60, Some(&fg("game.exe", true)), &mut c);
        assert!(a.is_empty() && u.is_none());
        assert_eq!(c.rules.len(), 1);
        assert!(!e.has_override("m2"));
    }

    #[test]
    fn manual_change_ignored_while_paused() {
        let mut e = Engine::new(&[]);
        let mut c = Config::default();
        c.settings.paused = true;
        let (a, u) = e.on_manual_change(&mon("m1", 60), 144, 60, Some(&fg("game.exe", true)), &mut c);
        assert!(a.is_empty() && u.is_none());
        assert!(c.rules.is_empty());
    }

    #[test]
    fn game_candidate_rules() {
        let mut c = cfg_with(&[("windowedgame.exe", "m1", 60)]);
        assert!(is_game_candidate("re9.exe", true, &c), "fullscreen game");
        assert!(!is_game_candidate("windowsterminal.exe", false, &c), "alt-tab target window");
        assert!(!is_game_candidate("steamwebhelper.exe", false, &c));
        assert!(is_game_candidate("WindowedGame.exe", false, &c), "has a rule");
        assert!(!is_game_candidate("explorer.exe", true, &c), "shell, even fullscreen");
        c.settings.ignore.push("Chrome.exe".into());
        assert!(!is_game_candidate("chrome.exe", true, &c), "user ignore list");
    }
}
