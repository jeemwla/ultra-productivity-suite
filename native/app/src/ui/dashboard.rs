//! The hub never constructs an alarm engine or a lighting controller.
use super::*;
use std::collections::HashSet;
use ultra_sentinel::Monitor;

struct Snapshot {
    monitor: Monitor,
    readings: Vec<String>,
    alarms: Vec<String>,
    dock: String,
}
pub struct Hub {
    monitor: Monitor,
    job: Option<Receiver<Snapshot>>,
    last: Option<Instant>,
}
fn dock_summary() -> String {
    let Ok(dir) = App::Dock.data() else {
        return "Window summary unavailable".into();
    };
    let Ok(mut dock) = ultra_dock::Dock::open(&dir) else {
        return "Organizer unavailable".into();
    };
    let rows = dock.refresh();
    let groups = rows
        .iter()
        .filter_map(|s| s.split_once("    /    ").map(|p| p.0))
        .collect::<HashSet<_>>();
    format!("{} open windows\n{} groups", rows.len(), groups.len())
}
fn field<'a>(rows: &'a [String], prefix: &str) -> Option<&'a str> {
    rows.iter().find_map(|s| s.strip_prefix(prefix))
}
fn value(s: &str) -> Option<f32> {
    s.split_whitespace()
        .next()?
        .trim_end_matches('%')
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}
fn rate(s: &str) -> String {
    let Some(n) = value(s) else {
        return "Measuring".into();
    };
    if n >= 1048576. {
        format!("{:.1} MiB/s", n / 1048576.)
    } else {
        format!("{:.1} KiB/s", n / 1024.)
    }
}
/// Title, large value, detail, percent (-1 for no usage gauge).
pub fn tiles(rows: &[String]) -> [(String, String, String, i32); 6] {
    let cpu = field(rows, "CPU: ");
    let mem = field(rows, "Memory: ");
    let drive = rows
        .iter()
        .find(|s| s.starts_with("Drive C:"))
        .or_else(|| rows.iter().find(|s| s.starts_with("Drive ")))
        .and_then(|s| s.split_once(": "));
    let percent = |label: &str, s: Option<&str>, desc: &str| {
        let n = s.and_then(value);
        let v = n
            .map(|p| format!("{p:.1}%"))
            .unwrap_or_else(|| "Measuring".into());
        (
            label.to_string(),
            v,
            desc.to_string(),
            n.map_or(-1, |p| p.clamp(0., 100.) as i32),
        )
    };
    let network = field(rows, "Network: ").and_then(|s| s.trim_start_matches('↓').split_once('↑'));
    let download = network.map_or_else(|| "Measuring".into(), |p| rate(p.0));
    let upload = network.map_or_else(
        || "Waiting for sample".into(),
        |p| format!("Up   {}", rate(p.1)),
    );
    let sensor = |needle: &str, unit: &str, caption: &str, desc: &str| {
        let hottest = rows
            .iter()
            .filter_map(|s| s.rsplit_once(": "))
            .filter(|(label, s)| {
                let key = label.to_ascii_lowercase();
                s.contains(needle)
                    && ![
                        "limit",
                        "critical",
                        "resolution",
                        "threshold",
                        "maximum",
                        "minimum",
                        "warning",
                        "trip point",
                    ]
                    .iter()
                    .any(|part| key.contains(part))
            })
            .filter_map(|(k, s)| value(s).map(|v| (k, v)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match hottest {
            Some((k, v)) => (caption.into(), format!("{v:.0} {unit}"), k.to_string(), -1),
            None => (caption.into(), "Unavailable".into(), desc.into(), -1),
        }
    };
    [
        percent("CPU load", cpu, "All logical processors"),
        percent(
            "Memory",
            mem,
            mem.and_then(|m| m.split_once('('))
                .map_or("Physical RAM", |x| x.1.trim_end_matches(')')),
        ),
        percent(
            drive.map_or("Storage", |p| p.0),
            drive.map(|p| p.1),
            "Space used",
        ),
        ("Download".into(), download, upload, -1),
        sensor("°C", "°C", "Warmest sensor", "No temperature data"),
        sensor("RPM", "RPM", "Fastest fan", "No fan data"),
    ]
}
impl Hub {
    pub fn new() -> Self {
        Self {
            monitor: Monitor::new(),
            job: None,
            last: None,
        }
    }
    pub fn handle(&mut self, w: &Window, id: i32) -> Result<(), String> {
        if (101..=103).contains(&id) {
            let app = [App::Sentinel, App::Alarm, App::Dock][(id - 101) as usize];
            return launch(app);
        }
        if id == IO_DONE as i32 {
            if let Some(snapshot) = self.job.take().and_then(|r| r.try_recv().ok()) {
                self.monitor = snapshot.monitor;
                let cards = tiles(&snapshot.readings);
                w.set(
                    101,
                    &format!(
                        "PC Sentinel\nCPU   {}\nMemory   {}\n{}",
                        cards[0].1, cards[1].1, cards[1].2
                    ),
                );
                w.set(
                    102,
                    &format!("Code Red Alarm\n{}", snapshot.alarms.join("\n")),
                );
                w.set(103, &format!("Ultra Dock\n{}", snapshot.dock));
            }
            return Ok(());
        }
        if id != TICK as i32 {
            return Ok(());
        }
        if w.minimized() {
            w.timer(None);
            return Ok(());
        }
        if self.job.is_none()
            && self
                .last
                .is_none_or(|now| now.elapsed() >= Duration::from_secs(3))
        {
            let (tx, rx) = mpsc::channel();
            let target = w.h as isize;
            let mut monitor = std::mem::take(&mut self.monitor);
            std::thread::Builder::new()
                .name("Status snapshot".into())
                .spawn(move || {
                    let snapshot = Snapshot {
                        readings: monitor.sample(),
                        alarms: crate::status::alarms(),
                        dock: dock_summary(),
                        monitor,
                    };
                    if tx.send(snapshot).is_ok() {
                        unsafe {
                            PostMessageW(target as HWND, IO_DONE, 0, 0);
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
            self.job = Some(rx);
            self.last = Some(Instant::now());
        }
        w.timer(Some(Duration::from_secs(if self.monitor.on_battery() {
            6
        } else {
            3
        })));
        Ok(())
    }
}
#[test]
fn live_values_not_invented() {
    let input = [
        "Memory: 75.0% used (12 / 16 GiB)",
        "Network: ↓ 2048 B/s  ↑ 512 B/s",
        "CPU: 4.3%",
        "Drive C: 39.4% used",
        "CPU core: 44 °C",
        "Fan #2: 903 RPM",
    ]
    .map(str::to_owned);
    let v = tiles(&input);
    assert_eq!(v[0].1, "4.3%");
    assert_eq!(v[1].2, "12 / 16 GiB");
    assert_eq!(v[3].1, "2.0 KiB/s");
    assert_eq!(v[5].1, "903 RPM");
    assert_eq!(tiles(&[])[4].1, "Unavailable");
    assert_eq!(
        tiles(&["Critical Temperature: 93 °C".into(), "Core: 44 °C".into()])[4].1,
        "44 °C"
    );
}
