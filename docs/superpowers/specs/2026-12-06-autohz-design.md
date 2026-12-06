# AutoHz â€” Design

Date: 2026-12-06
Status: Draft (awaiting owner approval)

## Intent

The owner's monitor has no VRR. Games running at an unstable/uncapped fps show bad frame pacing.
The fix: cap the game's fps (e.g. 60) and run the monitor at a matching refresh rate (60 Hz).
Doing that by hand in Windows Settings every time is tedious. AutoHz automates it:
when a configured game starts, its monitor switches to the chosen refresh rate; when the game
closes, the monitor goes back.

It is a personal tool released as open source on GitHub (`dungnguyen2534/AutoHz`).

## Goals

- Detect every connected monitor and the refresh rates Windows actually offers for it
  (at its current resolution and color depth). Different monitors â†’ different lists.
- Per-app rules keyed by **exe name** (what Task Manager â†’ Details shows, e.g. `eldenring.exe`).
  Each rule: exe name, target monitor, target refresh rate.
- When a ruled app starts â†’ switch that monitor to the rule's rate.
  Alt-Tab does **not** revert. Revert only when the app's process exits.
- Manual change auto-remembers: if the owner changes a monitor's refresh rate (via AutoHz tray
  or Windows Settings) while a game is the most-recent non-shell foreground app, save/update the
  rule for that exe automatically, and show a short "Saved 60 Hz for X Â· Undo" notification.
- Runs hidden in the tray (notification area / hidden-icons overflow). Tray menu gives quick
  manual refresh switching per monitor.
- "Start with Windows" toggle.
- Very lightweight: single portable exe, ~1â€“2 MB, a few MB RAM, ~0% CPU idle. No installer,
  no runtime, no admin rights.
- GitHub repo with CI that builds the exe and attaches it to a Release on version tags.

## Non-goals

- FPS limiting. AutoHz does not inject into games (complexity, anti-cheat ban risk, weight).
  The rule dialog shows a hint: "Tip: turn on V-Sync in game and cap fps to <rate>".
  Future idea (v2): set NVIDIA's driver-level per-app Max Frame Rate via NVAPI DRS when a rule
  is saved — no injection, anti-cheat safe.
