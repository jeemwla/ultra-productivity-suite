# Ultra Suite 4.0.0-alpha.7 for Windows x64

**Use the [stable suite](https://github.com/jeemwla/ultra-productivity-suite/releases/latest) for everyday work.** This is a native Rust preview, not an in-place update. It uses Win32 controls without a Python runtime, WebView2 or a bundled web server. It does not replace every feature of 3.7.

## Try the alpha

**New in alpha.7:** Fan lighting has an effect gallery and color circles that match the chosen effect. The preview shows one fan by default, or the number of fans you chain on each header.

**New in alpha.6:** [Lighting](#lighting-in-pc-sentinel-4-alpha) has a color wheel, separate device tabs and one Memory section for both sticks. In Code Red Alarm, switch to Timer for quick durations.

**New in alpha.4:** PC Sentinel previews one synchronized pattern across three fan rings. Choose an effect and colors, set speed, direction and brightness, then confirm separately to send lighting to supported hardware. The one-minute alarm starts with a quiet chime, changes to an urgent tone at 20 seconds and reaches full signal at 36 seconds. It never changes the Windows volume slider.

**Dashboard:** The suite opens to a read-only dashboard. Its three cards show PC usage, alarms and timers, and open windows by group. Select a card to open that app separately. The dashboard checks status in the background. It does not deliver alarms. Leave Code Red Alarm running for reminders. If the 3.7 alarm service is active, the alarm card opens your existing schedule.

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

## Lighting in PC Sentinel 4 Alpha

For standard Windows Dynamic Lighting, choose **Lighting > Find lighting devices**, select the exact device, enter a six-digit RGB value and choose **Apply to selected device**. Confirm the device name. A color can affect every lamp on the selected device. Only available, connected peripheral, chassis or unclassified arrays without virtual keys are eligible. A motherboard entry does not identify a RAM module.

**Memory** appears for a supported RGB kit, not just because RAM is installed. The direct control requires two 16 GB Corsair Vengeance RGB DDR5 sticks from the `CMH32GX5M2E6000C36` kit on AMD FCH, with two matching `1B1C:0901` protocol 4 controllers. Close other lighting utilities first.

1. In **Lighting > Memory**, choose **Both**, **Memory 1** or **Memory 2**. These numbers identify the controllers, not physical slot labels.
2. Pick a color on the wheel or choose a preset. Adjust brightness under the wheel. The illustration shows your selection, not a hardware reading.
3. Choose **Live color** to apply the selection. Approve the Windows prompt once. In the live editor, choose more colors or switch sticks without another confirmation for each edit. Choose **Done** to finish. The session ends after three idle minutes or ten minutes total. Changes are temporary.

**Fans** works the same way on any PC:

1. Pick an effect from **Simple**, **Motion** or **Scenes**. Each tile previews its colors.
2. Set the colors. Solid takes one color, Gradient two to four, and motion effects one to four. Choose **+** to add a color, then select a circle and pick its color on the wheel. Scenes such as Rainbow wave use their own colors, so the wheel hides.
3. Adjust **Speed**, **Size**, **Direction** and **Brightness**. Each option appears only when the effect uses it.
4. Under **Setup**, set how many fans share each ARGB header and the total LEDs on that header. The preview splits the LEDs across those fans the way a daisy chain does.

The preview draws one fan unless you choose more in Setup. It never counts sensors as fans, because a hub or pump can report a speed without being a lit fan. The speed shown is the average of fans reporting more than 0 RPM, including GPU fans when the sensor helper provides them. The blades turn slower than the real fans so you can see the motion. If no speed is reported, the preview says so.

The preview refreshes 60 times a second while Sentinel is the active window and 20 times a second behind other windows. It stops when you leave Fans or minimize.

The optional Corsair path requires the signed PawnIO driver and `PawnIOLib.dll` in its default location. Place the unmodified `SmbusPIIX4.bin` from [PawnIO.Modules 0.2.12](https://github.com/namazso/PawnIO.Modules/releases/tag/0.2.12) beside `PCSentinel4.exe`. The app requires SHA-256 `91f9b4b1c39e3d399ce48477a89d8f6bd3e58a2241064a4daec3a1513dff56e5`. The module is not bundled. [Module source](https://github.com/namazso/PawnIO.Modules/blob/0.2.12/SmbusPIIX4.p).

Sending an effect to fans requires the Gigabyte B850M EAGLE WIFI6E ICE and one confirmation. Lighting never changes fan speeds.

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
