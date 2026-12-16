# Troubleshooting

[Downloads](../README.md#download-for-windows-x64) · [Installation guide](INSTALL.md) · [Report an issue](https://github.com/jeemwla/ultra-productivity-suite/issues/new/choose)

## Setup says another installation is present

Use Windows Settings > Apps > Installed apps to check whether you have the suite or individual apps. Stay with your current format or [back up before switching](INSTALL.md#switching-formats). Do not delete settings or registry keys to bypass setup.

## Find the right log

Open `%LOCALAPPDATA%\UltraSuite\data` and look for `alarm-core.log` (Code Red Alarm), `sentinel-core.log` (PC Sentinel) or `core.log` (bundle). Standalone Dock does not run a core. [Core logs](CORE.md#logs) explain the messages. Remove personal details before sharing excerpts.

## An app window stays empty or says it can't connect

Alarm and Sentinel need local services on 127.0.0.1 (Alarm 8081, Sentinel 8084; Dev adds 10000). Look for `cannot reserve port` in the relevant log. If no alarm or timer is due soon, quit the affected app or bundle from the notification area and reopen it from Start. If the error persists, check for a conflicting process.

Check which process holds a port:

~~~powershell
Get-NetTCPConnection -LocalPort 8084 -State Listen | Select-Object OwningProcess
~~~

## Alarms only ring in open windows

Check the Sound card for a speaker helper warning. Select the intended output and press Test. Check the Alarm or bundle log for a conflict on port 8091. The Dev edition never rings by design. Use a backup reminder while troubleshooting.

## Sentinel shows few temperatures or fans

Windows counters give a limited set of readings. Sentinel's sensor setup, or the free LibreHardwareMonitor running
with its web server on port 8085, adds temperatures, fans and power sensors. Readings a source can't provide stay
unavailable instead of showing zero.

## Settings changes seem ignored

`settings.env` is read when the core starts, so restart the affected app or bundle after editing it. Values that belong to the edition
(ports, data folder, Dev gates) can't be changed there. A line without `=` is ignored. If the file can't be read at
all, the relevant log says so and the core uses defaults.

## Appearance resets to System

The shared appearance file is `theme.json` in the data folder. If it was damaged or edited by hand, each field that
isn't a known choice falls back to its default. Choosing the theme again in any app rewrites it.

## Feedback doesn't send

The message must be 3 to 1,000 characters. Feedback is off in the Dev edition and in builds without a collector.
"Too much feedback from this PC" means the hourly limit was reached; try again later.

## Insights shows a GitHub warning

The note under the GitHub card says what went wrong. A rate limit clears by itself, a rejected token needs a new
`GITHUB_TOKEN` (or none, for public numbers), and traffic numbers need a token with push access. See
[INSIGHTS.md](INSIGHTS.md).
