# Ultra Productivity Suite

Monitor your PC, set alarms or organize your taskbar. **Download one Windows app** or get all three in Ultra Suite.

[Install or switch](docs/INSTALL.md) · [Screens and controls](docs/SCREENS.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) · [Release notes](https://github.com/jeemwla/ultra-productivity-suite/releases) · [Report a problem](https://github.com/jeemwla/ultra-productivity-suite/issues/new/choose)

## Download for Windows x64

Choose an `.exe` below, or use the **[PowerShell install menu](docs/POWERSHELL.md)**. Choose **4** in the menu to install everything with one setup wizard.

| App | What it does | Download (.exe) |
| --- | --- | --- |
| <img src="core/static/icons/sentinel.png" width="32" alt=""> **[PC Sentinel](pc_sentinel/README.md)** | Compare CPU and GPU load, temperatures, fan speeds and network performance. | [Download PC Sentinel 3.7.0](https://github.com/jeemwla/ultra-productivity-suite/releases/download/apps-v3.7.0/PCSentinel-Setup-3.7.0-x64.exe) |
| <img src="core/static/icons/alarm.png" width="32" alt=""> **[Code Red Alarm](code_red_alarm/README.md)** | Schedule alarms and timers on your chosen speaker. Add a phrase or math problem to dismiss an alarm. | [Download Code Red Alarm 3.7.0](https://github.com/jeemwla/ultra-productivity-suite/releases/download/apps-v3.7.0/CodeRedAlarm-Setup-3.7.0-x64.exe) |
| <img src="core/static/icons/dock.png" width="32" alt=""> **[Ultra Dock](ultra_dock/README.md)** | Group open windows into taskbar folders and keep your favorite apps separate. | [Download Ultra Dock 3.7.0](https://github.com/jeemwla/ultra-productivity-suite/releases/download/apps-v3.7.0/UltraDock-Setup-3.7.0-x64.exe) |
| <img src="ultra_dock/src-tauri/icons/32x32.png" width="32" alt=""> **Ultra Suite** | All three apps and a hub in a single installation. | [Download Ultra Suite 3.7.0](https://github.com/jeemwla/ultra-productivity-suite/releases/download/v3.7.0/UltraSuite-Setup-3.7.0-x64.exe) |

> [!IMPORTANT]
> Choose one format per PC. If Ultra Suite is already installed, keep it or [back up before switching](docs/INSTALL.md#switching-formats). The installers are unsigned. Check the SHA-256 and known limitations for your download: [individual apps](https://github.com/jeemwla/ultra-productivity-suite/releases/tag/apps-v3.7.0) or [full bundle (Latest)](https://github.com/jeemwla/ultra-productivity-suite/releases/latest).

## First things to try

- **PC Sentinel:** Open Overview, then Cooling. Windows counters work without the optional sensor service. For more readings, choose **Set up sensors**. Fan curves preview targets, not continuous control. [Check lighting and sensor support](pc_sentinel/README.md).
- **Code Red Alarm:** Choose a speaker under **Sound**, press **Test**, then set a one-minute alarm. Keep the PC and service running. Use a backup for important reminders until you have tested delivery on your PC.
- **Ultra Dock:** Open **Settings** and group two apps. Try **Show all** to bring back the regular taskbar buttons. Check the layout on each monitor.
- **Ultra Suite:** Open the hub to check app status and launch each tool. The bundle includes all three; you do not need the individual installers.

## Public release and Dev edition

Desktop, sleep/wake, multi-monitor, laptop and clean-PC acceptance remain separate from automated tests.

The Dev edition is for the owner's local testing and is not offered here as a public download. Its app identities, data directories and service ports are separate from Public. Dev disables alarm delivery, wake scheduling, GitHub self-updates and production reporting; Dock grouping defaults to off.

Ultra Suite Insights is a maintainer dashboard for collected usage/feedback events and GitHub statistics. Its services load in owner mode or Dev. It is not a fourth consumer app or a requirement for the three public utilities. See [docs/INSIGHTS.md](docs/INSIGHTS.md).

The [roadmap](ROADMAP.md) tracks planned work. Roadmap entries are not released features.

## Appearance and accessibility

The apps provide light/dark appearance options and additional themes, with motion preferences. Work on collapsible navigation, theme-matched scrolling, keyboard access, compact layouts and larger process lists is tracked in the roadmap.

## Privacy and optional connections

Core services bind to loopback and run locally. They answer only requests addressed to this PC, and accept changes from a browser only when they come from the suite's own pages. Alarm scheduling and local hardware monitoring do not require a hosted account. [docs/CORE.md](docs/CORE.md) lists every port and protection.

Network-dependent features include update checks, optional sensor setup downloads, latency probes, the on-demand speed test, configured VPN controls, optional usage reporting and submitted feedback.

Usage reporting is opt-in. Feedback (3 to 1,000 characters) sends the entered message and category with app/version information, Windows version and a random local identifier to the configured maintainer collector. Feedback and reporting are not required to use the local apps. The identifier is pseudonymous; it should not be described as proving anonymity.

Optional device integrations remain available for configured setups. Router-specific VPN controls require separate setup.

## Documentation

| Document | Covers |
|---|---|
| [Install on Windows](docs/INSTALL.md) | Choose an installer, verify the file or switch formats |
| [PowerShell install menu](docs/POWERSHELL.md) | Download one app or the full suite, with a built-in checksum check |
| [docs/SCREENS.md](docs/SCREENS.md) | What each app's main screens show, in text |
| [docs/SETTINGS.md](docs/SETTINGS.md) | PC Sentinel's Settings / Extras page |
| [docs/PSU_CATALOG.md](docs/PSU_CATALOG.md) | The offline PSU catalog, its source and limits |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | Empty windows, busy ports, silent alarms, missing sensors |
| [docs/CORE.md](docs/CORE.md) | The background core: ports, folders, logs, stopping, local-only protections |
| [docs/INSIGHTS.md](docs/INSIGHTS.md) | The maintainer dashboard and event collector |

## For developers

[Native 4.0 alpha](native/README.md): isolated Windows builds, current feature gaps and optional OpenRGB memory lighting. The alpha does not replace the downloads above.

[![CI](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/ci.yml) [![CodeQL](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/codeql.yml/badge.svg?branch=main)](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/codeql.yml) [![Latest bundle](https://img.shields.io/github/v/release/jeemwla/ultra-productivity-suite?label=bundle)](https://github.com/jeemwla/ultra-productivity-suite/releases/latest) [![License: MIT](https://img.shields.io/github/license/jeemwla/ultra-productivity-suite)](LICENSE)

| Path | Purpose |
|---|---|
| pc_sentinel/ | Hardware, storage, battery, network and system tools |
| code_red_alarm/ | Alarm scheduling, audio helper and frontend |
| ultra_dock/ | Tauri desktop windows, taskbar organizer and installer |
| core/ | Shared backend startup, themes, local API guard and update routes |
| insights/ | Owner/Dev-only event collector and maintainer dashboard |
| tests/ | Backend, native-policy and frontend-helper regression tests |

Run backend tests from the repository root (Node.js 22 or newer expands the test glob itself, so the command also works in PowerShell). Install `requirements.txt` and `requirements-build.txt` first, as CI does. Some tests create temporary folders under the gitignored `private/` folder, so create it first in a fresh clone:

~~~powershell
New-Item -ItemType Directory -Force private | Out-Null
python -W ignore -m unittest discover -s tests
node --test tests/*.test.cjs
~~~

To run the core from source with its logs in the console, use `python core/suite_core.py` (Public) or `python core/suite_core.py --edition Dev`; Ctrl+C stops the services in order. `--describe` prints the edition's folders and ports without starting anything.

Run native tests in ultra_dock/src-tauri:

~~~powershell
cargo test --release
~~~

Tests use isolated data and must never reach the real audio helper. Check the next alarm before installs or disruptive work and preserve a 30-minute protection window. Development and production alarm databases must remain separate.

Build tools: Python with requirements.txt and the packaging tools, Rust/MSVC, Visual Studio C++ Build Tools, and Node.js. Build the Public bundle first, then the separate apps from the same core and `VERSION`:

~~~powershell
.\build_release.ps1 -Edition Public
.\tools\build_apps.ps1
~~~

The three individual installers go to `build/apps/`. Building does not install or publish anything. Keep standalone assets under `apps-vX.Y.Z` as a separate release, never GitHub Latest. Older suite updaters expect a bundle there.

## License

MIT. See [LICENSE](LICENSE). Third-party integrations retain their own licenses.
