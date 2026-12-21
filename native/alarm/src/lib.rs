//! Passive alarm scheduler. Call `tick` on resume, clock changes and after
//! `next_wait`; refresh UI and re-arm the wait after every mutation. No worker,
//! sound or system wake registration. Times use the system zone at open.

use jiff::{civil::Time, tz::TimeZone, Timestamp};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

const FILE: &str = "ultra-alarm-v4.json";
const SAVE_RETRY: Duration = Duration::from_secs(5);
const GRACE: Duration = Duration::from_secs(30 * 60);
const HISTORY_LIMIT: usize = 100;
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Serialize, Deserialize)]
struct Schedule {
    time: Time,
    mask: u8,
}

impl Schedule {
    // Jiff's compatible resolution shifts gaps forward and picks the first
    // occurrence in a fold. Never add 24 hours to find the next local day.
    fn next(&self, after: Timestamp, zone: &TimeZone) -> Result<Timestamp, String> {
        let mut day = zone.to_datetime(after).date();
        for _ in 0..=7 {
            let bit = 1 << day.weekday().to_monday_zero_offset();
            if self.mask == 0 || self.mask & bit != 0 {
                let due = zone.to_timestamp(day.to_datetime(self.time)).map_err(err)?;
                if due > after {
                    return Ok(due);
                }
            }
            day = day.tomorrow().map_err(err)?;
        }
        Err("No upcoming day in repeat mask".into())
    }
}

