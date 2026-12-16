use std::{
    collections::HashMap,
    mem::size_of_val,
    os::windows::io::{FromRawHandle, OwnedHandle},
};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        ProcessStatus::{K32EnumProcesses, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::{
            GetProcessTimes, GetSystemTimes, OpenProcess, QueryFullProcessImageNameW,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
};

#[derive(Default)]
pub(super) struct History {
    total: Option<u64>,
    ticks: HashMap<(u32, u64), u64>, // PID and creation time
}

struct Reading {
    pid: u32,
    created: u64,
    ticks: u64,
    bytes: usize,
    name: String,
}

fn ticks(f: FILETIME) -> u64 {
    (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
}

fn basename(path: &[u16]) -> String {
    let leaf = path
        .rsplit(|c| matches!(*c, 47 | 92))
        .next()
        .unwrap_or_default();
    String::from_utf16_lossy(leaf)
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect()
}

fn read(pid: u32, path: &mut [u16]) -> Option<Reading> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        // One handle pins the identity across all queries, including the image name.
        let _owned = OwnedHandle::from_raw_handle(h);
        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        let size = size_of_val(&mem) as u32;
        let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        let mut len = path.len() as u32;
        if K32GetProcessMemoryInfo(h, &mut mem, size) == 0
            || QueryFullProcessImageNameW(h, 0, path.as_mut_ptr(), &mut len) == 0
            || GetProcessTimes(h, &mut created, &mut exit, &mut kernel, &mut user) == 0
        {
            return None;
        }
        Some(Reading {
            pid,
            created: ticks(created),
            ticks: ticks(kernel) + ticks(user),
            bytes: mem.WorkingSetSize,
            name: basename(&path[..len as usize]),
        })
    }
}

pub(super) fn sample(history: &mut History) -> Vec<String> {
    let mut ids = vec![0u32; 1024];
    loop {
        let cap = size_of_val(ids.as_slice()) as u32;
        let mut used = 0;
        if unsafe { K32EnumProcesses(ids.as_mut_ptr(), cap, &mut used) } == 0 {
            *history = History::default();
            return Vec::new();
        }
        if used < cap {
            ids.truncate(used as usize / size_of::<u32>());
            break;
        }
        ids.resize(ids.len() * 2, 0);
    }
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // Kernel time includes idle, so kernel + user is full system capacity.
    let total = (unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0)
        .then(|| ticks(kernel) + ticks(user));
    let mut path = vec![0; 32768];
    let readings = ids
        .into_iter()
        .filter_map(|pid| read(pid, &mut path))
        .collect();
    summarize(history, total, readings)
}

fn summarize(history: &mut History, total: Option<u64>, mut readings: Vec<Reading>) -> Vec<String> {
    let elapsed = total
        .zip(history.total)
        .and_then(|(now, old)| now.checked_sub(old))
        .filter(|&d| d > 0);
    history.total = total;
    // Keep baselines even for processes outside the displayed top, but drop exited ones.
    let previous = std::mem::take(&mut history.ticks);
    history
        .ticks
        .extend(readings.iter().map(|r| ((r.pid, r.created), r.ticks)));
    readings.sort_unstable_by_key(|r| (std::cmp::Reverse(r.bytes), r.pid));
    readings
        .into_iter()
        .take(8)
        .map(|r| {
            let delta = previous
                .get(&(r.pid, r.created))
                .and_then(|old| r.ticks.checked_sub(*old));
            let cpu = match delta.zip(elapsed) {
                Some((busy, all)) => format!("{:.1}%", busy.min(all) as f64 * 100.0 / all as f64),
                None => "--".into(),
            };
            format!(
                "{} (PID {})  CPU {}  {:.1} MiB",
                r.name,
                r.pid,
                cpu,
                r.bytes as f64 / 1048576.0
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(pid: u32, created: u64, ticks: u64) -> Reading {
        Reading {
            pid,
            created,
            ticks,
            bytes: pid as usize * 1048576,
            name: "app.exe".into(),
        }
    }

    #[test]
    fn gaming_tick_accepts_rows_and_expiry_preserves_cpu_baseline() {
        use crate::{mpsc, Cache, Duration, Instant};
        let start = Instant::now();
        let (tx, rx) = mpsc::channel();
        let mut cache = Cache::<History> {
            started: Some(start),
            pending: Some(rx),
            ..Default::default()
        };
        let mut history = History::default();
        let rows = summarize(&mut history, Some(100), vec![reading(7, 1, 10)]);
        tx.send((history, rows)).unwrap();
        cache.collect_ready(start + Duration::from_secs(10));
        assert!(cache.values[0].contains("CPU --"));
        cache.collect_ready(start + Duration::from_secs(15));
        assert!(cache.values.is_empty());
        let rows = summarize(&mut cache.state, Some(300), vec![reading(7, 1, 60)]);
        assert!(rows[0].contains("CPU 25.0%"));
    }

    #[test]
    fn cpu_requires_matching_identity_and_valid_interval() {
        let mut h = History::default();
        let mut row = |total, birth, ticks| {
            summarize(&mut h, Some(total), vec![reading(7, birth, ticks)]).remove(0)
        };
        assert!(row(100, 1, 10).contains("CPU --"));
        assert!(row(300, 1, 60).contains("CPU 25.0%"));
        assert!(row(400, 2, 70).contains("CPU --"));
        assert!(row(500, 2, 10).contains("CPU --"));
        assert!(row(500, 2, 20).contains("CPU --"));
        summarize(&mut h, Some(600), vec![]);
        assert!(h.ticks.is_empty());
    }

    #[test]
    fn bounded_memory_order_and_private_paths() {
        assert_eq!(
            basename(
                &r"C:\Users\private\app.exe"
                    .encode_utf16()
                    .collect::<Vec<_>>()
            ),
            "app.exe"
        );
        let mut h = History::default();
        let rows = summarize(
            &mut h,
            Some(100),
            (1..=10).map(|id| reading(id, 1, 1)).collect(),
        );
        assert_eq!(rows.len(), 8);
        assert!(rows[0].ends_with("10.0 MiB"));
        assert!(rows[7].ends_with("3.0 MiB"));
        assert_eq!(h.ticks.len(), 10);
    }

    #[test]
    fn native_counters_for_this_process() {
        let r = read(std::process::id(), &mut vec![0; 32768]).unwrap();
        assert!(r.bytes > 0 && r.created > 0 && !r.name.is_empty());
        assert!(!r.name.contains(['/', '\\']));
    }
}
