//! Worker-only snapshots. Never open the native engine or surface server text.
use serde_json::Value;
use std::{
    fs::File,
    io::{ErrorKind, Read, Write},
    net::TcpStream,
    path::PathBuf,
    time::{Duration, Instant},
};

const LIMIT: usize = 512 * 1024;
const ERROR: &str = "error";
const UNKNOWN: &str = "unknown";
type Snapshot = Result<Value, &'static str>;

pub fn alarms() -> Vec<String> {
    let mut lines = vec![
        line("Alarms", get("/api/alarms"), alarm_summary),
        line("Timers", get("/api/timers"), timer_summary),
    ];
    if let Some(data) = local() {
        if !matches!(&data,Ok(v) if v["entries"].as_array().is_some_and(Vec::is_empty)) {
            lines.push(line("Preview reminders", data, local_summary));
        }
    }
    lines
}

fn line(name: &str, data: Snapshot, summarize: fn(&Value) -> Option<String>) -> String {
    let text = match data {
        Ok(value) => summarize(&value).unwrap_or_else(|| UNKNOWN.into()),
        Err(reason) => reason.into(),
    };
    format!("{name}: {text}")
}

fn get(path: &str) -> Snapshot {
    let deadline = Instant::now() + Duration::from_millis(400);
    let remaining = || deadline.checked_duration_since(Instant::now()).ok_or(ERROR);
    let mut socket =
        TcpStream::connect_timeout(&([127, 0, 0, 1], 8081).into(), Duration::from_millis(150))
            .map_err(|_| "offline")?;
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8081\r\nConnection: close\r\n\r\n");
    let mut pending = request.as_bytes();
    while !pending.is_empty() {
        socket
            .set_write_timeout(Some(remaining()?))
            .map_err(|_| ERROR)?;
        let n = socket.write(pending).map_err(|_| ERROR)?;
        if n == 0 {
            return Err(ERROR);
        }
        pending = &pending[n..];
    }
    let mut bytes = Vec::new();
    let mut chunk = [0; 8192];
    loop {
        socket
            .set_read_timeout(Some(remaining()?))
            .map_err(|_| ERROR)?;
        let n = socket.read(&mut chunk).map_err(|_| ERROR)?;
        if n == 0 {
            return response(&bytes);
        }
        if bytes.len() + n > LIMIT {
            return Err(ERROR);
        }
        bytes.extend_from_slice(&chunk[..n]);
    }
}

// FastAPI's JSON responses have a Content-Length. Reject redirects, partial
// bodies and unsupported framing rather than guessing at an empty snapshot.
fn response(bytes: &[u8]) -> Snapshot {
    let text = std::str::from_utf8(bytes).map_err(|_| ERROR)?;
    let (head, body) = text.split_once("\r\n\r\n").ok_or(ERROR)?;
    let mut headers = head.lines();
    let status = headers.next().ok_or(ERROR)?;
    if !status.starts_with("HTTP/1.") || status.split_whitespace().nth(1) != Some("200") {
        return Err(ERROR);
    }
    let mut length = None;
    for header in headers {
        let (key, value) = header.split_once(':').ok_or(ERROR)?;
        if key.eq_ignore_ascii_case("transfer-encoding") {
            return Err(ERROR);
        }
        if key.eq_ignore_ascii_case("content-length") {
            if length.is_some() {
                return Err(ERROR);
            }
            length = Some(value.trim().parse::<usize>().map_err(|_| ERROR)?);
        }
    }
    if length != Some(body.len()) {
        return Err(ERROR);
    }
    serde_json::from_str(body).map_err(|_| ERROR)
}

// Python local datetime.isoformat(): compare date first, display only HH:MM.
fn minute(value: &Value) -> Option<&str> {
    let time = value.as_str()?.get(..16)?;
    let b = time.as_bytes();
    for (i, expected) in b"0000-00-00T00:00".iter().enumerate() {
        if *expected == b'0' {
            if !b[i].is_ascii_digit() {
                return None;
            }
        } else if b[i] != *expected {
            return None;
        }
    }
    if &time[11..13] > "23" || &time[14..] > "59" {
        return None;
    }
    Some(time)
}

fn alarm_summary(data: &Value) -> Option<String> {
    let mut enabled = 0;
    let mut snoozed = 0;
    let mut times = Vec::new();
    let mut missing = false;
    for row in data["alarms"].as_array()? {
        let on = row["enabled"].as_bool()?;
        enabled += usize::from(on);
        // One-shot alarms can be disabled while still snoozed.
        let snooze = !row["snoozed_until"].is_null();
        if snooze {
            minute(&row["snoozed_until"])?;
            snoozed += 1;
        }
        if on || snooze {
            match minute(&row["next_ring_local"]) {
                Some(time) => times.push(time),
                None => missing = true,
            }
        }
    }
    times.sort_unstable();
    let mut text = format!("{enabled} enabled");
    if !times.is_empty() {
        let next = times.iter().take(2).map(|t| &t[11..]).collect::<Vec<_>>();
        text.push_str(&format!(", next {}", next.join(", ")));
    }
    if missing {
        text.push_str(", time unknown");
    }
    if snoozed > 0 {
        text.push_str(&format!(", {snoozed} snoozed"));
    }
    Some(text)
}

