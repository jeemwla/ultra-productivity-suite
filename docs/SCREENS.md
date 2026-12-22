# What each app looks like

[Downloads](../README.md#download-for-windows-x64) · [PC Sentinel](#pc-sentinel) · [Code Red Alarm](#code-red-alarm) · [Ultra Dock](#ultra-dock-settings)

Standalone apps open directly to their own windows. Standalone Dock opens its settings. Only the bundle opens the hub. Appearance controls include themes and motion preferences.

## Ultra Suite hub

See your next alarm or check a sensor reading without opening each app. Choose PC Sentinel, Code Red Alarm or Ultra Dock in the sidebar to open it. Each card shows the app's status. The version is at the bottom of the sidebar. When a new version is available, choose Update now from the banner.

## PC Sentinel

A sidebar (a compact bar on narrow windows) lists the pages, each with a one-line description:

| Page | Shows |
|---|---|
| Overview | Health, live tiles and quick controls |
| Performance | CPU, graphics and memory over the last 2 minutes |
| Cooling | Available fan speeds, curve previews, saved profiles and a separate calibration test |
| Power | System power, power plans, display refresh rates and a power supply check |
| Hardware | Every display, graphics card, memory module, drive and network adapter |
| Storage | Drive health, wear and space |
| Network | Connection quality, latency and speed tests |
| Speed test | Ping, download and upload in about 25 seconds |
| Sensors | Every sensor, organized by part |
| Battery | Charge, health and power use (shown when a battery is found, or by choice) |
| System | This PC, sensor source, alerts and updates |
| Lighting | Preview fan effects or set a steady color on [supported hardware](../pc_sentinel/README.md) |
| Settings / Extras | Choose pages and optional features for this PC ([details](SETTINGS.md)) |

Readings a source can't provide are shown as unavailable, never as zero.

## Code Red Alarm

The header reads "Alarms and timers that ring on your speaker", with connection and speaker status chips and an
Alarm / Timer switch.

Use **New alarm** to choose a time, date or repeat days. Wake-up math and the Code Red phrase challenge are optional. You must type the phrase exactly. Pasting is blocked.

**Rings for** controls how long the sound lasts after an alarm or timer goes off. The hint shows when the chime becomes urgent and how long it stays at full strength. The ringing screen shows the current sound level. [See the timing examples](../code_red_alarm/README.md#gradual-wake-in-372).

The **Sound** card lets you select a speaker, play a gentle test sound or enable browser audio. The optional volume lock changes Windows speaker volume separately from the alarm's own progression. If the speaker helper stops responding, the card explains how to restart it.

The Timer tab has a New timer form (up to 24 hours, a name, how long it rings and optional Code Red) and the list of
running and paused timers with pause, resume and reset.

## Ultra Dock settings

The Dock settings window has four sections:

- Layout: by default, folder previews sit alongside Windows buttons. Each preview holds up to six apps. Choose how many apps stay outside the folders, or turn on **Native folder buttons** to let Windows combine a whole category instead. Native mode hides the strip's app limit and window list controls without erasing your choices. Single apps keep their Windows buttons.
- Open apps: each running app with its folder, or a normal taskbar button. Apps pinned in Windows stay as they are.
  Edit turns the list into a grid for making folders.
- Categories: folder order and the words that sort apps into them; unmatched apps go to Other.
- Always keep on the taskbar, and Advanced: open the settings file in Notepad, or reset categories, order and the
  keep list to the shipped defaults.

[Create a folder or change your layout](../ultra_dock/README.md#make-your-first-folder)
