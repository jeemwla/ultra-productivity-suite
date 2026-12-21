# ultra-sentinel

Synchronous native Windows monitoring library; the caller controls `Monitor::sample()` frequency. `sample()` returns formatted rows, and `on_battery()` reports whether Windows indicates battery power.

## Optional PC Sentinel sensor helper

**Top processes** lists up to eight processes by working-set memory, with PID and CPU share. CPU needs two matching readings. A changed process creation time starts a new sample instead of inheriting another process's counters. No executable paths are displayed. Minimize the window to pause sampling.

On Windows, `sample()` also returns cached temperature and fan readings from the existing PC Sentinel 3.7 Ultra Suite Sensor Helper when it responds. The client makes GET requests only to IPv4 loopback (`127.0.0.1`) at the helper's documented Public port 8095 or Dev port 18095, selected by `ULTRASUITE_EDITION=Dev` (Public otherwise). It validates `/health` for `helper=UltraSuiteSensorHelper`, the matching edition, and `read_only=true` before requesting `/data.json`. It does not launch a process, use the named-pipe interface, or issue writes. Only `Temperature` and `Fan` values in the documented LHM-compatible sensor tree are displayed.

The requests run on a worker and return cached rows on later samples. The first sample never waits for the helper. Connect/read/write waits have short socket timeouts, responses are capped at 2 MiB, attempts are spaced by at least five seconds, and only one request worker runs at a time. A failed refresh clears cached helper readings. Only fixed local drives are sampled.

This is a best-effort loopback client rather than proof of service identity: a local process able to bind the expected port and correctly imitate the health response could supply readings. The client does not inspect service installation state, bypass authentication, or interact with helper setup. Temperature/fan availability depends on the helper's LibreHardwareMonitor driver and detected hardware. No worker is started unless `sample()` is called.
