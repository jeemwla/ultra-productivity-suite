//! Caller-driven Windows monitoring with background process and sensor refreshes.
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

#[cfg(windows)]
mod processes;

#[derive(Default)]
struct Counters {
    rx: u64,
    tx: u64,
    at: Option<Instant>,
}

/// Stateful sampler. The caller chooses the sampling interval.
pub struct Monitor {
    counters: Counters,
    cpu: Option<(u64, u64, u64)>,
    helper: Cache<()>,
    #[cfg(windows)]
    processes: Cache<processes::History>,
}
impl Default for Monitor {
    fn default() -> Self {
        Self::new()
    }
}
impl Monitor {
    pub fn new() -> Self {
        Self {
            counters: Counters::default(),
            cpu: None,
            helper: Cache::default(),
            #[cfg(windows)]
            processes: Cache::default(),
        }
    }

    /// Returns formatted rows suitable for a native UI list. Unsupported metrics are omitted.
    pub fn sample(&mut self) -> Vec<String> {
        let mut rows = Vec::new();
        #[cfg(windows)]
        windows::sample(&mut rows, &mut self.counters, &mut self.cpu);
        #[cfg(not(windows))]
        rows.push("Monitoring is available on Windows only".into());
        #[cfg(windows)]
        rows.extend(self.helper.poll(Duration::from_secs(5), |_| {
            helper::fetch().unwrap_or_default()
        }));
        rows
    }

    /// Poll the background helper cache without a synchronous system sample on animation frames.
    pub fn fan_rows(&mut self) -> Vec<String> {
        #[cfg(windows)]
        return self.helper.poll(Duration::from_secs(2), |_| {
            helper::fetch().unwrap_or_default()
        });
        #[cfg(not(windows))]
        Vec::new()
    }

    /// Top eight by working set. Poll on UI ticks; empty while warming up or stale.
    /// CPU is a share of machine time, unavailable until two matching snapshots.
    pub fn sample_processes(&mut self) -> Vec<String> {
        #[cfg(windows)]
        return self
            .processes
            .poll(Duration::from_secs(2), processes::sample);
        #[cfg(not(windows))]
        Vec::new()
    }

