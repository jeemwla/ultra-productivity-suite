# Ultra Suite core

The bundle runs both APIs in one `ultrasuite-core.exe` process. Standalone Code Red Alarm runs only its API and speaker helper. Standalone PC Sentinel runs only its monitoring backend. Each starts and stops its own core. Standalone Ultra Dock has no core. Dev uses `ultrasuite-dev-core.exe`.
From source it runs with `python core/suite_core.py` (add `--edition Dev` for the Dev profile).

## Services and ports

Every service listens on 127.0.0.1 only. Nothing in the core accepts connections from another computer.

| Service | Public port | Dev port | Notes |
|---|---|---|---|
| Code Red Alarm API and page | 8081 | 18081 | Own thread and event loop, so a slow Sentinel request can't delay an alarm |
| PC Sentinel API and page | 8084 | 18084 | Shares the second thread with Insights |
| Speaker helper | 8091 | 18091 | Plays alarms on the chosen output; Dev never rings |
| Local add-on (optional) | 8093 | 18093 | Runs only when a personal add-on file exists |
| Insights collector | 8300 | 18300 | Owner mode and Dev only, see [INSIGHTS.md](INSIGHTS.md) |
| Insights dashboard | 8301 | 18301 | Owner mode and Dev only |

`core/edition_profiles.json` is the single source for these numbers. To check an edition's ports and folders
without starting anything:

~~~powershell
python core/suite_core.py --edition Dev --describe
~~~

## Folders

| Edition | Settings | Data and logs |
|---|---|---|
| Public | `%APPDATA%\UltraSuite\settings.env` | `%LOCALAPPDATA%\UltraSuite\data` |
| Dev | `%APPDATA%\UltraSuite-Dev\settings.env` | `%LOCALAPPDATA%\UltraSuite-Dev\data` |

`settings.env` holds `KEY=value` lines. Blank lines and lines starting with `#` are ignored, a value may be
wrapped in single or double quotes, an `export ` prefix is accepted, and a later line wins over an earlier one.
If the file can't be read, the core logs that and starts with built-in defaults. Values that belong to the edition
(ports, data folder, delivery gates) always override what the file says.

## Logs

The bundle writes `core.log` in the data folder. Standalone logs are `alarm-core.log` and `sentinel-core.log`. Every line starts with local date and time. At startup, a log over 5 MB becomes the `.1` backup, replacing the previous backup.

Useful lines:

- `services starting (N s after launch...)`: how long startup took before the services began to bind.
- `running:` lists the service groups that started for this app.
- `cannot reserve port 8084`: Sentinel could not bind its port. Check for a second process using it. See [Troubleshooting](TROUBLESHOOTING.md).
- `stop requested; stopping services` or `Ctrl+C; stopping services`, then `stopped`: a clean stop.

## Starting and stopping

The core reserves all ports required by the selected app before starting its services. If any required port is busy, startup stops. The bundle starts the alarm group first.

A clean stop (Ctrl+C, Ctrl+Break or SIGTERM in a console) stops the services in reverse order, so the alarm
stops last. Open requests get up to 5 s to finish, then the speaker helper and add-on release their ports.
Ultra Dock currently ends the core process directly when it quits, so this ordered stop applies to console and
source runs.

## Local-only protections

Every app mounts the shared routes from `core/devtools.py`:

- Requests must be addressed to `127.0.0.1`, `localhost` or `[::1]`. A web page that points its own domain name at
  this PC (DNS rebinding) gets 403.
- Changes (POST and other non-GET methods) from a browser are accepted only from the suite's own pages. A website
  open in a browser can't change alarms, power settings or the router VPN.
- Websocket handshakes follow the same Host and Origin rules.
- Services do not send a `Server` header.

These checks are not authentication against other programs running as the same Windows user.

## Shared routes

| Route | Purpose |
|---|---|
| `/__ui/theme.js`, `/__ui/update.js`, `/__ui/icons/<name>.png` | Shared appearance code and app icons |
| `/api/theme` | The appearance chosen in any app (theme, motion, density), saved atomically to `theme.json` |
| `/api/about` | Version, edition and data folder |
| `/api/update`, `/api/update/install` | Public update check and verified install; disabled in Dev |
| `/api/feedback` | Alarm and Sentinel feedback, forwarded with the running version; disabled in Dev |
