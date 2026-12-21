# Building and testing Ultra Suite

[![CI](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/ci.yml) [![CodeQL](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/codeql.yml/badge.svg?branch=main)](https://github.com/jeemwla/ultra-productivity-suite/actions/workflows/codeql.yml) [![Latest bundle](https://img.shields.io/github/v/release/jeemwla/ultra-productivity-suite?label=bundle)](https://github.com/jeemwla/ultra-productivity-suite/releases/latest) [![License: MIT](https://img.shields.io/github/license/jeemwla/ultra-productivity-suite)](../LICENSE)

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


## PC Sentinel source files


| File | Role |
|---|---|
| `backend/main.py` | API on `127.0.0.1:8084`; one background loop polls every second and every open window gets the same snapshot, plus the last two minutes for the charts (`/api/history`) |
| `backend/lhm_collector.py` | Sensor sources (LibreHardwareMonitor web server, then WMI, then Windows counters), grouping, health score |
| `backend/native_sensors.py` | Windows performance counters for any GPU vendor, device info, other monitoring apps |
| `backend/storage_health.py` | Drive health and wear, merged with LibreHardwareMonitor SMART data |
| `backend/system_tools.py` | Top apps (CPU, GPU, video memory), power plans, power mode, refresh rate, LibreHardwareMonitor setup |
| `backend/laptop.py` | Battery page: health, cycles, watts, history (Windows battery report), brightness |
| `backend/net_monitor.py`, `speedtest.py` | Latency checks (`PING_TARGETS`) and the speed test |
| `backend/glinet_vpn.py`, `glinet_api.py` | Optional VPN button: runs the PowerShell script set in `ONESCRIPT_PATH` |
| `frontend/index.html` | The app's page |
| `frontend/battery_view.js`, `edit_layout.js`, `sentinel_panels.js`, `psu_picker.js` | Battery page, Overview layout editor, measurement and writer panels, PSU catalog picker |
| `dev_preview.py` | Developer preview with fixture data (not packaged) |

## Developer preview

Every page, including the Battery page and the laptop Cooling note, can be checked on any PC with fixture data and without changing anything on it:

```powershell
cd pc_sentinel
$env:SENTINEL_PREVIEW = "laptop"   # or "desktop"
$env:ULTRASUITE_CONF = "$env:TEMP\sentinel-preview"   # required: settings saved in preview go here
python -m uvicorn backend.main:app --host 127.0.0.1 --port 8098
```

The fixture is `tests/fixtures/sentinel_preview.json` (captured from a desktop with names, serial numbers and paths replaced). In the laptop preview the battery cycles between on battery, charging and plugged in every 45 seconds; `SENTINEL_PREVIEW_BATTERY=discharging`, `charging` or `plugged` holds one state. Power plan, power mode, refresh rate and brightness changes stay in memory; installing sensors, Max Performance, the measurement and router controls answer that preview mode keeps them off.

## Tests

From the repository root: `python -m unittest discover -s tests -p "test_*.py"` and `node --test tests/*.test.cjs`. Sentinel's own suites include `test_sentinel_hardening.py`, `test_sentinel_laptop.py`, `test_sentinel_extras.py`, `test_storage_writers.py`, `sentinel_ui_polish.test.cjs`, `battery_ui.test.cjs` and `storage_ui.test.cjs`. In a separate worktree, create an empty `private` folder first; some tests make temporary folders there.

## Code Red Alarm source files


| File | Role |
|---|---|
| `backend/main.py` | API on `127.0.0.1:8081`: alarms (SQLite), scheduler, live updates over WebSocket, speaker settings |
| `backend/clock.py` | Local time straight from Windows, and the "is this alarm due?" rule (unit tested) |
| `backend/audio_enforcer.py` | Speaker helper on `127.0.0.1:8091`: lists outputs, plays the siren on the chosen one ([sounddevice](https://python-sounddevice.readthedocs.io/)), volume lock ([pycaw](https://github.com/AndreMiras/pycaw)), runs the VPN script |
| `frontend/index.html` | The app's page (every theme, desktop and phone sizes) |

`python backend/audio_enforcer.py --list-devices` prints the outputs this PC has.

## Ultra Dock and desktop integration


- Tauri 2 (Rust): `src-tauri/src/main.rs`. Strip and uninstall survey UI: `ui/index.html`. Icons: `tools/make_icons.py` (Pillow).
- Only the suite and the standalone Alarm and Sentinel builds start `core\ultrasuite-core.exe`. Dock alone ships without it.
- Command line: `--open dock|sentinel|alarm|insights|hub`, `--background`, `--show-dock`, `--quit`, `--uninstall-survey`.
- Organizer: UI Automation locates the strip. Pins come from the pinned-shortcut folder and the Taskband registry value. The default layout adds folders without removing taskbar buttons or intercepting keyboard shortcuts. Optional native combining uses window AppUserModelIDs. Recovery can still call `ITaskbarList::AddTab` for windows hidden by older versions.
- Installer: NSIS via Tauri. The suite uses `installer-hooks.nsh`; standalone builds use `installer-app.nsh` with separate uninstall and startup entries.
- Tests: `cargo test --release` in `src-tauri` (pin matching, watchdog rules).

## Build

From the repo root, follow the [build steps above](#building-and-testing-ultra-suite) for the suite and separate installers.
For development, `dev.ps1` runs everything from source with live reload.