#[derive(Clone, Serialize, Deserialize)]
enum Challenge {
    None,
    Phrase(String),
    Math,
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    label: String,
    schedule: Option<Schedule>,
    challenge: Challenge,
    due: Timestamp,
    ringing: bool,
    snoozed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paused: Option<Duration>,
}
impl Entry {
    fn math(&self) -> (i64, i64) {
        let seed = self.due.as_second().div_euclid(60);
        (
            11 + seed.rem_euclid(79),
            11 + seed.div_euclid(79).rem_euclid(79),
        )
    }
    fn title(&self) -> String {
        let kind = if self.schedule.is_some() {
            "Alarm"
        } else {
            "Timer"
        };
        if self.label.is_empty() {
            kind.into()
        } else {
            format!("{kind}: {}", self.label)
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Missed {
    title: String,
    due: Timestamp,
    acknowledged: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Store {
    version: u8,
    entries: Vec<Entry>,
    #[serde(default)]
    history: Vec<Missed>,
}

/// One writer per directory. Phrase prompts are stored as plain text.
pub struct Engine {
    dir: PathBuf,
    store: Store,
    persistence_warning: Option<String>,
    zone: TimeZone,
    clock: Box<dyn Fn() -> Timestamp + Send + Sync>,
    _lock: File,
}

impl Engine {
    /// Load v4 data only. Recheck persisted rings for staleness on restart.
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::load(
            path,
            TimeZone::try_system().map_err(err)?,
            Box::new(Timestamp::now),
        )
    }

    fn load(
        path: &Path,
        zone: TimeZone,
        clock: Box<dyn Fn() -> Timestamp + Send + Sync>,
    ) -> Result<Self, String> {
        fs::create_dir_all(path).map_err(err)?;
        let dir = path.canonicalize().map_err(err)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("ultra-alarm-v4.lock"))
            .map_err(err)?;
        lock.try_lock()
            .map_err(|e| format!("Cannot lock alarm directory: {e}"))?;
        let store: Store = match fs::read(dir.join(FILE)) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(err)?,
            Err(e) if e.kind() == ErrorKind::NotFound => Store {
                version: 1,
                entries: vec![],
                history: vec![],
            },
            Err(e) => return Err(err(e)),
        };
        if store.version != 1
            || store.entries.iter().any(|e| {
                e.schedule.as_ref().is_some_and(|s| s.mask > 127)
                    || e.paused.is_some_and(|d| {
                        d.is_zero() || e.schedule.is_some() || e.ringing || e.snoozed
                    })
            })
        {
            return Err("Unsupported or invalid v4 alarm data".into());
        }
        let mut engine = Self {
            dir,
            store,
            persistence_warning: None,
            zone,
            clock,
            _lock: lock,
        };
        engine.advance(true)?;
        Ok(engine)
    }

    // Publish in memory only after the same-directory atomic replacement.
    fn commit(&mut self, entries: Vec<Entry>) -> Result<(), String> {
        self.save(Store {
            version: 1,
            entries,
            history: self.store.history.clone(),
        })
    }

    fn save(&mut self, store: Store) -> Result<(), String> {
        self.persist(&store)?;
        self.store = store;
        self.persistence_warning = None;
        Ok(())
    }

    fn persist(&self, store: &Store) -> Result<(), String> {
        let mut temp = tempfile::NamedTempFile::new_in(&self.dir).map_err(err)?;
        serde_json::to_writer(&mut temp, store).map_err(err)?;
        temp.as_file().sync_all().map_err(err)?;
        temp.persist(self.dir.join(FILE)).map_err(err)?;
        Ok(())
    }

    // Playback transitions take effect even on failure. Retry the latest live
    // store, never a queued snapshot that could undo a dismissal or snooze.
    fn flush_live(&mut self) {
        self.persistence_warning = self
            .persist(&self.store)
            .err()
            .map(|e| format!("Alarm changes are not saved yet. Retrying: {e}"));
    }

    /// Changes are in memory only until a tick or another write succeeds.
    pub fn persistence_warning(&self) -> Option<&str> {
        self.persistence_warning.as_deref()
    }

    fn push(
        &mut self,
        label: &str,
        schedule: Option<Schedule>,
        challenge: Challenge,
        due: Timestamp,
    ) -> Result<(), String> {
        let mut entries = self.store.entries.clone();
        entries.push(Entry {
            label: label.trim().into(),
            schedule,
            challenge,
            due,
            ringing: false,
            snoozed: false,
            paused: None,
        });
        self.commit(entries)
    }

    /// Timers use absolute deadlines so sleep and time with the app closed count.
    pub fn add_timer(&mut self, seconds: u64, label: &str) -> Result<(), String> {
        if seconds == 0 {
            return Err("Timer must be positive".into());
        }
        let due = (self.clock)()
            .checked_add(Duration::from_secs(seconds))
            .map_err(err)?;
        self.push(label, None, Challenge::None, due)
    }

    /// Mask zero: next strictly future local occurrence, once. Otherwise bits
    /// 0..6 select Monday..Sunday. Nonempty phrases require exact dismissal.
    pub fn add_alarm(
        &mut self,
        hour: u32,
        minute: u32,
        label: &str,
        repeat_mask: u8,
        phrase: &str,
    ) -> Result<(), String> {
        let challenge = if phrase.is_empty() {
            Challenge::None
        } else {
            if phrase.trim().is_empty() || phrase.contains(['\r', '\n']) {
                return Err("Enter a single-line phrase".into());
            }
            Challenge::Phrase(phrase.into())
        };
        self.schedule(hour, minute, label, repeat_mask, challenge)
    }

    /// Same mask as `add_alarm`, with an addition prompt instead of a phrase.
    pub fn add_math_alarm(
        &mut self,
        hour: u32,
        minute: u32,
        label: &str,
        repeat_mask: u8,
    ) -> Result<(), String> {
        self.schedule(hour, minute, label, repeat_mask, Challenge::Math)
    }

    fn schedule(
        &mut self,
        hour: u32,
        minute: u32,
        label: &str,
        mask: u8,
        challenge: Challenge,
    ) -> Result<(), String> {
        if hour > 23 || minute > 59 || mask > 127 {
            return Err("Invalid time or weekday mask".into());
        }
        let schedule = Schedule {
            time: Time::new(hour as i8, minute as i8, 0, 0).map_err(err)?,
            mask,
        };
        let due = schedule.next((self.clock)(), &self.zone)?;
        self.push(label, Some(schedule), challenge, due)
    }

    /// Pause a running timer or restore its remaining duration, even after restart.
    pub fn toggle_pause(&mut self, index: usize) -> Result<(), String> {
        let mut entries = self.store.entries.clone();
        let e = entries.get_mut(index).ok_or("Invalid timer index")?;
        if e.schedule.is_some() || e.ringing || e.snoozed {
            return Err("Only unsnoozed, non-ringing timers can be paused".into());
        }
        let now = (self.clock)();
        if let Some(left) = e.paused.take() {
            e.due = now.checked_add(left).map_err(err)?;
        } else if e.due > now {
            e.paused = Some(Duration::try_from(e.due.duration_since(now)).map_err(err)?);
        } else {
            return Err("Timer has already expired".into());
        }
        self.commit(entries)
    }

    /// Never silence an already presented challenge during a live session.
    pub fn tick(&mut self) -> Result<(), String> {
        self.advance(false)
    }

    fn advance(&mut self, restarting: bool) -> Result<(), String> {
        let now = (self.clock)();
        let stale = |e: &Entry| {
            Duration::try_from(now.duration_since(e.due)).is_ok_and(|late| late > GRACE)
        };
        let pending = |e: &Entry| {
            e.paused.is_none() && e.due <= now && (!e.ringing || restarting && stale(e))
        };
        if !self.store.entries.iter().any(pending) {
            if self.persistence_warning.is_some() {
                self.flush_live();
            }
            return Ok(());
        }
        let mut store = self.store.clone();
        for mut e in std::mem::take(&mut store.entries) {
            if pending(&e) {
                if stale(&e) {
                    store.history.push(Missed {
                        title: if e.snoozed {
                            format!("{} (snoozed)", e.title())
                        } else {
                            e.title()
                        },
                        due: e.due,
                        acknowledged: false,
                    });
                    let Some(schedule) = e.schedule.as_ref().filter(|s| s.mask != 0) else {
                        continue;
                    };
                    // Coalesce old days, but don't skip a fresh occurrence at the
                    // inclusive grace boundary. Schedule::next is strictly after.
                    let after = now
                        .checked_sub(GRACE + Duration::from_nanos(1))
                        .map_err(err)?;
                    e.due = schedule.next(after, &self.zone)?;
                    e.snoozed = false;
                }
                e.ringing = e.due <= now;
            }
            store.entries.push(e);
        }
        store.history.sort_by_key(|m| m.due);
        store
            .history
            .drain(..store.history.len().saturating_sub(HISTORY_LIMIT));
        self.store = store;
        self.flush_live();
        Ok(())
    }

    /// Up to 100 missed deadlines, newest first. Never includes challenge text.
    pub fn history(&self) -> Vec<String> {
        self.store
            .history
            .iter()
            .rev()
            .map(|m| {
                let state = if m.acknowledged {
                    "Acknowledged"
                } else {
                    "Missed"
                };
                format!(
                    "{state} | {} | {}",
                    m.title,
                    self.zone.to_datetime(m.due).strftime("%Y-%m-%d %H:%M:%S")
                )
            })
            .collect()
    }

    /// Zero-based index into the latest `history()`, not `rows()`.
    pub fn acknowledge(&mut self, index: usize) -> Result<(), String> {
        let mut store = self.store.clone();
        let m = store
            .history
            .iter_mut()
            .rev()
            .nth(index)
            .ok_or("Invalid history index")?;
        m.acknowledged = true;
        self.save(store)
    }

    /// Delay until another tick is needed. Already ringing entries do not spin.
    pub fn next_wait(&self) -> Option<Duration> {
        let now = (self.clock)();
        self.store
            .entries
            .iter()
            .filter(|e| !e.ringing && e.paused.is_none())
            .map(|e| Duration::try_from(e.due.duration_since(now)).unwrap_or_default())
            .chain(self.persistence_warning.as_ref().map(|_| SAVE_RETRY))
            .min()
    }

    fn active(&self) -> Option<usize> {
        self.store
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.ringing)
            .min_by_key(|(_, e)| e.due)
            .map(|(i, _)| i)
    }

