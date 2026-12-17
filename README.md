# Ultra Productivity Suite

Find out why your PC slowed down, hear your alarm on the right speaker, or bring order to a crowded taskbar. Install the Windows app you need today, or get all three in one place.

## Download for Windows x64

| Choose an app | What it helps you do | Installer |
| --- | --- | --- |
| <img src="core/static/icons/sentinel.png" width="32" alt=""> [PC Sentinel](pc_sentinel/README.md) | Spot the apps using the most resources and see whether heat, memory or your connection could explain a slowdown. | [Download PC Sentinel 3.7.4](https://github.com/jeemwla/ultra-productivity-suite/releases/download/apps-v3.7.4/PCSentinel-Setup-3.7.4-x64.exe) |
| <img src="core/static/icons/alarm.png" width="32" alt=""> [Code Red Alarm](code_red_alarm/README.md) | Wake up to your chosen speaker, set repeat reminders and run several timers at once. | [Download Code Red Alarm 3.7.4](https://github.com/jeemwla/ultra-productivity-suite/releases/download/apps-v3.7.4/CodeRedAlarm-Setup-3.7.4-x64.exe) |
| <img src="core/static/icons/dock.png" width="32" alt=""> [Ultra Dock](ultra_dock/README.md) | Group open apps into taskbar folders while keeping your everyday favorites one click away. | [Download Ultra Dock 3.7.4](https://github.com/jeemwla/ultra-productivity-suite/releases/download/apps-v3.7.4/UltraDock-Setup-3.7.4-x64.exe) |
| <img src="ultra_dock/src-tauri/icons/32x32.png" width="32" alt=""> [Ultra Productivity Suite](#all-three-in-one-place) | Open all three tools from one hub, see your next alarm and check on your PC at a glance. | [Download Ultra Suite 3.7.4](https://github.com/jeemwla/ultra-productivity-suite/releases/download/v3.7.4/UltraSuite-Setup-3.7.4-x64.exe) |

Already have Ultra Suite? Use the full suite installer to update. Choose either the bundle or individual apps on a PC. [Back up before switching](docs/INSTALL.md#switching-formats).

Prefer PowerShell? The [install menu](docs/POWERSHELL.md) checks the download for you. Pick 1, 2 or 3 for one app, or 4 for the full suite. The installers are unsigned, so Windows may show a SmartScreen warning. [How to verify your download](docs/INSTALL.md#verify-and-run)

## First things to try

### PC Sentinel: Where did the speed go?

A game starts stuttering just as the fans get loud. Open Overview to see which apps are busy, then compare the last two minutes of CPU, graphics and memory use with temperatures and fan speeds. If a video call keeps freezing instead, run a speed test to see how much your connection slows down under load.

Check drive wear and laptop battery health, set alerts for high readings, adjust display refresh rates and preview synchronized fan lighting before applying it to supported hardware. [See what PC Sentinel can show on your PC](pc_sentinel/README.md)

### Code Red Alarm: Make your alarm harder to dismiss by accident

Wake up to a gentle chime. A one-minute ring starts at 10%, changes to an urgent tone after 20 seconds and reaches full strength after 36 seconds. Choose a longer ring to stretch the same pattern.

Leave your headphones plugged in and send tomorrow's alarm to your speakers. To make it harder to dismiss by accident, choose a phrase to type or a short math problem to solve.

Run separate timers for a focus session, laundry and dinner. Give each one a name so you know what needs attention. [Choose a speaker, set an alarm or start a timer](code_red_alarm/README.md)

### Ultra Dock: Find the right window without closing the rest

Group meeting apps in a Calls folder and editing tools in another. If an app has several windows, pick the one you want by title.

Folders appear alongside regular taskbar buttons by default. Windows handles Alt+Tab and Task View. If you prefer fewer buttons, try **Native folder buttons** in Layout. [Organize your first folder](ultra_dock/README.md)

### All three in one place

Choose Ultra Productivity Suite if you want one setup wizard and one place to open everything. The hub shows each app's status, your next alarm and a quick look at your PC. Open the tool you need in its own window. When an update is available, the hub lets you know.

## Make it yours

Choose a light or dark theme and reduce or turn off motion. In PC Sentinel, [hide pages you don't use](docs/SETTINGS.md). For more temperatures and fan readings, choose Set up sensors. You can skip this step and start with basic Windows readings.

## Privacy and connections

No account is needed. Your alarms and hardware monitoring run on your PC. Update checks, sensor downloads, network tests and optional catalog updates use the internet. Usage reporting is opt-in.

If you send feedback, it includes your message, category, app and Windows versions, and a random identifier for this installation. Leave private information out of your message.

## Testing the next version

[Download the 4.0 alpha.7 preview](https://github.com/jeemwla/ultra-productivity-suite/releases/tag/v4.0.0-alpha.7) to try the native Rust apps, including the redesigned fan lighting editor. The dashboard shows PC usage, alarms and timers, and Dock groups. Select a card to open its app.

**Looking for RAM lighting?** PC Sentinel 4 Alpha supports one Corsair DDR5 kit on a specific AMD configuration. It also lists eligible Windows Dynamic Lighting devices. [Check the hardware and driver requirements](native/README.md#lighting-in-pc-sentinel-4-alpha) before installing. The stable app lists memory but cannot change its color.

Keep 3.7 for important alarms and taskbar folders. The preview uses separate data. Its Dock groups windows inside the app and its alarm requires an awake PC. [Read the preview guide](native/README.md) before installing.

[Installation guide](docs/INSTALL.md) · [Screens and controls](docs/SCREENS.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) · [Release notes](https://github.com/jeemwla/ultra-productivity-suite/releases/latest) · [Report a problem](https://github.com/jeemwla/ultra-productivity-suite/issues/new/choose) · [MIT license](LICENSE)
