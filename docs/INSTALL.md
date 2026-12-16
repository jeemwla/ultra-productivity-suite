# Install on Windows x64

[Downloads](../README.md#download-for-windows-x64) · [Screens](SCREENS.md) · [Troubleshooting](TROUBLESHOOTING.md)

## Choose an installer

The easiest option is to [download an EXE](../README.md#download-for-windows-x64) and open it. Prefer a command? The [PowerShell menu](POWERSHELL.md) downloads your choice and checks the file before starting setup.

- **Just one app:** On the [standalone release page](https://github.com/jeemwla/ultra-productivity-suite/releases/tag/apps-v3.7.0), choose `PCSentinel`, `CodeRedAlarm` or `UltraDock` under **Assets**. The apps have separate Start menu entries and uninstallers. Running multiple individual apps together still needs testing.
- **All three with a hub:** Use the [3.7.0 bundle](https://github.com/jeemwla/ultra-productivity-suite/releases/latest). GitHub marks the bundle **Latest** so older updaters never mistake an individual app for the whole suite.

Download the `.exe`, not the source archive. You don't need Python, Rust or Docker. The windows use WebView2, which setup may need to download. The installers are unsigned, so Windows may show a SmartScreen warning.

## Verify and run

1. In the folder containing the download, open PowerShell. Use the exact file name you downloaded, for example `Get-FileHash .\UltraDock-Setup-3.7.0-x64.exe -Algorithm SHA256`.
2. Compare the full hash to the one on the corresponding release page. Ignore differences in capitalization. If it doesn't match, don't run the file.
3. Run the installer and open the app from Start. Sharing how you found the app is optional. In PC Sentinel, you can skip the sensor service and PawnIO driver and choose **Set up sensors** later. Full sensor setup requires administrator permission.
4. Check [the first steps for your app](../README.md#first-things-to-try). For new versions, check [Releases](https://github.com/jeemwla/ultra-productivity-suite/releases) manually. Standalone Dock has no in-app update check.

## Switching formats

Do not install the bundle and individual apps on the same PC. The 3.7.0 installers check for the other format. Keep your current format unless you intend to switch.

1. Check for active timers and upcoming alarms. Wait until nothing is ringing or due in the next 30 minutes. Set a separate backup reminder for anything important.
2. Quit the affected apps from the notification area. Save private copies of `%APPDATA%\UltraSuite` and `%LOCALAPPDATA%\UltraSuite` outside the installation folders. These can contain credentials, preferences and alarm data. Don't post them in an issue.
3. In **Windows Settings > Apps > Installed apps**, uninstall Ultra Suite before installing individual apps, or remove all standalone apps before installing the bundle. Keep your data. Automatic migration and downgrades are unverified.
4. After setup, check schedules, speaker selection and taskbar layout. Test an alarm while awake before relying on it.