    /// Oldest deadline first, insertion order for ties.
    pub fn ringing(&self) -> Option<String> {
        let e = &self.store.entries[self.active()?];
        let prompt = match &e.challenge {
            Challenge::None => "Dismiss or snooze for 9 minutes".into(),
            Challenge::Phrase(p) => format!("Code Red — type exactly: {p}"),
            Challenge::Math => {
                let (a, b) = e.math();
                format!("Solve: {a} + {b} = ?")
            }
        };
        Some(format!("{} — {prompt}", e.title()))
    }

    pub fn snooze(&mut self) -> Result<(), String> {
        let i = self.active().ok_or("Nothing ringing")?;
        let mut entries = self.store.entries.clone();
        let e = &mut entries[i];
        if matches!(e.challenge, Challenge::Phrase(_)) {
            return Err("Code Red cannot be snoozed".into());
        }
        e.due = (self.clock)()
            .checked_add(Duration::from_secs(540))
            .map_err(err)?;
        e.ringing = false;
        e.snoozed = true;
        self.store.entries = entries;
        self.flush_live();
        Ok(())
    }

    pub fn dismiss(&mut self, input: &str) -> Result<(), String> {
        let i = self.active().ok_or("Nothing ringing")?;
        let mut entries = self.store.entries.clone();
        let e = &mut entries[i];
        match &e.challenge {
            Challenge::Phrase(p) if p != input => return Err("Phrase does not match".into()),
            Challenge::Math => {
                let (a, b) = e.math();
                if input.trim() != (a + b).to_string() {
                    return Err("Incorrect answer".into());
                }
            }
            _ => (),
        }
        if let Some(s) = e.schedule.as_ref().filter(|s| s.mask != 0) {
            e.due = s.next((self.clock)().max(e.due), &self.zone)?;
            e.ringing = false;
            e.snoozed = false;
        } else {
            entries.remove(i);
        }
        self.store.entries = entries;
        self.flush_live();
        Ok(())
    }