fn timer_summary(data: &Value) -> Option<String> {
    let mut active = Vec::new();
    let mut paused = Vec::new();
    for row in data["timers"].as_array()? {
        if row["state"].as_str() == Some("finished") {
            continue;
        }
        let seconds = row["remaining_sec"].as_f64()?;
        if !(0.0..=u32::MAX as f64).contains(&seconds) {
            return None;
        }
        let group = match row["state"].as_str()? {
            "running" => &mut active,
            "paused" => &mut paused,
            _ => return None,
        };
        group.push(seconds.ceil() as u32);
    }
    let mut text = format!("{} active", active.len());
    if !paused.is_empty() {
        text.push_str(&format!(", {} paused", paused.len()));
    }
    if let Some(&s) = active.iter().min().or_else(|| paused.iter().min()) {
        text.push_str(&format!(
            ", {}:{:02}:{:02} left",
            s / 3600,
            s / 60 % 60,
            s % 60
        ));
    }
    Some(text)
}

fn local() -> Option<Snapshot> {
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    if !root.is_absolute() {
        return Some(Err(UNKNOWN));
    }
    let path = root.join(r"UltraSuite4Alpha\alarm\ultra-alarm-v4.json");
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(_) => return Some(Err(ERROR)),
    };
    let mut bytes = Vec::new();
    if file.take(LIMIT as u64 + 1).read_to_end(&mut bytes).is_err() || bytes.len() > LIMIT {
        return Some(Err(ERROR));
    }
    Some(serde_json::from_slice(&bytes).map_err(|_| ERROR))
}

fn local_summary(data: &Value) -> Option<String> {
    if data["version"].as_u64()? != 1 {
        return None;
    }
    let entries = data["entries"].as_array()?;
    let (mut ringing, mut paused, mut snoozed) = (0, 0, 0);
    for entry in entries {
        ringing += usize::from(entry["ringing"].as_bool()?);
        snoozed += usize::from(entry["snoozed"].as_bool()?);
        if !entry["paused"].is_null() {
            entry["paused"]["secs"].as_u64()?;
            paused += 1;
        }
    }
    let mut text = format!("{} saved", entries.len());
    for (count, state) in [
        (ringing, "ringing"),
        (snoozed, "snoozed"),
        (paused, "paused"),
    ] {
        if count > 0 {
            text.push_str(&format!(", {count} {state}"));
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn local_order_and_disabled_snooze() {
        let data = json!({"alarms":[
            {"enabled":true,"next_ring_local":"2026-12-17T05:10:00","label":"private"},
            {"enabled":false,"next_ring_local":"2026-12-16T23:01:00","snoozed_until":"2026-12-16T23:01:00"},
            {"enabled":false,"next_ring_local":null},
            {"enabled":true,"next_ring_local":"2026-12-18T01:00:00"}
        ]});
        assert_eq!(
            alarm_summary(&data).unwrap(),
            "2 enabled, next 23:01, 05:10, 1 snoozed"
        );
    }

    #[test]
    fn soonest_running_timer_rounds_up() {
        let data = json!({"timers":[
            {"state":"finished","remaining_sec":0},
            {"state":"paused","remaining_sec":1},
            {"state":"running","remaining_sec":600,"label":"private"},
            {"state":"running","remaining_sec":61.1}
        ]});
        assert_eq!(
            timer_summary(&data).unwrap(),
            "2 active, 1 paused, 0:01:02 left"
        );
    }

    #[test]
    fn saved_states_only() {
        let data = json!({"version":1,"entries":[
            {"ringing":false,"snoozed":true,"challenge":{"Phrase":"private"}},
            {"ringing":false,"snoozed":false,"paused":{"secs":10,"nanos":0}}
        ]});
        assert_eq!(
            local_summary(&data).unwrap(),
            "2 saved, 1 snoozed, 1 paused"
        );
        assert!(local_summary(&json!({"version":2,"entries":[]})).is_none());
    }

    #[test]
    fn failures_are_not_empty_snapshots() {
        let show = |data| line("T", data, timer_summary);
        assert_eq!(show(Err("offline")), "T: offline");
        assert_eq!(show(Ok(json!({}))), "T: unknown");
        assert_eq!(
            show(response(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n{}")),
            "T: error"
        );
        let empty = b"HTTP/1.1 200 OK\r\nContent-Length: 13\r\n\r\n{\"timers\":[]}";
        assert_eq!(show(response(empty)), "T: 0 active");
    }
}
