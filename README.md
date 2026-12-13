<p align="center">
  <img src="assets/hzmatch.png" width="112" alt="HzMatch icon">
</p>

<h1 align="center">HzMatch</h1>

<p align="center">
  <b>Match your monitor's refresh rate to each game, automatically.</b><br>
  Per-game refresh rate switching for Windows: smooth frame pacing on monitors without VRR (G-Sync / FreeSync).
</p>

<p align="center">
  <a href="https://github.com/dungnguyen2534/HzMatch/releases/latest"><img alt="Download" src="https://img.shields.io/github/v/release/dungnguyen2534/HzMatch?label=download&style=flat-square"></a>
  <img alt="Size" src="https://img.shields.io/badge/size-~400%20KB-brightgreen?style=flat-square">
  <img alt="Platform" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-blue?style=flat-square">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-lightgrey?style=flat-square">
</p>

---

## Why HzMatch?

Without **VRR** (Variable Refresh Rate, sold as G-Sync or FreeSync), your monitor refreshes at a fixed rate. Motion only looks smooth when each frame stays on screen for the same amount of time, which happens when the game's frame rate matches the monitor's refresh rate. When they don't match (say 60 fps on a 144 Hz screen, or fps jumping between 70 and 110), frames are shown for uneven lengths of time and the game **stutters, even when the fps counter looks high**. This is called bad *frame pacing*.

**Who is this for?** Anyone whose games can't use VRR, usually because:

- the monitor doesn't support it (most office, budget and older monitors, and many TVs);
- the laptop has no MUX switch, so the picture goes through the integrated graphics and VRR doesn't work, even on a VRR monitor;
- the connection blocks it (HDMI instead of DisplayPort, adapters, docks or hubs);
- the graphics card is too old, or VRR is turned off because it makes the monitor flicker.

**The fix:** cap the game at a frame rate your PC can hold steadily, and set the monitor to the same refresh rate. For example, 60 fps at 60 Hz. Use whatever your PC and monitor can handle: 50, 75, 100, 120, 144 Hz and so on.

**Why cap lower than your PC can run?** A steady frame rate with even frame pacing *feels* smoother than a higher one that keeps jumping around. As a bonus, your GPU runs cooler and quieter.

Switching the refresh rate by hand in Windows Settings before and after every session is tedious and easy to forget.

**HzMatch does it for you.** Tell it once which refresh rate each game should use. When the game starts, HzMatch switches that monitor to it. When you close the game, it switches back to your normal refresh rate.

> **About this project.** HzMatch started as a personal need: my monitor supports VRR, but my laptop has no MUX switch, so the picture goes through the integrated graphics and VRR doesn't work. I wanted smooth frame pacing in games without changing settings by hand every time. I built it with the help of [Claude](https://claude.ai) (Anthropic's AI assistant) and am sharing it in case it helps someone else with the same problem.

### Highlights

- 🎮 **Per-game refresh rates.** Each game gets its own rate on its own monitor.
- 🖥️ **Multi-monitor aware.** Detects every monitor and offers only the refresh rates that monitor actually supports.
- 🎯 **Works in every display mode.** Exclusive fullscreen, borderless fullscreen and windowed: the switch happens when the game *starts*, whatever mode it runs in.
- 🧠 **Remembers automatically.** Change the refresh rate while a game fills the screen (exclusive or borderless fullscreen), and HzMatch saves it for that game.
- ↩️ **Always restores.** Your normal refresh rate comes back when the game closes, even after a crash.
- 🪶 **Tiny and light.** About **400 KB** on disk and **~3 MB of RAM**, with near-zero CPU use. It's built in **Rust** and talks directly to Windows with no runtime or framework, which is why it's so small.
- 📦 **Portable.** A single `.exe`: no installer, no admin rights, no runtimes or redistributables to install.

---

## Quick start