    /// Zero-based index into `rows`. Dismiss ringing entries first.
    pub fn remove(&mut self, index: usize) -> Result<(), String> {
        let e = self.store.entries.get(index).ok_or("Invalid alarm index")?;
        if e.ringing {
            return Err("Dismiss the ringing entry first".into());
        }
        let mut entries = self.store.entries.clone();
        entries.remove(index);
        self.commit(entries)
    }

    pub fn rows(&self) -> Vec<String> {
        self.store
            .entries
            .iter()
            .map(|e| {
                let mut row = e.title();
                if let Some(left) = e.paused {
                    let secs = left.as_secs() + u64::from(left.subsec_nanos() != 0);
                    return format!(
                        "{row} | Paused | {:02}:{:02}:{:02} remaining",
                        secs / 3600,
                        secs / 60 % 60,
                        secs % 60
                    );
                }
                if let Some(s) = &e.schedule {
                    let days = if s.mask == 0 {
                        "once".into()
                    } else {
                        DAYS.iter()
                            .enumerate()
                            .filter_map(|(i, d)| (s.mask & (1 << i) != 0).then_some(*d))
                            .collect::<Vec<_>>()
                            .join(" ")
                    };
                    row.push_str(&format!(" | {} {days}", s.time.strftime("%H:%M")));
                }
                row.push_str(match e.challenge {
                    Challenge::Phrase(_) => " | Code Red",
                    Challenge::Math => " | Math",
                    Challenge::None => "",
                });
                let state = if e.ringing {
                    "Ringing"
                } else if e.snoozed {
                    "Snoozed until"
                } else {
                    "Due"
                };
                format!(
                    "{row} | {state} {}",
                    self.zone.to_datetime(e.due).strftime("%Y-%m-%d %H:%M:%S")
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
