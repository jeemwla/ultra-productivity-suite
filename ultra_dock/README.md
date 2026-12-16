# Ultra Dock

[Download Ultra Dock 3.7.0 for Windows x64 (preview)](https://github.com/jeemwla/ultra-productivity-suite/releases/download/apps-v3.7.0/UltraDock-Setup-3.7.0-x64.exe) · [Install or switch](../docs/INSTALL.md) · [All apps](../README.md)

The standalone app opens Dock settings. It groups windows without running the suite hub, alarm service or hardware monitor. Check [Releases](https://github.com/jeemwla/ultra-productivity-suite/releases) for updates. Test the layout on your monitors before relying on it.

## Ultra Dock: a taskbar organizer

- **Normal buttons stay normal.** Every app you pin to the taskbar keeps its own button with its "open" underline, and so do the apps in the keep list (default: Opera, Opera developer, File Explorer, Discord, Spotify).
- **Everything else goes into folders** next to your taskbar icons: Games, Chat, AI, Web, Create, Tools, Other. Each folder shows up to four real app icons and a count. Click it and the apps slide open; click an app to bring it forward.
- **One icon per app.** An app with several windows shows one icon with a count; click it to see its window titles and pick one.
- A Dock strip is created inside each Windows taskbar, within the measured free space. A crowded taskbar keeps native buttons available when a usable strip cannot fit. The notification-area menu still opens Dock settings. Auto-hide and full-screen apps hide the strip; there is no floating fallback. The Dock menu uses a separate native popup, so its labels stay readable without moving the strip.
- **Recovery.** A watchdog checks for a stalled Dock. Recovery journals help restore hidden taskbar buttons after a crash.

Use **Show all / Organize** to compare the native taskbar and grouped layout. The standalone tray menu offers Dock controls and Quit. The hub, Alarm, Sentinel and update notices are bundle features.

### Edit the keep list and folders

Open Ultra Dock from Start, or choose Settings in the Dock menu or the suite hub. Choose how many managed apps
show separately (Automatic, or 0 to 30); the rest appear in folders. Windows pins and the Keep list stay outside
this count. Folders hold at most six apps, and a single app shows directly.

Edit folders opens the app grid in edit mode. Drag an app onto another app or folder, hold for the highlight,
and release to group them under the entered folder name. Keyboard users can select apps and choose Group selected.
Move out keeps an app separate. Settings also includes category names, order, matching words and per-app overrides.
Changes save automatically; a failed save preserves the edits and offers Save again.

The Advanced section still offers the settings file for manual editing:
`%APPDATA%\UltraSuite\organizer.json` (the Dev edition uses its separate profile).
Defaults: [`config/organizer.json`](config/organizer.json).

Native taskbar buttons are restored while Alt or the Windows key is held, and briefly after release, so switching
views can enumerate the windows. The Dock never hides or changes styles on application windows. Each screen must
acknowledge rendered apps before their native taskbar buttons can be removed.

## In the suite bundle

PC Sentinel and Code Red Alarm each open in their own window with their own Windows identity
(AppUserModelID `UltraSuite.sentinel`, `UltraSuite.alarm`), so each has its own taskbar button and icon, and a pinned
Start menu shortcut shares one button with its running window. Closing a window keeps its service running (alarms
still ring).

## Under the hood

- Tauri 2 (Rust): `src-tauri/src/main.rs`. Strip and uninstall survey UI: `ui/index.html`. Icons: `tools/make_icons.py` (Pillow).
- Only the suite and the standalone Alarm and Sentinel builds start `core\ultrasuite-core.exe`. Dock alone ships without it.
- Command line: `--open dock|sentinel|alarm|insights|hub`, `--background`, `--show-dock`, `--quit`, `--uninstall-survey`.
- Organizer: `ITaskbarList::DeleteTab` / `AddTab`; pins read from the pinned-shortcut folder and the Taskband registry value; UI Automation to place the strip; checked recovery journals for tucked-away taskbar buttons in the edition profile. Nothing that touches another app's window runs on the main thread.
- Installer: NSIS via Tauri. The suite uses `installer-hooks.nsh`; standalone builds use `installer-app.nsh` with separate uninstall and startup entries.
- Tests: `cargo test --release` in `src-tauri` (pin matching, watchdog rules).

## Build

From the repo root, follow the [Public build steps](../README.md#for-developers) for the suite and separate installers.
For development, `dev.ps1` runs everything from source with live reload.
