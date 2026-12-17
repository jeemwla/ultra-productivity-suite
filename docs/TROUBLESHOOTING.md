# Troubleshooting

[Downloads](../README.md#download-for-windows-x64) · [Installation guide](INSTALL.md) · [Report an issue](https://github.com/jeemwla/ultra-productivity-suite/issues/new/choose)

## Setup says another installation is present

Use Windows Settings > Apps > Installed apps to check whether you have the suite or individual apps. Stay with your current format or [back up before switching](INSTALL.md#switching-formats). Do not delete settings or registry keys to bypass setup.

## Find the right log

Open `%LOCALAPPDATA%\UltraSuite\data` and look for `alarm-core.log` (Code Red Alarm), `sentinel-core.log` (PC Sentinel) or `core.log` (bundle). Remove personal details before sharing excerpts.

## An app window stays empty or says it can't connect

If no alarm or timer is active or due in the next 30 minutes, quit the affected app or bundle from the notification area and reopen it from Start. If the error persists, look for `cannot reserve port` in the log. Another app may be using the same port (8081 for Alarm, 8084 for Sentinel).

Check which process holds a port:

~~~powershell
Get-NetTCPConnection -LocalPort 8084 -State Listen | Select-Object OwningProcess
~~~

## Alarms only ring in open windows

Check the Sound card for a speaker warning. Choose your output and press Test. Keep the alarm service running when you close the window. If you still hear nothing, check the Alarm or bundle log for a conflict on port 8091. Use a backup reminder while troubleshooting.

## Sentinel shows few temperatures or fans

Choose Set up sensors and approve the Windows permission prompt to add supported temperature, fan and power readings. You don't need a separate monitoring app. Some laptops manage fans without reporting speeds. [Hide Cooling when no fans are reported](SETTINGS.md) if you'd rather skip an empty page.

## I see the same app twice

If an app appears both on the Windows taskbar and in a Dock folder, the folder is an extra shortcut to the same window. Open **Ultra Dock > Layout** and turn on **Native folder buttons** to remove the extra shortcuts. Windows controls whether each group appears as one button. If you still see separate buttons, check **Combine taskbar buttons and hide labels** in Windows taskbar settings.

## I want my regular taskbar buttons back

To keep your Windows buttons and add folder previews next to them, turn off **Native folder buttons** in Layout. This also brings back the app limit and window list controls.

To turn off the groups entirely, choose **Show all** in Ultra Dock. If the taskbar is crowded, open Settings from the notification area. Choose **Organize** to return to your groups.

## Settings changes seem ignored

In PC Sentinel, choose Save settings after changing your pages. Reset draft to defaults only changes the form until you save. In Ultra Dock, look for Save again if a change didn't stick.

## Appearance resets to System

The shared appearance file is `theme.json` in the data folder. If it was damaged or edited by hand, each field that
isn't a known choice falls back to its default. Choosing the theme again in any app rewrites it.

## Feedback doesn't send

Check your internet connection. Your message must be 3 to 1,000 characters.
"Too much feedback from this PC" means the hourly limit was reached; try again later.
