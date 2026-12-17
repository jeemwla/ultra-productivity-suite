# PC Sentinel

When your PC slows down, see what changed before you start closing apps. PC Sentinel puts busy processes, temperatures, fan speeds and network performance in one window.

[Download PC Sentinel 3.7.2 for Windows x64](https://github.com/jeemwla/ultra-productivity-suite/releases/download/apps-v3.7.2/PCSentinel-Setup-3.7.2-x64.exe) · [Installation help](../docs/INSTALL.md) · [Compare all apps](../README.md#download-for-windows-x64)

## Find the cause of a slowdown

1. Open Overview while the problem is happening. Check which apps are using the most processor time, graphics power or memory. A background app can be busy even when its window is closed.
2. Open Performance to look back over the last two minutes. Hover over a spike, check individual CPU threads and compare graphics and memory use. One thread can be busy even when the overall CPU number looks low.
3. Check Cooling and Sensors. Compare fan speeds and temperatures, rename fans by location and filter the readings to the parts you care about. A missing reading means the PC hasn't reported it, not that the value is zero.

Basic monitoring works with Windows alone. Choose Set up sensors for additional readings. Windows may ask for administrator permission to install the sensor service and PawnIO driver. You don't need a separate monitoring app. What you can see depends on your hardware.

## Is it your PC or the connection?

Network shows how much data is moving and how quickly different destinations respond. If a call lags when someone uploads a file, run Speed test. In about 25 seconds, it checks ping, download and upload speeds and grades how much extra delay appears when the connection is busy. Compare results in your history before and after switching networks.

## Keep an eye on your hardware

| When you want to… | Where to look |
| --- | --- |
| Find out why a drive is filling up | Storage shows free space and, where supported, temperature, wear, hours of use and data written. |
| See how long your laptop might last unplugged | Battery shows charge, estimated time remaining, charging rate, wear and health history. Some laptops also report cycle counts and let you adjust brightness. |
| Switch from quiet work to a high-refresh display | Power lets you change Windows power modes and plans, then pick a supported refresh rate for each monitor. |
| Check power supply headroom | Search the [offline power supply catalog](../docs/PSU_CATALOG.md) or enter your model and wattage. Power estimates are not measurements at the wall. |
| Catch readings that stay high | Set alert thresholds in System. A reading must stay above its limit for five seconds. Repeat alerts wait five minutes. |
| Ask someone for help | System shows device details, the source of your readings and available updates. Export a report and review it for personal information before sharing. |

## Plan your cooling

In Cooling, add or drag points on the graph to preview how fast a fan should run at different temperatures. Save named profiles such as Quiet evenings and Gaming, then load them to compare. Loading a profile changes the preview, not your fan speeds. PC Sentinel does not continuously control fans.

Calibrate fans is a separate test. On supported hardware it briefly runs the selected fan at full speed to measure its maximum RPM. Only confirm if you know which fan you selected and are ready for the noise.

## Match your lighting

Choose a solid color, adjust brightness or turn supported lights off directly in Lighting. You don't need OpenRGB or SignalRGB.

Choose a device under **Lighting** to see its controls. The fan preview also works without a connected controller. Try **Ripple** and click a ring to shift the pattern. Lighting does not change fan speeds.

Choose **Lighting > Fans**. Select **All connections** to link the headers, or choose one to adjust its LED count. Each linked header gets the full pattern even when LED counts differ. **Solid** and animated effects share one editor. Previewing does not change the lights. **Start on fans** asks before sending frames. Stop holds the last frame. The on-screen preview can refresh faster than physical hardware.

| Hardware | What you can do |
| --- | --- |
| Gigabyte B850M EAGLE WIFI6E ICE | Set the three ARGB fan headers together, or change a strip connected to the separate LED_C header. Set the number of LEDs in each chain before applying a color. |
| Skyloong GK68HE Pro | Send a single color to the keyboard when it's already in Direct mode. The app can't switch modes or confirm the visible color. |
| Memory modules | The stable app shows detected sticks but does not control their LEDs. Detection does not imply a module has lights. |

For two Corsair Vengeance RGB DDR5 sticks from the `CMH32GX5M2E6000C36` kit, see [PC Sentinel 4 Alpha](../native/README.md#lighting-in-pc-sentinel-4-alpha). Its **Apply to both DIMMs** action is separate from the Windows Dynamic Lighting device list. It requires compatible controllers and the signed PawnIO components.

The last color sent is a record of your selection, not a reading from the lights.

[Customize your pages](../docs/SETTINGS.md) · [Troubleshoot missing readings](../docs/TROUBLESHOOTING.md#sentinel-shows-few-temperatures-or-fans) · [Install the full suite instead](../README.md#download-for-windows-x64)
