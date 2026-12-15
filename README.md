# Ultra Suite

[![CI](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/ci.yml) [![CodeQL](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/codeql.yml/badge.svg?branch=main)](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/codeql.yml) [![Latest release](https://img.shields.io/github/v/release/jeemwla/ultra-productivity-suite?label=release)](https://github.com/jeemwla/ultra-productivity-suite/releases/latest) [![License: MIT](https://img.shields.io/github/license/jeemwla/ultra-productivity-suite)](LICENSE)

## Pick the Windows app you need

| App | When it helps | First thing to try |
|---|---|---|
| [PC Sentinel](pc_sentinel/README.md) | Your PC suddenly feels slow. See which processes are busy, then compare CPU and GPU load with temperatures, memory and fan speeds. | Open Overview, then Cooling. Basic readings work without a driver. |
| Code Red Alarm | You dismiss reminders without thinking or Windows sends them to the wrong speaker. Choose the output and, if you want, require a phrase or a short math problem to dismiss an alarm. | Test a one-minute alarm on the speaker you actually use. Keep the PC and alarm service running. |
| Ultra Dock | You lose the window you need among dozens of open apps. Group related windows in taskbar folders and keep frequently used apps one click away. | Make one folder for a project. Leave your most-used apps ungrouped. |

## Downloads for Windows x64

[Get the published installer and release notes](https://github.com/jeemwla/ultra-productivity-suite/releases/latest). Check the tag before installing. Version 2.x is the all-in-one bundle.

Version 3.0 is in testing. It adds three separate installers, so installing the alarm won't start a hardware monitor, and installing the monitor won't change your taskbar. Each app has its own Start menu entry. The combined installer remains available for existing users. Use either the bundle or individual installers on one PC, not both. Back up alarms and settings before switching.

### Getting started

Only first-time setup asks how you found the app. Skip it or explicitly share the source with the developer. For temperatures and fan speeds, choose **Yes** when setup offers full hardware sensors, then approve the Windows permission prompt. PC Sentinel installs the read-only helper and sets up the PawnIO driver if needed. No separate LibreHardwareMonitor app is required. You can skip setup and choose **Set up sensors** in PC Sentinel later. Available readings depend on your hardware. Lighting supports the three ARGB headers and LED_C output on the Gigabyte B850M EAGLE WIFI6E ICE. The Skyloong GK68HE Pro must be in Direct mode. Corsair CMH modules are listed individually without color controls. No separate lighting service is required. The fan curve designer previews targets without changing fan speeds.

Python, Rust and Docker are not end-user prerequisites for the bundled desktop installer. Windows' WebView2 runtime is needed for the windows; initial [runtime setup](https://v2.tauri.app/distribute/windows-installer/#webview2-installation-options) can require a download.

Uninstall through Windows Settings > Apps. Back up any alarm schedules you need before removing app data.

## Features and limits

PC Sentinel includes CPU, GPU and memory readings; grouped process usage; cooling sensors; drive information; network latency; an on-demand speed test; Windows power/display controls; sensor tables; and a diagnostic export. Battery information is shown when a battery is detected. Desktop users can search an offline PSU catalog by brand, wattage, form factor and model, or enter details manually. See the [catalog sources and limitations](docs/PSU_CATALOG.md).

Sensor availability depends on the hardware, Windows permissions and the data source. Missing readings must remain unavailable. Component power estimates are not a wall-power measurement. A PSU rating describes capacity, not current consumption.

Code Red Alarm starts with no sample alarms. New drafts have no repeat days, Code Red and Wake-up math off, forced full volume off, and browser ringing off. The default output follows Windows; users can choose a specific speaker. Existing saved alarms and explicit preferences are retained.

Code Red Alarm runs on the local PC. It needs the PC and alarm service available. Speaker delivery, wake-from-sleep support and foreground behavior need validation on the intended machine. Do not rely on an untested installation for a critical reminder.

Ultra Dock's source includes category folders, per-app overrides, a managed-app count setting, and checked recovery journals for native taskbar buttons. Taskbar layout and switching behavior need native acceptance on the intended monitor setup. The source's newer recovery and layout changes are not evidence of a newer published installer.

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
| [docs/SCREENS.md](docs/SCREENS.md) | What each app's main screens show, in text |
| [docs/SETTINGS.md](docs/SETTINGS.md) | PC Sentinel's Settings / Extras page |
| [docs/PSU_CATALOG.md](docs/PSU_CATALOG.md) | The offline PSU catalog, its source and limits |
| [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) | Empty windows, busy ports, silent alarms, missing sensors |
| [docs/CORE.md](docs/CORE.md) | The background core: ports, folders, logs, stopping, local-only protections |
| [docs/INSIGHTS.md](docs/INSIGHTS.md) | The maintainer dashboard and event collector |

## For developers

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

Build tools: Python with requirements.txt and the packaging tools, Rust/MSVC, Visual Studio C++ Build Tools, and Node.js. build_release.ps1 builds the installer from VERSION. Building and installing are separate actions.

## License

MIT. See [LICENSE](LICENSE). Third-party integrations retain their own licenses.