    /// True only when Windows reports battery operation; false if unavailable.
    pub fn on_battery(&self) -> bool {
        #[cfg(windows)]
        {
            windows::on_battery()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

#[derive(Default)]
struct Cache<T> {
    started: Option<Instant>,
    values: Vec<String>,
    sampled: Option<Instant>,
    state: T,
    pending: Option<Receiver<(T, Vec<String>)>>,
}

impl<T: Default + Send + 'static> Cache<T> {
    fn collect_ready(&mut self, now: Instant) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((state, rows)) => {
                    self.state = state;
                    self.values = rows;
                    // Age from launch, not receipt: a delayed result may already be stale.
                    self.sampled = self.started;
                    self.pending = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.values.clear();
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        // Allow a 10s gaming tick plus jitter without extending the sensor deadline.
        const MAX_ROW_AGE: Duration = Duration::from_secs(15);
        if self
            .sampled
            .is_some_and(|t| now.duration_since(t) >= MAX_ROW_AGE)
        {
            self.values.clear();
            // Process deltas use cumulative ticks and identity, not row freshness.
            self.sampled = None;
        }
    }

    fn poll(&mut self, interval: Duration, fetch: fn(&mut T) -> Vec<String>) -> Vec<String> {
        self.collect_ready(Instant::now());
        if self.pending.is_none() && self.started.is_none_or(|t| t.elapsed() >= interval) {
            self.started = Some(Instant::now());
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let mut state = std::mem::take(&mut self.state);
            let _ = std::thread::Builder::new().spawn(move || {
                let rows = fetch(&mut state);
                let _ = tx.send((state, rows));
            });
        }
        self.values.clone()
    }
}

/// Parse only temperature and fan readings from the helper's documented LHM-compatible tree.
fn parse_sensor_tree(document: &str) -> Vec<String> {
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        let Some(obj) = v.as_object() else {
            return;
        };
        let typ = obj.get("Type").and_then(|x| x.as_str()).unwrap_or("");
        if typ == "Temperature" || typ == "Fan" {
            let label = obj.get("Text").and_then(|x| x.as_str()).unwrap_or("Sensor");
            let value = obj.get("Value").and_then(|x| x.as_str()).unwrap_or("");
            if !value.is_empty() && value != "-" && value.len() <= 64 {
                out.push(format!(
                    "{}: {}",
                    label.chars().take(100).collect::<String>(),
                    value
                ));
            }
        }
        if let Some(children) = obj.get("Children").and_then(|x| x.as_array()) {
            for child in children {
                walk(child, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(document) {
        walk(&v, &mut out);
    }
    out
}

#[cfg(windows)]
mod helper {
    use super::*;
    use std::{
        io::{Read, Write},
        net::{SocketAddr, TcpStream},
        time::Duration,
    };
    fn get(port: u16, path: &str) -> Option<String> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(75)).ok()?;
        stream
            .set_read_timeout(Some(Duration::from_millis(125)))
            .ok()?;
        stream
            .set_write_timeout(Some(Duration::from_millis(125)))
            .ok()?;
        write!(
            stream,
            "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
            path, port
        )
        .ok()?;
        let mut bytes = Vec::new();
        stream.take(2 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
        let split = bytes.windows(4).position(|x| x == b"\r\n\r\n")?;
        let head = std::str::from_utf8(&bytes[..split]).ok()?;
        if !head.starts_with("HTTP/1.1 200 ") && !head.starts_with("HTTP/1.0 200 ") {
            return None;
        }
        String::from_utf8(bytes[split + 4..].to_vec()).ok()
    }
    pub fn fetch() -> Option<Vec<String>> {
        let edition = if std::env::var("ULTRASUITE_EDITION")
            .map(|v| v.eq_ignore_ascii_case("dev"))
            .unwrap_or(false)
        {
            "Dev"
        } else {
            "Public"
        };
        let port = if edition == "Dev" { 18095 } else { 8095 };
        let health = serde_json::from_str::<serde_json::Value>(&get(port, "/health")?).ok()?;
        if health.get("helper")?.as_str()? != "UltraSuiteSensorHelper"
            || health.get("edition")?.as_str()? != edition
            || !health.get("read_only")?.as_bool()?
        {
            return None;
        }
        let data = get(port, "/data.json")?;
        let readings = parse_sensor_tree(&data);
        if readings.is_empty() {
            None
        } else {
            Some(readings)
        }
    }
}

fn rate(current: u64, previous: u64, seconds: f64) -> Option<f64> {
    if seconds <= 0.0 || !seconds.is_finite() {
        return None;
    }
    // Counters occasionally wrap or reset; those intervals are reported as zero rather than huge rates.
    Some(if current >= previous {
        (current - previous) as f64 / seconds
    } else {
        0.0
    })
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{mem::zeroed, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::{ERROR_SUCCESS, FILETIME},
        NetworkManagement::IpHelper::{
            FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_ROW2,
            MIB_IF_TABLE2,
        },
        System::{
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::GetSystemTimes,
        },
    };

    pub fn on_battery() -> bool {
        unsafe {
            let mut s: SYSTEM_POWER_STATUS = zeroed();
            GetSystemPowerStatus(&mut s);
            s.ACLineStatus == 0
        }
    }
    fn physical_totals(rows: &[MIB_IF_ROW2]) -> (u64, u64) {
        // HardwareInterface is bit 0. Virtual Ethernet can have the same Type as a NIC.
        const HARDWARE_INTERFACE: u8 = 1;
        let mut rx = 0u64;
        let mut tx = 0u64;
        for row in rows {
            if row.InterfaceAndOperStatusFlags._bitfield & HARDWARE_INTERFACE == 0
                || matches!(row.Type, IF_TYPE_SOFTWARE_LOOPBACK | IF_TYPE_TUNNEL)
            {
                continue;
            }
            rx = rx.saturating_add(row.InOctets);
            tx = tx.saturating_add(row.OutOctets);
        }
        (rx, tx)
    }

    #[test]
    fn only_physical_interfaces_contribute_octets() {
        let row = |kind, flags, bytes| {
            let mut r = MIB_IF_ROW2 {
                Type: kind,
                InOctets: bytes,
                OutOctets: bytes * 2,
                ..Default::default()
            };
            r.InterfaceAndOperStatusFlags._bitfield = flags;
            r
        };
        let rows = [
            row(6, 1, 30), // Ethernet
            row(6, 4, 30), // virtual Ethernet
            row(IF_TYPE_SOFTWARE_LOOPBACK, 1, 50),
            row(IF_TYPE_TUNNEL, 1, 30),
            row(71, 5, 10), // Wi-Fi
        ];
        assert_eq!(physical_totals(&rows), (40, 80));
        assert_eq!(physical_totals(&rows[1..4]), (0, 0));
    }

    fn network() -> Option<(u64, u64)> {
        unsafe {
            let mut table: *mut MIB_IF_TABLE2 = null_mut();
            if GetIfTable2(&mut table) != ERROR_SUCCESS || table.is_null() {
                return None;
            }
            // GetIfTable2 allocates NumEntries contiguous rows until FreeMibTable.
            // Derive the pointer from the allocation, not a borrow of the [1] placeholder.
            let first = std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>();
            let rows = std::slice::from_raw_parts(first, (*table).NumEntries as usize);
            let totals = physical_totals(rows);
            FreeMibTable(table.cast());
            Some(totals)
        }
    }
    pub fn sample(rows: &mut Vec<String>, c: &mut Counters, cpu: &mut Option<(u64, u64, u64)>) {
        unsafe {
            let mut m: MEMORYSTATUSEX = zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 {
                rows.push(format!(
                    "Memory: {:.1}% used ({:.1} / {:.1} GiB)",
                    m.dwMemoryLoad,
                    (m.ullTotalPhys - m.ullAvailPhys) as f64 / 1073741824.0,
                    m.ullTotalPhys as f64 / 1073741824.0
                ));
            }
            let mut idle: FILETIME = zeroed();
            let mut kernel: FILETIME = zeroed();
            let mut user: FILETIME = zeroed();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                let ticks =
                    |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
                let cur = (ticks(idle), ticks(kernel), ticks(user));
                if let Some((pi, pk, pu)) = *cpu {
                    let total = cur
                        .1
                        .saturating_sub(pk)
                        .saturating_add(cur.2.saturating_sub(pu));
                    let busy = total.saturating_sub(cur.0.saturating_sub(pi));
                    if total > 0 {
                        rows.push(format!("CPU: {:.1}%", busy as f64 * 100.0 / total as f64));
                    }
                }
                *cpu = Some(cur);
            }
            let mut drives = windows_sys::Win32::Storage::FileSystem::GetLogicalDrives();
            for n in 0..26 {
                if drives & 1 != 0 {
                    let root: Vec<u16> = format!("{}:\\", (b'A' + n) as char)
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let mut avail = 0u64;
                    let mut total = 0u64;
                    let mut free = 0u64;
                    // Never query network shares or wake removable media on a refresh.
                    if windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) == 3
                        && windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                            root.as_ptr(),
                            &mut avail,
                            &mut total,
                            &mut free,
                        ) != 0
                        && total > 0
                    {
                        rows.push(format!(
                            "Drive {}: {:.1}% used",
                            (b'A' + n) as char,
                            total.saturating_sub(free) as f64 * 100.0 / total as f64
                        ));
                    }
                }
                drives >>= 1;
            }
        }
        if let Some((rx, tx)) = network() {
            let now = Instant::now();
            if let Some(at) = c.at {
                let secs = now.duration_since(at).as_secs_f64();
                if let (Some(down), Some(up)) = (rate(rx, c.rx, secs), rate(tx, c.tx, secs)) {
                    rows.push(format!("Network: ↓ {:.0} B/s  ↑ {:.0} B/s", down, up));
                }
            }
            c.rx = rx;
            c.tx = tx;
            c.at = Some(now);
        }
        rows.push(format!(
            "Power: {}",
            if on_battery() {
                "battery"
            } else {
                "AC / unavailable"
            }
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_throttles_and_expires_even_during_refresh() {
        let interval = Duration::from_secs(5);
        let now = Instant::now();
        let mut cache = Cache::<()> {
            started: Some(now),
            sampled: Some(now),
            values: vec!["fresh".into()],
            ..Default::default()
        };
        assert_eq!(cache.poll(interval, |_| vec![]), ["fresh"]);
        assert!(cache.pending.is_none());
        let (tx, rx) = mpsc::channel();
        cache.pending = Some(rx);
        cache.started = Some(now - interval * 4);
        cache.sampled = cache.started;
        assert!(cache.poll(interval, |_| vec![]).is_empty());
        tx.send(((), vec!["late".into()])).unwrap();
        assert!(cache.poll(interval, |_| vec![]).is_empty());
    }
    #[test]
    fn rates_are_bytes_per_second() {
        assert_eq!(rate(1600, 1000, 2.0), Some(300.0));
    }
    #[test]
    fn reset_or_wrap_is_not_a_spike() {
        assert_eq!(rate(3, u64::MAX - 1, 1.0), Some(0.0));
    }
    #[test]
    fn invalid_elapsed_time_is_missing() {
        assert_eq!(rate(3, 1, 0.0), None);
        assert_eq!(rate(3, 1, f64::NAN), None);
    }
    #[test]
    fn parses_helper_temperature_and_fan_fixture() {
        let fixture = r#"{"Text":"Sensor","Children":[{"Text":"CPU","Children":[{"Text":"Temperatures","Children":[{"Text":"CPU Package","Type":"Temperature","Value":"54.2 °C"}]},{"Text":"Fans","Children":[{"Text":"CPU Fan","Type":"Fan","Value":"820 RPM"}]}]}]}"#;
        assert_eq!(
            parse_sensor_tree(fixture),
            vec!["CPU Package: 54.2 °C", "CPU Fan: 820 RPM"]
        );
    }
    #[test]
    fn ignores_missing_invalid_and_unrelated_helper_readings() {
        let fixture = r#"{"Children":[{"Text":"Empty","Type":"Temperature","Value":"-"},{"Text":"Bogus","Type":"Fan","Value":""},{"Text":"Load","Type":"Load","Value":"80.0 %"}]}"#;
        assert!(parse_sensor_tree(fixture).is_empty());
        assert!(parse_sensor_tree("not json").is_empty());
    }
    #[test]
    fn missing_platform_sensors_are_safe() {
        #[cfg(not(windows))]
        {
            assert!(!Monitor::new().on_battery());
            assert!(Monitor::new().sample()[0].contains("Windows only"));
        }
    }
}
