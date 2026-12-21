use super::*;
use std::sync::{Arc, Mutex};

struct Fixture {
    dir: tempfile::TempDir,
    now: Arc<Mutex<Timestamp>>,
}
impl Fixture {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            now: Arc::new(Mutex::new("2026-03-02T12:00:00Z".parse().unwrap())),
        }
    }
    fn set(&self, t: &str) {
        *self.now.lock().unwrap() = t.parse().unwrap();
    }
    fn open(&self) -> Result<Engine, String> {
        let time = self.now.clone();
        Engine::load(
            self.dir.path(),
            TimeZone::get("America/New_York").unwrap(),
            Box::new(move || *time.lock().unwrap()),
        )
    }
}

#[test]
fn timer_queue_and_snooze_survive_restart() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_timer(20, "later")?;
    e.add_timer(10, "first")?;
    assert_eq!(e.next_wait(), Some(Duration::from_secs(10)));
    f.set("2026-03-02T12:00:25Z");
    assert_eq!(e.next_wait(), Some(Duration::ZERO));
    drop(e);
    let mut e = f.open()?;
    assert!(e.ringing().unwrap().contains("first"));
    assert_eq!(e.next_wait(), None);
    e.snooze()?;
    drop(e);
    let mut e = f.open()?;
    assert!(e.ringing().unwrap().contains("later"));
    e.dismiss("")?;
    assert_eq!(e.next_wait(), Some(Duration::from_secs(540)));
    f.set("2026-03-02T12:09:25Z");
    e.tick()?;
    assert!(e.ringing().unwrap().contains("first"));
    e.dismiss("")?;
    assert!(e.rows().is_empty());
    Ok(())
}

#[test]
fn code_red_exact_one_time_rollover() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_alarm(7, 0, "wake", 0, "Get up!")?;
    assert_eq!(e.next_wait(), Some(Duration::from_secs(86400)));
    f.set("2026-03-03T12:00:00Z");
    e.tick()?;
    assert!(e.ringing().unwrap().contains("Get up!"));
    assert!(e.dismiss("get up!").is_err());
    assert!(e.snooze().is_err());
    assert!(e.remove(0).is_err());
    e.dismiss("Get up!")?;
    drop(e);
    assert!(f.open()?.rows().is_empty());
    Ok(())
}

#[test]
fn repeat_coalesces_missed_days_and_keeps_wall_time() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_alarm(8, 0, "standup", 0b101, "")?;
    assert_eq!(e.next_wait(), Some(Duration::from_secs(3600)));
    f.set("2026-03-09T14:00:00Z");
    e.tick()?;
    e.tick()?;
    assert_eq!(e.history().len(), 1);
    assert!(e.dismiss("").is_err());
    assert!(e.ringing().is_none());
    assert!(e.rows()[0].contains("2026-03-11 08:00"));
    assert_eq!(e.next_wait(), Some(Duration::from_secs(46 * 3600)));
    Ok(())
}

#[test]
fn dst_gap_and_fold() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_alarm(2, 30, "spring", 64, "")?;
    assert!(e.rows()[0].contains("2026-03-08 03:30"));
    e.remove(0)?;
    f.set("2026-11-01T05:00:00Z");
    e.add_alarm(1, 30, "fall", 64, "")?;
    assert_eq!(e.next_wait(), Some(Duration::from_secs(1800)));
    f.set("2026-11-01T05:30:00Z");
    e.tick()?;
    e.dismiss("")?;
    assert!(e.rows()[0].contains("2026-11-08 01:30"));
    Ok(())
}

#[test]
fn math_prompt_survives_restart() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_math_alarm(7, 1, "calc", 0)?;
    f.set("2026-03-02T12:01:00Z");
    e.tick()?;
    let prompt = e.ringing().unwrap();
    drop(e);
    let mut e = f.open()?;
    assert_eq!(e.ringing(), Some(prompt.clone()));
    assert!(e.dismiss("0").is_err());
    let sum: i64 = prompt
        .split_whitespace()
        .filter_map(|s| s.parse::<i64>().ok())
        .sum();
    e.dismiss(&sum.to_string())
}

#[test]
fn invalid_requests_do_not_mutate() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    assert!(e.add_timer(0, "").is_err());
    assert!(e.add_timer(u64::MAX, "").is_err());
    assert!(e.add_alarm(24, 0, "", 0, "").is_err());
    assert!(e.add_alarm(0, 60, "", 0, "").is_err());
    assert!(e.add_alarm(0, 0, "", 128, "").is_err());
    assert!(e.remove(0).is_err());
    assert!(e.rows().is_empty());
    Ok(())
}

#[test]
fn failed_save_and_second_writer_are_rejected() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    assert!(f.open().is_err());
    fs::create_dir(f.dir.path().join(FILE)).unwrap();
    assert!(e.add_timer(10, "blocked").is_err());
    assert!(e.rows().is_empty());
    Ok(())
}

#[test]
fn failed_due_save_retries_without_losing_history_or_edits() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_timer(1, "stale")?;
    e.add_alarm(8, 0, "wake", 0, "awake")?;
    e.add_timer(3601, "next")?;
    // Point writes at a regular file, leaving the last good snapshot intact.
    let dir = e.dir.clone();
    e.dir = dir.join(FILE);
    f.set("2026-03-02T13:00:00Z");
    e.tick()?;
    assert!(e.ringing().unwrap().contains("wake"));
    assert_eq!(e.next_wait(), Some(Duration::from_secs(1)));
    let rows = e.rows();
    assert!(e.add_timer(5, "blocked").is_err());
    assert!(e.remove(1).is_err());
    assert!(e.dismiss("wrong").is_err());
    e.tick()?;
    assert_eq!(e.rows(), rows);
    assert_eq!(e.history().len(), 1);
    assert!(e.persistence_warning().is_some());
    e.dir = dir;
    e.tick()?;
    assert!(e.persistence_warning().is_none());
    let saved: Store = serde_json::from_slice(&fs::read(e.dir.join(FILE)).unwrap()).unwrap();
    assert!(saved.entries[0].ringing);
    assert_eq!(saved.entries.len(), 2);
    assert_eq!(saved.history.len(), 1);
    Ok(())
}