1. **Download** `HzMatch.exe` from the [latest release](https://github.com/dungnguyen2534/HzMatch/releases/latest) and put it somewhere permanent (for example `C:\Tools\HzMatch\`). On a Windows-on-ARM laptop (Snapdragon), get `HzMatch-arm64.exe` instead.
2. **Run it.** The Settings window opens and an HzMatch icon appears in the system tray (click the `^` next to the clock; see [Tray icon](#tray-icon) to keep it visible).
3. **Click "Add game…"**, pick your game (or type its `.exe` name), choose the monitor and refresh rate, then click **Save**. That's all: HzMatch keeps running in the background and **starts with Windows automatically**, so it's always ready.

That's it. Launch the game and the monitor switches automatically.

> **Windows SmartScreen** may warn about an unrecognized app because the exe isn't code-signed. Click *More info → Run anyway*. The full source code is in this repo, and every release is built automatically by GitHub Actions from that source.

### System requirements

| | |
|---|---|
| **Windows** | Windows 10 (version 1607 or newer) or Windows 11. Home, Pro and other editions all work. |
| **CPU** | x64 (Intel / AMD) → `HzMatch.exe` · ARM64 (Snapdragon) → `HzMatch-arm64.exe` |
| **Graphics** | Any GPU and driver (NVIDIA, AMD, Intel), desktop or laptop, including hybrid-graphics laptops. |
| **Monitors** | Any number, any mix: different refresh rates, resolutions, scaling (100%–300%) and rotated/portrait screens. |
| **Permissions** | Normal user account. No admin rights. |
| **Other** | Nothing else: no .NET, no Visual C++ Redistributable, no installer. |

---

## Best setup for smooth frame pacing

HzMatch handles the refresh rate. For the smoothest result, pair it with these settings:

| Step | What to do | Why |
|---|---|---|
| 1 | **Pick a refresh rate the game can hold steadily** on your PC: 60, 75, 100, 144 Hz… If fps dips below it in heavy scenes, pick the next lower rate. | If fps drops below the refresh rate, frames repeat and you get stutter again. |
| 2 | **Turn V-Sync ON in the game.** | Prevents tearing and locks each frame to one refresh. With a matching refresh rate, this gives perfect pacing. |
| 3 | *(Optional)* **Cap fps to the same number** with the game's own limiter, **NVIDIA Control Panel → Max Frame Rate**, **AMD Radeon Chill / FRTC**, or **RTSS** (Scanline Sync gives the best results). | Reduces input lag from V-Sync and keeps frame times steady. |

**Tip:** a 60 fps cap also paces evenly at **120 Hz** (each frame shows for exactly 2 refreshes), with slightly lower input lag than 60 Hz. HzMatch points these out in the refresh rate list ("also smooth at 60 fps"). At 144 Hz, 60 fps does *not* pace evenly, because 144 isn't a multiple of 60.

**Display mode:** *Borderless fullscreen* and *windowed* games always use the rate HzMatch sets. In *exclusive fullscreen*, some games pick their own refresh rate. If that happens, set the game's in-game refresh rate to match, or switch it to borderless.

**Why doesn't HzMatch cap fps itself?** Capping fps from outside a game means injecting code into it (as RTSS does). That's complex, and anti-cheat systems can flag it and ban your account. HzMatch never injects into or modifies a game; it only changes a Windows display setting, so it's safe to use with any game.

---

## Using HzMatch

### Tray icon

HzMatch runs in the background with no window, as an icon in the **system tray**: the notification area next to the clock. On Windows 11, new tray icons start in the hidden section:

1. Click the **`^`** arrow next to the clock.
2. Look for the HzMatch icon: a dark square with a monitor and a blue wave.

**To keep it always visible**, drag the icon from the `^` panel onto the taskbar. Or go to **Settings → Personalization → Taskbar → Other system tray icons** and turn **HzMatch** on.

**Hover** over the icon to see every monitor's current refresh rate, e.g. `HzMatch — Your Monitor 144 Hz, Built-in display 120 Hz`.

**Left- or right-click** the icon to open its menu:

```
Your Monitor — 1920×1080 @ 144 Hz     ▸   ○ 50 Hz
Built-in display — 1920×1080 @ 120 Hz ▸   ○ 60 Hz
─────────────────────────────────         ○ 75 Hz
Pause auto-switching                      ○ 100 Hz
Start with Windows ✓                      ● 144 Hz
Settings…
─────────────────────────────────
Exit
```

*"Your Monitor" stands for your monitor's real name (e.g. `DELL S2721DGF`). Each connected monitor gets its own submenu listing only the refresh rates it supports.*

| Menu item | What it does |
|---|---|
| **Monitor submenus** | Switch that monitor's refresh rate right away. While a game controls a monitor, the game's name appears next to it (e.g. `· re9.exe`). If you pick a rate while a game fills the screen, HzMatch saves that rate for the game (see [Automatic remembering](#automatic-remembering)). |
| **Pause auto-switching** | HzMatch stops switching and restores your normal refresh rates. Click again to resume. |
| **Start with Windows** | Starts HzMatch quietly in the tray when you log in. **On by default**; untick it to start HzMatch only when you want. |
| **Settings…** | Opens the Settings window to add, edit or remove games. |
| **Exit** | Restores your normal refresh rates and closes HzMatch. |

**Notifications:** HzMatch shows a small, silent Windows notification when it switches a monitor or saves a rate for a game. If it says *"Saved 60 Hz for re9.exe. Click to undo."*, clicking it within 30 seconds removes that saved rule. You can turn them off by unticking **Show notifications** in HzMatch's own Settings window (tray menu → **Settings…**).

**Can't find the icon?** Run `HzMatch.exe` again. It won't start a second copy; it opens the Settings window of the one already running.

### Settings window

<p align="center"><img src="docs/screenshots/hzmatch-settings.png" width="560" alt="HzMatch settings window"></p>

- **Monitors:** every connected monitor, its resolution, current refresh rate, and which game (if any) controls it right now.
- **Game rules:** the games HzMatch watches. Click **Add game…** to add one. You can pick from apps that are running or type the exe name. Double-click a rule to edit it.
- **Show notifications:** a small, silent Windows notification when HzMatch switches or saves something.
- **Start with Windows:** HzMatch starts quietly in the tray when you log in (on by default).

Closing this window does **not** quit HzMatch: it keeps running in the background from the tray. To quit, use **Exit** in the tray menu. Running `HzMatch.exe` again while it's already running opens this window.

### Automatic remembering

You don't have to use the Settings window at all. Start your game so it fills the screen (exclusive **or** borderless fullscreen), then change the refresh rate from the HzMatch tray menu (or Windows Settings). It's fine to Alt-Tab to another window first (Discord, a browser, this guide): HzMatch remembers which game was fullscreen on that monitor. HzMatch saves it as that game's rule and shows a notification: *"Saved 60 Hz for re9.exe. Click to undo."* Next time you launch the game, the monitor switches automatically.

To avoid creating rules for the wrong programs, HzMatch only remembers for apps whose window **covers the whole monitor**, which includes both exclusive and borderless fullscreen (or apps that already have a rule). Playing in a window? Add the game once with **Add game…** instead; the rule then works in windowed mode too. Changing the rate while you're in a browser, Discord or File Explorer never creates a rule.

### Finding a game's exe name

HzMatch matches games by their **executable name**, the same name Task Manager shows on its **Details** tab (e.g. `re9.exe`, `eldenring.exe`). While the game is running, the **Add game…** list shows it automatically.

---

## How it works

This section is for the curious and for contributors.

### Architecture

```
            ┌───────────────────────────── HzMatch.exe (one thread, one hidden window) ─────────────────────────────┐
 Windows    │                                                                                                         │
 ─────────► │  Process watcher (every 2 s)  ──► started / exited ──┐                                                  │
 processes  │                                                     ▼                                                  │
            │  Foreground hook (event)  ──► last fullscreen app ──► ENGINE (pure logic, unit-tested) ──► Actions ───┼──► Display API
 display    │                                                     ▲            per monitor:                          │    (switch Hz)
 changes ─► │  WM_DISPLAYCHANGE  ──► manual change? ──────────────┘            original Hz + stack of running games  │
            │                                                                                                         │
            │  Tray menu · Settings window · config.json (%APPDATA%\HzMatch)                                           │
            └─────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

1. **Detecting monitors and rates.** HzMatch lists display devices (`EnumDisplayDevices`), reads each monitor's EDID name and stable device path (`QueryDisplayConfig` / `DisplayConfigGetDeviceInfo`), and collects every mode the driver reports (`EnumDisplaySettingsEx`). Only refresh rates at the monitor's **current resolution and color depth** are offered, so you can only pick rates the monitor really supports. Monitors are identified by their device path, so rules survive reboots and reordered displays.

2. **Detecting games.** Every 2 seconds HzMatch takes a snapshot of running process names (`CreateToolhelp32Snapshot`). This is one cheap system call that doesn't touch or inject into any process. It compares the snapshot with the previous one to see which programs started or exited.

3. **Switching.** When a game with a rule starts, HzMatch remembers your saved Windows refresh rate as the **original**, tests the new mode with `CDS_TEST`, then applies it with `ChangeDisplaySettingsEx`. The switch is *dynamic* (not saved to the registry), so even a power cut can't leave you stuck at 60 Hz.

4. **Alt-Tab.** Switching away from the game doesn't change anything. The monitor stays at the game's rate until the game **exits**, which avoids repeated black screen flashes.

5. **Restoring.** When the game exits, HzMatch restores the original rate and writes it back as your Windows default. If two games with rules on the same monitor run at once, the most recently started one wins, and the original comes back only when both have closed.

6. **Crash safety.** The original rate is saved to `config.json` as soon as a monitor is overridden. If HzMatch is killed while a game runs, the next launch notices that the game is gone and restores the original.

7. **Automatic remembering.** A Windows event hook (`SetWinEventHook`, event-driven, no polling) tracks the last app you were in and whether its window covers the whole monitor. When a monitor's refresh rate changes **and** Windows saves it as the new default, the change came from you (Windows Settings and GPU control panels save it; HzMatch's own switches and a game switching modes in exclusive fullscreen don't). HzMatch then saves it for that app, but only if the app was fullscreen on that same monitor or already has a rule there.

### Files

| Path | Contents |
|---|---|
| `%APPDATA%\HzMatch\config.json` | Your game rules and settings (plain JSON, safe to back up or edit). |
| `%APPDATA%\HzMatch\hzmatch.log` | A small log of switches and errors (rotated at 256 KB). |
| `HKCU\...\CurrentVersion\Run\HzMatch` | Only present when **Start with Windows** is on. |

To uninstall: untick *Start with Windows*, exit HzMatch, then delete the exe and `%APPDATA%\HzMatch`.

### Source layout

| File | Responsibility |
|---|---|
| `src/engine.rs` | The switching logic as a pure state machine, with no Windows calls, fully unit-tested. |
| `src/config.rs` | Rules and settings, JSON load/save, corrupt-file recovery. |
| `src/rates.rs` | Building refresh rate lists from display modes. |
| `src/display.rs` | Monitor enumeration and refresh rate switching (Win32). |
| `src/procs.rs` | Process snapshots, foreground window tracking, fullscreen detection. |
| `src/app.rs` | The hidden window, timer and event wiring; executes the engine's actions. |
| `src/tray.rs` · `src/settings_ui.rs` | Tray icon, notifications, settings and add-game windows. |
| `src/autostart.rs` | The *Start with Windows* registry entry. |

---

## FAQ

**The screen goes black for a second when switching. Is that normal?**
Yes. That's the monitor re-syncing to the new refresh rate, just like when you change it in Windows Settings. It happens once when the game starts and once when it closes.

**My game didn't trigger a switch.**
Check that the exe name in the rule matches the name on Task Manager's **Details** tab. Some launchers start a different exe than the one you click. Also make sure auto-switching isn't paused (tray menu).

**A rate shows "⚠ not available".**
The monitor doesn't offer that rate at its current resolution (for example after a resolution change). Edit the rule and pick another rate.

**Does it work with borderless fullscreen? Windowed? Exclusive fullscreen?**
Borderless fullscreen and windowed: yes, always. Exclusive fullscreen: usually, yes: HzMatch switches as soon as the game process starts, before the game goes fullscreen. A few games force their own refresh rate in exclusive fullscreen. Set the in-game refresh rate to match, or use borderless mode.

**Is it safe with anti-cheat?**
Yes. HzMatch never injects code into, reads the memory of, or modifies a game. It only reads the list of running process names, asks Windows for the exe name of the window in front (using the most limited query permission), and changes a Windows display setting.

**Can I use it for non-games?**
Sure. Any exe works, for example a video player at 48 Hz for 24 fps movies or 50 Hz for 25 fps content.

**Troubleshooting from a terminal:**
```
HzMatch.exe --list                 # monitors, ids and supported refresh rates
HzMatch.exe --procs                # apps with windows (what "Add game…" lists)
HzMatch.exe --set \\.\DISPLAY1 60  # switch a display temporarily
```

---

## Building from source

Requirements: Windows 10/11, the [Rust toolchain](https://rustup.rs) (MSVC), and Visual Studio Build Tools with the Windows SDK.

```powershell
git clone https://github.com/dungnguyen2534/HzMatch
cd HzMatch
cargo test             # run the unit tests
cargo build --release  # -> target\release\hzmatch.exe
```

The release profile is tuned for size (`opt-level = "z"`, LTO, `panic = "abort"`, stripped symbols). The icon is generated by `tools/make_icon.py` (Python + Pillow).

Releases are built by GitHub Actions: pushing a tag like `v1.0.0` builds `HzMatch.exe` and attaches it to a GitHub Release.

---

## License

[MIT](LICENSE) © Dũng Nguyễn. Free to use, modify and share.
