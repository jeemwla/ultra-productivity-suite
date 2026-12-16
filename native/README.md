# Ultra Suite 4.0.0-alpha.4 for Windows x64

**Use the [stable suite](https://github.com/jeemwla/ultra-productivity-suite/releases/latest) for everyday work.** This is a native Rust preview, not an in-place update. It uses Win32 controls without a Python runtime, WebView2 or a bundled web server. It does not replace every feature of 3.7.

## Try the alpha

**New in alpha.4:** PC Sentinel previews one synchronized pattern across three fan rings. Choose an effect and colors, set speed, direction and brightness, then confirm separately to send lighting to supported hardware. The one-minute alarm starts with a quiet chime, changes to an urgent tone at 20 seconds and reaches full signal at 36 seconds. It never changes the Windows volume slider.

**New in alpha.3:** the suite opens to a read-only dashboard. Its three cards show PC usage, alarms and timers, and open windows by group. Select a card to open that app separately. The dashboard checks status in the background. It does not deliver alarms. Leave Code Red Alarm running for reminders. If the 3.7 alarm service is active, the alarm card opens your existing schedule.

Open **PC Sentinel** for process readings, sensors and lighting. In **Ultra Dock**, compatible 3.7 folder rules load at startup without changing your saved layout. A local 4.0 assignment takes precedence.

If you have an earlier alpha, close its apps and back up `%LOCALAPPDATA%\UltraSuite4Alpha`. Uninstall only the **4 Alpha** entry before running the new installer. The alpha installer expects a fresh installation folder. Leave the stable suite installed.

Choose one standalone installer or the suite, not both. The unsigned installers use `%LOCALAPPDATA%\Programs` and separate Start menu shortcuts marked **4 Alpha**. They do not register automatic startup or install sensor drivers. Check the release hashes before running them. To remove the preview, uninstall the **4 Alpha** entry in Windows Settings. Data stays in `%LOCALAPPDATA%\UltraSuite4Alpha`. Do not copy 3.7 data into this folder.

| App | What to try | Limits |
| --- | --- | --- |
| Ultra Suite | Check status, then select a card to open the full app. | The dashboard pauses updates when minimized. No built-in updater yet. |
| PC Sentinel | Check CPU, RAM, local drives and network rates. Minimize to pause sampling. | Readings refresh every 2 seconds, every 5 on battery or every 10 in gaming mode. [Temperatures and fans](sentinel/README.md) require a compatible existing 3.7 helper, which runs independently. No fan control or full performance charts. |
| Code Red Alarm | Enter a local time like `07:30`, or enter `60` and choose Start timer. Select repeat days, a phrase or math for alarms. | Keep the app open and the PC awake. Uses default Windows audio. No wake scheduling, speaker selection or forced volume. No migration. Keep a backup alarm. |
| Ultra Dock | Double-click a window to switch to it. Select a window, enter a group name and choose Assign group. | Groups appear inside Dock, not in the Windows taskbar. Windows may prevent access to elevated apps. |

Alarms are local to the alpha. Closing stops delivery. Reminders over 30 minutes late go into **Missed reminders** instead of ringing. The list retains the most recent 100 records; select a row to mark it as seen. Paused timers keep their remaining time across restarts. Sound stops after a minute; dismissal is separate. A phrase is stored in plain text, so do not use a password. Restart after changing time zones. The 3.7 app can still ring independently.

## Set a solid color on supported RGB memory

In PC Sentinel, the **Overview** opens first. Use **Processes**, **Sensors** or **Lighting** for details. Lighting controls are never shown in the suite or on the monitoring overview. Native fan effects are limited to compatible Gigabyte B850M EAGLE WIFI6E ICE hardware and require explicit confirmation. RAM support is separate.

1. Use a trusted local [OpenRGB](https://openrgb.org/) installation. Confirm it recognizes each stick separately as DRAM. Select **Direct** mode for the memory and start its SDK server on this PC (port `6742`). Do not expose the server to other machines.
2. In **PC Sentinel 4 Alpha**, click **Find RGB memory**. Discovery is manual. No server is required for the rest of the monitor.
3. Select one module by its name and location. Enter a six-digit RGB color like `39A8FF`, choose **Apply to selected module**, and check the target in the confirmation prompt.
4. Check the LEDs visually. The SDK does not acknowledge physical changes. Do not rescan or change devices in OpenRGB while applying a color. To return control to another profile, choose it in OpenRGB.

Support depends on the controller, not just the brand. The client accepts SDK v2-compatible descriptors, one uniquely located module per controller, one zone, a matching LED layout and an active per-LED Direct mode. It excludes ambiguous, grouped or unsupported devices. The target is rechecked before sending, but the OpenRGB protocol uses a device index, so a concurrent rescan can still change the target. This is an optional OpenRGB integration, not a universal memory driver. No SMBus writes, voltage controls, clock changes or raw RAM access are implemented in this client.

[OpenRGB protocol reference](https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Documentation/OpenRGBSDK.md) · [Controller definitions](https://github.com/CalcProgrammer1/OpenRGB/blob/release_0.9/RGBController/RGBController.h)

## Build and check

From `native/` on Windows x64, with stable Rust MSVC, Visual Studio C++ build tools and the Windows SDK:

```powershell
cargo test --workspace --locked
cargo build --workspace --release --locked
# Optional: 64-bit Python with psutil, for a disposable desktop test only
python tests/windows_smoke.py
# Separate debug executable with the audio module excluded for expiry tests
cargo build -p ultra-v4 --features silent-test --target-dir target/silent --locked
python tests/windows_smoke.py --silent
# NSIS 3 from the Tauri cache under %LOCALAPPDATA% is required for packaging
.\packaging\build.ps1
```

The binary is `target/release/ultra-v4.exe`. Run it without arguments for the launcher or use `--app alarm`, `--app dock` or `--app sentinel`. The four installers go to `packaging/dist/`.

The smoke test uses a private Windows desktop and temporary app data. Close existing 4 Alpha apps before the normal smoke test. It checks real windows, timer pause and resume, monitoring, process readings and group selection. Only the separate silent test build runs short timers through expiry, snooze and dismissal. The packaging script rejects that binary. RGB tests use simulated servers only.

Before a stable release: test clean install and rollback, alarm migration and delivery, hardware and speaker coverage, sleep and wake, multiple monitors, taskbar recovery, DPI and accessibility, and performance against matching 3.7 workloads. Keep the alpha out of the stable update channel.