#[test]
fn failed_dismiss_retries_even_with_empty_queue() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_timer(1, "tea")?;
    f.set("2026-03-02T12:00:01Z");
    e.tick()?;
    let dir = e.dir.clone();
    e.dir = dir.join(FILE);
    e.dismiss("")?;
    assert!(e.ringing().is_none());
    assert!(e.persistence_warning().is_some());
    assert_eq!(e.next_wait(), Some(SAVE_RETRY));
    e.dir = dir;
    e.tick()?;
    assert!(e.persistence_warning().is_none());
    assert_eq!(e.next_wait(), None);
    drop(e);
    assert!(f.open()?.rows().is_empty());
    Ok(())
}

#[test]
fn failed_snooze_supersedes_unsaved_ring_on_next_write() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_timer(1, "tea")?;
    let dir = e.dir.clone();
    e.dir = dir.join(FILE);
    f.set("2026-03-02T12:00:01Z");
    e.tick()?;
    e.snooze()?;
    assert!(e.ringing().is_none());
    assert!(e.persistence_warning().is_some());
    assert_eq!(e.next_wait(), Some(SAVE_RETRY));
    e.dir = dir;
    e.add_timer(600, "later")?;
    assert!(e.persistence_warning().is_none());
    drop(e);
    let e = f.open()?;
    assert!(e.ringing().is_none());
    assert_eq!(e.rows().len(), 2);
    assert_eq!(e.next_wait(), Some(Duration::from_secs(540)));
    Ok(())
}

#[test]
fn corrupt_data_is_not_replaced() {
    let f = Fixture::new();
    let path = f.dir.path().join(FILE);
    fs::write(&path, b"broken").unwrap();
    assert!(f.open().is_err());
    assert_eq!(fs::read(path).unwrap(), b"broken");
}

#[test]
fn stale_one_off_and_ack_survive_restart() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_alarm(7, 1, "once", 0, "secret")?;
    drop(e);
    f.set("2026-03-02T12:31:00.000000001Z");
    let mut e = f.open()?;
    assert!(e.rows().is_empty() && e.ringing().is_none());
    assert!(e.history()[0].contains("Missed | Alarm: once"));
    assert!(!e.history()[0].contains("secret"));
    assert!(e.acknowledge(1).is_err());
    e.acknowledge(0)?;
    drop(e);
    let e = f.open()?;
    assert_eq!(e.history().len(), 1);
    assert!(e.history()[0].starts_with("Acknowledged"));
    assert_eq!(e.next_wait(), None);
    Ok(())
}

#[test]
fn missed_repeat_still_rings_fresh_occurrence_at_boundary() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_alarm(8, 0, "weekly", 1, "")?;
    drop(e);
    f.set("2026-03-09T12:30:00Z");
    let mut e = f.open()?;
    assert!(e.ringing().unwrap().contains("weekly"));
    assert_eq!(e.history().len(), 1);
    e.acknowledge(0)?;
    e.dismiss("")?;
    assert!(e.rows()[0].contains("2026-03-16 08:00"));
    Ok(())
}

#[test]
fn stale_snooze_rearms_original_repeat_time() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_alarm(7, 1, "daily", 127, "")?;
    f.set("2026-03-02T12:01:00Z");
    e.tick()?;
    e.snooze()?;
    drop(e);
    f.set("2026-03-02T12:40:01Z");
    let e = f.open()?;
    assert!(e.history()[0].contains("snoozed"));
    assert!(e.rows()[0].contains("Due 2026-03-03 07:01"));
    Ok(())
}

#[test]
fn legacy_ringing_timer_expires_on_restart() -> Result<(), String> {
    let f = Fixture::new();
    fs::write(f.dir.path().join(FILE), br#"{"version":1,"entries":[{"label":"old","schedule":null,"challenge":"None","due":"2026-03-02T11:00:00Z","ringing":true,"snoozed":false}]}"#).unwrap();
    let e = f.open()?;
    assert!(e.ringing().is_none());
    assert!(e.history()[0].contains("Timer: old"));
    Ok(())
}

#[test]
fn pause_freezes_fractional_time_across_restart() -> Result<(), String> {
    let f = Fixture::new();
    let mut e = f.open()?;
    e.add_timer(10, "tea")?;
    f.set("2026-03-02T12:00:03.5Z");
    e.toggle_pause(0)?;
    assert_eq!(e.next_wait(), None);
    drop(e);
    f.set("2026-03-05T12:00:00Z");
    let mut e = f.open()?;
    assert!(e.rows()[0].contains("Paused | 00:00:07"));
    assert!(e.history().is_empty());
    e.toggle_pause(0)?;
    drop(e);
    let mut e = f.open()?;
    assert_eq!(e.next_wait(), Some(Duration::from_millis(6500)));
    f.set("2026-03-05T12:00:06.5Z");
    assert!(e.toggle_pause(0).is_err());
    e.tick()?;
    assert!(e.toggle_pause(0).is_err());
    e.snooze()?;
    assert!(e.toggle_pause(0).is_err());
    e.add_alarm(8, 0, "wake", 1, "")?;
    assert!(e.toggle_pause(1).is_err());
    assert!(e.toggle_pause(2).is_err());
    assert_eq!(e.next_wait(), Some(Duration::from_secs(540)));
    Ok(())
}