- Changing resolution, HDR, color depth, or anything other than refresh rate.
- Capping fps itself (owner uses RTSS / in-game limiters).
- Installer / MSI / auto-update (portable exe only for v1).
- Per-focus switching (explicitly rejected: alt-tab keeps the game's rate).
- macOS/Linux.

## Anti-goals (failure even if it "works")

- Heavy background usage (polling the foreground constantly, WMI, big runtimes).
- Ever applying a mode the monitor did not report as supported (black screen risk).
- Leaving the monitor stuck at a game rate after the game or AutoHz crashes.
- Creating junk rules for explorer.exe, browsers on the desktop, AutoHz itself, etc.
- Fiddly UX: typing exe names should be the fallback, not the main way.

## Approaches considered

1. **Rust + raw Win32 (`windows` crate)** â€” chosen. ~1â€“2 MB exe, ~3â€“6 MB RAM, no runtime.
   More code for UI, but the UI is small (tray menu + one settings window).
2. C# WinForms on .NET Framework 4.8 â€” tiny exe, no install on Win10/11, fastest to build,
   but ~20â€“30 MB RAM idle. Rejected: owner prioritized "very lightweight".
3. C++ Win32 â€” equally light as Rust but more error-prone, no real gain. Rejected.

## Design

### Components

- **display**: enumerate monitors (`EnumDisplayDevicesW` for adapters + attached monitors,
  friendly names via `DisplayConfigGetDeviceInfo` target name), list modes
  (`EnumDisplaySettingsExW` over all modes, filtered to the current width/height/bpp,
  unique integer frequencies sorted), get current mode, set refresh rate
  (`ChangeDisplaySettingsExW` with `DM_DISPLAYFREQUENCY`, first with `CDS_TEST`, then
  `CDS_UPDATEREGISTRY`... see "Persistence of mode" below). Monitors are identified in config by
  the stable device interface path (monitor `DeviceID`), with display name (`\\.\DISPLAY1`) as
  the runtime handle.
- **watcher**: every 2 s take a `CreateToolhelp32Snapshot` process list, diff against the
  previous set to detect start/exit of ruled exe names (case-insensitive). Tracks the
  last non-shell foreground app via `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` (event-driven,
  no polling) for the auto-remember feature.
- **switcher**: state machine. On ruled app start: record the monitor's current rate as
  "original" (only if not already overridden), apply rule rate. On exit of the last running
  ruled app targeting that monitor: restore original. If two ruled apps target the same monitor,
  the most recently started wins; reverting happens when none remain (falling back to the other
  still-running app's rate if one remains).
- **auto-remember**: on any refresh change (from tray, or `WM_DISPLAYCHANGE` not caused by
  AutoHz itself), if a non-shell app is the last foreground app and it is currently running,
  upsert rule `{exe, monitor, rate}` and show a balloon notification with Undo
  (Undo removes/restores the previous rule). Shell/ignore list: `explorer.exe`,
  `ShellExperienceHost.exe`, `StartMenuExperienceHost.exe`, `SearchHost.exe`,
  `SystemSettings.exe`, `ApplicationFrameHost.exe`, `Taskmgr.exe`, `AutoHz.exe`, plus a
  user-editable ignore list in config.
  **Game filter (owner decision):** only remember when that app's top-level window covers its
  whole monitor (exclusive or borderless fullscreen, checked via window rect vs
  `MonitorFromWindow` monitor rect), OR the app already has a rule. Normal windows (browser,
  Discord, editors) never get auto-rules.
  Note: when a manual change is remembered for the currently running game, the original rate
  stays recorded, so closing the game still reverts.
- **crash safety**: the "original rate per monitor while overridden" is written to config
  immediately. On startup, if overrides are recorded but no matching ruled app is running,
  restore them.
- **tray**: `Shell_NotifyIconW` icon. Left-click or right-click opens menu:
  - per monitor submenu: friendly name + current mode; radio list of refresh rates
  - "Pause auto-switching" (check)
  - "Settingsâ€¦"
  - "Start with Windows" (check)
  - "Exit"
  Tooltip shows current rates, e.g. "AutoHz â€” DELL 144 Hz, LG 75 Hz".
- **settings window** (plain Win32 controls):
  - Monitors list: name, resolution, current rate dropdown.
  - Rules list (ListView): App (exe, with icon if available), Monitor, Rate; Edit / Delete.
  - "Add from running apps": dialog listing running processes that own a visible top-level
    window (exe name + window title + icon), pick one â†’ pick monitor (default: the monitor that
    app's window is on) â†’ pick rate (from that monitor's list).
  - "Add by name": type exe name â†’ monitor â†’ rate.
  - Rate dropdowns mark "smart" options: given a typical fps cap, rates that are integer
    multiples (e.g. 120 for 60 fps) are labelled; v1 just shows a hint line:
    "Tip: 60 fps also paces evenly at 120 Hz".
  - Checkbox: show notifications on switch (default on, brief balloons).
- **autostart**: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\AutoHz` = `"<exe path>" --tray`.
- **single instance**: named mutex; a second launch opens the settings window of the first
  (via a registered window message) and exits.
- **config**: `%APPDATA%\AutoHz\config.json` (serde). Contains rules, ignore list, settings,
  and active overrides (original rates) for crash recovery.

### Persistence of mode

Switches made for a game use `ChangeDisplaySettingsExW` with flag `0` (dynamic, not written to
registry) so that a crash or reboot naturally returns to the user's normal Windows rate.
Manual changes from the tray menu when no game is running use `CDS_UPDATEREGISTRY` (they are the
user's new default). The crash-safety restore still runs for the dynamic case where AutoHz
dies but Windows keeps running.

### Error handling

- Always `CDS_TEST` before applying; if not `DISP_CHANGE_SUCCESSFUL`, don't apply, show
  notification.
- If a rule's monitor is not connected, skip silently (log only).
- If a rule's rate isn't in the monitor's current list (e.g. resolution changed), skip and mark the
  rule with a warning icon in Settings.
- Log to `%APPDATA%\AutoHz\AutoHz.log` (small, rotating at ~256 KB).

### Repo / release

- Public repo `dungnguyen2534/AutoHz`, MIT license, README with screenshots and the
  frame-pacing explanation. Repo description (for discoverability): "Automatic per-game
  monitor refresh rate switcher for Windows - fix frame pacing on monitors without VRR /
  G-Sync / FreeSync". Topics: refresh-rate, frame-pacing, vrr, gsync, freesync, gaming,
  windows, tray-app, rust.
- **README.md (owner requirement):** readable by both non-technical and technical people,
  professional tone. Order: (1) one-line description + short "Why" (frame pacing without VRR,
  in plain words) and purpose; (2) download & quick start in 3 steps; (3) how to use (tray menu,
  adding rules, auto-remember, start with Windows) with screenshots; (4) "How it works" in
  detail: detection, switching, revert, auto-remember, crash recovery, where config lives;
  (5) "Best setup" for frame pacing, placed prominently after quick start: choose a rate the
  game can sustain, turn V-Sync ON in game, optionally cap fps to the same number via the
  in-game limiter, NVIDIA Control Panel "Max Frame Rate" / AMD FRTC-Chill, or RTSS (Scanline
  Sync for best results); integer-multiple rates (60 fps @ 120 Hz); borderless vs exclusive
  fullscreen; (6) FAQ/troubleshooting; (7) building from source; (8) license.
- GitHub Actions: on push/PR â†’ `cargo build --release` + tests on `windows-latest`;
  on tag `v*` â†’ build and upload `AutoHz.exe` to a GitHub Release.
- Release profile: `opt-level="z"`, LTO, `panic="abort"`, strip, `windows_subsystem="windows"`,
  embedded icon + manifest (per-monitor DPI aware v2, common controls v6).
- Commits authored by the owner only (no AI co-author trailers).

## Decided by owner

- Revert only on game process exit; alt-tab keeps game rate.
- Manual changes are remembered automatically (no confirmation).
- Match by exe name; detect multiple monitors and their own rate lists.
- Tray, start-with-Windows toggle, lightweight, small, open source on owner's GitHub.

## Builder's calls (proposed by Claude, owner may override)

- Rust + Win32; name "AutoHz"; MIT license; portable exe; config in `%APPDATA%`.
- 2 s process polling; integer Hz rates (Windows' standard list; fractional 59.94 not
  distinguished in v1).
- Default notification on, Undo for auto-remember.
- Default rule monitor = monitor the app's window is on when added.
- Rules are keyed by (exe, monitor): one game can have a rule on each monitor; auto-remember
  upserts the (exe, monitor) pair that was changed.
- "Original" rate = the rate in effect on that monitor just before AutoHz (or a manual change
  during a running game) first overrode it. Auto-remember that creates a new rule mid-game
  records the pre-change rate as original, so closing the game reverts too.
- On revert, AutoHz restores the original with `CDS_UPDATEREGISTRY`, so a change made in
  Windows Settings mid-game (which writes the registry) doesn't become the new default.
- No watchdog process. Recovery = game switches are dynamic (reboot restores) + restore on next
  AutoHz launch. Autostart makes the next launch the next login.
- Exclusive fullscreen: AutoHz switches at process start, before the game normally enters
  fullscreen, so the game sees the target rate as the desktop rate. Games that force their own
  refresh setting in exclusive fullscreen can override it; README tells users to pick
  "borderless" or set the in-game refresh to match. No special handling in v1.
