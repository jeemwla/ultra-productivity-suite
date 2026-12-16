use super::*;
use ultra_alarm::Engine;
use ultra_dock::Dock;
use ultra_sentinel::Monitor;

type Result<T = ()> = std::result::Result<T, String>;
enum Job {
    Found(Result<Vec<Device>>),
    Sent(Result),
}
pub(super) enum Page {
    Suite,
    Sentinel(Box<Dashboard>),
    Alarm {
        engine: Box<Engine>,
        ringing: Option<String>,
        started: Option<Instant>,
        history: bool,
    },
    Dock(Box<Dock>),
}
pub(super) struct Dashboard {
    monitor: Monitor,
    warmup: u8,
    devices: Vec<Device>,
    job: Option<Receiver<Job>>,
}
impl Page {
    pub(super) fn build(app: App, w: &Window) -> Result<Self> {
        let page = match app {
            App::Suite => {
                w.label(
                    4,
                    "Choose a tool. Your work stays in place when you switch tabs.",
                    [22, 59, 675, 32],
                );
                for (i, (name, detail, hint)) in [
                    (
                        "PC Sentinel",
                        "Check system load and memory usage.",
                        "Monitoring pauses when you leave this tab.",
                    ),
                    (
                        "Code Red Alarm",
                        "Schedule a reminder or start a countdown.",
                        "Alarms stay active while the suite is open.",
                    ),
                    (
                        "Ultra Dock",
                        "Find open windows and group them by app.",
                        "Double-click a row to switch windows.",
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 109 + i as i32 * 102;
                    w.tool_icon(80 + i as i32, 2 + i, 22, y + 6);
                    w.button(NAV + 1 + i as i32, name, [81, y, 160, 57]);
                    w.label(50 + i as i32, detail, [261, y + 3, 432, 25]);
                    w.label(60 + i as i32, hint, [261, y + 30, 432, 27]);
                    w.control(
                        70 + i as i32,
                        "STATIC",
                        "",
                        SS_ETCHEDHORZ as u32,
                        [22, y + 79, 676, 2],
                    );
                }
                w.label(
                    5,
                    "Minimize to keep alarms running. This preview cannot wake a sleeping PC.",
                    [22, 422, 675, 48],
                );
                w.label(STATUS,"Separate preview data. Keep 3.7 for existing alarms, sensors and taskbar integration.",[22,487,675,62]);
                Self::Suite
            }
            App::Sentinel => {
                w.check(PROCESSES, "Top processes", [22, 59, 158, 30]);
                w.label(4, "Monitoring pauses when hidden.", [190, 62, 300, 28]);
                w.check(CHECK, "Gaming mode (10 s)", [493, 59, 205, 30]);
                w.list(LIST, [22, 97, 676, 156]);
                w.label(5,"RAM lighting    /    Optional: start a local OpenRGB SDK server in Direct mode.",[22,268,675,27]);
                w.list(MODULES, [22, 300, 676, 76]);
                w.button(PRIMARY, "Find RGB memory", [22, 389, 184, 38]);
                w.label(6, "Hex color", [229, 398, 81, 25]);
                w.edit(INPUT, "39A8FF", [312, 392, 115, 32]);
                w.set(INPUT, "39A8FF");
                w.button(SECONDARY, "Apply to selected module", [447, 389, 250, 38]);
                w.label(STATUS,"No RGB connection until you choose Find. Only compatible DRAM controllers appear.",[22,443,675,60]);
                Self::Sentinel(Box::new(Dashboard {
                    monitor: Monitor::new(),
                    warmup: 0,
                    devices: Vec::new(),
                    job: None,
                }))
            }
            App::Alarm => {
                let engine = Engine::open(&app.data()?)?;
                w.label(4,"Keep this app running. This alpha does not wake a sleeping PC. Use a backup alarm.",[22,58,675,42]);
                w.edit(INPUT, "Alarm or timer name", [22, 102, 247, 34]);
                w.edit(TIME, "HH:MM or seconds", [280, 102, 173, 34]);
                w.button(PRIMARY, "Set alarm", [465, 99, 103, 39]);
                w.button(SECONDARY, "Start timer", [578, 99, 120, 39]);
                w.label(5, "Repeat", [22, 155, 68, 25]);
                for (i, name) in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
                    .iter()
                    .enumerate()
                {
                    w.check(DAYS + i as i32, name, [99 + i as i32 * 85, 151, 79, 28]);
                }
                w.edit(
                    PHRASE,
                    "Optional dismissal phrase for alarms (not a password)",
                    [22, 192, 486, 34],
                );
                w.check(MATH, "Use math instead", [528, 194, 169, 30]);
                w.list(LIST, [22, 239, 676, 101]);
                w.label(PROMPT, "", [22, 353, 676, 54]);
                w.edit(RESPONSE, "Answer or phrase", [22, 413, 271, 34]);
                w.button(THIRD, "Dismiss", [303, 411, 96, 38]);
                w.button(FOURTH, "Snooze 9 min", [407, 411, 138, 38]);
                w.button(FIFTH, "Remove row", [553, 411, 145, 38]);
                w.button(PAUSE, "Pause / resume timer", [22, 462, 210, 36]);
                w.button(HISTORY, "Missed reminders", [244, 462, 203, 36]);
                w.button(ACK, "Mark selected as seen", [459, 462, 239, 36]);
                w.label(STATUS,"Alarm: local 24-hour time. Timer: seconds (1 to 86400). Only alarms use repeat days and challenges.",[22,508,675,51]);
                Self::Alarm {
                    engine: Box::new(engine),
                    history: false,
                    ringing: None,
                    started: None,
                }
            }
            App::Dock => {
                let mut dock = Dock::open(&app.data()?)?;
                w.label(
                    4,
                    "Double-click a window to switch. Assign a group to organize that app.",
                    [22, 62, 675, 35],
                );
                w.list(LIST, [22, 98, 676, 260]);
                w.button(PRIMARY, "Switch", [22, 375, 107, 39]);
                w.edit(INPUT, "Group (blank resets)", [139, 377, 235, 35]);
                w.button(SECONDARY, "Assign group", [385, 375, 157, 39]);
                w.button(THIRD, "Refresh", [554, 375, 144, 39]);
                w.label(
                    STATUS,
                    "Native taskbar buttons stay available. This alpha groups windows here only.",
                    [22, 433, 675, 60],
                );
                if let Err(e) = dock.install_notifications(w.h as isize, WINDOWS_CHANGED) {
                    w.status(&format!("Use Refresh for changes. {e}"));
                }
                w.rows(LIST, dock.refresh(), false);
                Self::Dock(Box::new(dock))
            }
        };
        Ok(page)
    }
    pub(super) fn can_close(&self, w: &Window) -> bool {
        match self {
            Self::Alarm{engine,..} if !engine.rows().is_empty()=>w.confirm("Closing stops all alarm delivery. Minimize instead to keep alarms running. Close anyway?"),
            Self::Sentinel(d) if d.job.is_some()=>{w.status("Wait for the current lighting operation to finish.");false},
            _=>true
        }
    }
    pub(super) fn handle(&mut self, w: &Window, id: i32) -> Result {
        match self {
            Self::Suite => Ok(()),
            Self::Sentinel(d) => d.handle(w, id),
            Self::Dock(dock) => {
                match id {
                    PRIMARY | LIST => return dock.activate(w.selected(LIST)?),
                    SECONDARY => {
                        dock.assign(w.selected(LIST)?, w.get(INPUT).trim())?;
                        w.status("Group saved locally.")
                    }
                    THIRD => (),
                    _ if id == WINDOWS_CHANGED as i32 => {
                        w.timer(Some(Duration::from_millis(180)));
                        return Ok(());
                    }
                    _ if id == TICK as i32 => {
                        w.timer(None);
                        if w.minimized() {
                            return Ok(());
                        }
                    }
                    _ => return Ok(()),
                }
                let (rows, index) = dock.refresh_preserving(w.selected(LIST).ok());
                w.rows(LIST, rows, false);
                if let Some(index) = index {
                    unsafe {
                        SendMessageW(w.child(LIST), LB_SETCURSEL, index, 0);
                    }
                }
                Ok(())
            }
            Self::Alarm {
                engine,
                ringing,
                started,
                history,
            } => {
                let label = w.get(INPUT);
                match id {
                    PRIMARY => {
                        let (h, m) = clock(&w.get(TIME))?;
                        let mask = (0..7).fold(0u8, |a, i| a | ((w.checked(DAYS + i) as u8) << i));
                        if w.checked(MATH) {
                            engine.add_math_alarm(h, m, &label, mask)?
                        } else {
                            engine.add_alarm(h, m, &label, mask, &w.get(PHRASE))?
                        }
                        w.status("Alarm saved. Minimize to keep it running.");
                    }
                    SECONDARY => {
                        let seconds = w
                            .get(TIME)
                            .trim()
                            .parse::<u64>()
                            .ok()
                            .filter(|s| (1..=86400).contains(s))
                            .ok_or("Enter a timer length of 1 to 86400 seconds.")?;
                        engine.add_timer(seconds, &label)?;
                        w.status("Timer started. Keep the PC awake.");
                    }
                    THIRD => {
                        engine.dismiss(&w.get(RESPONSE))?;
                        w.set(RESPONSE, "");
                        w.status("Dismissed.");
                        sound::stop();
                        *ringing = None;
                    }
                    FOURTH => {
                        engine.snooze()?;
                        w.set(RESPONSE, "");
                        w.status("Snoozed for 9 minutes.");
                        sound::stop();
                        *ringing = None;
                    }
                    FIFTH => {
                        if *history {
                            return Err("Return to scheduled reminders first.".into());
                        }
                        engine.remove(w.selected(LIST)?)?;
                        w.status("Removed.");
                    }
                    PAUSE if !*history => {
                        engine.toggle_pause(w.selected(LIST)?)?;
                        w.status("Timer updated.");
                    }
                    HISTORY => {
                        *history = !*history;
                    }
                    ACK if *history => {
                        engine.acknowledge(w.selected(LIST)?)?;
                        w.status("Marked as seen.");
                    }
                    _ if id == TICK as i32 => (),
                    _ => return Ok(()),
                }
                if let Err(e) = engine.tick() {
                    w.timer(Some(Duration::from_secs(2)));
                    return Err(e);
                }
                let next = engine.ringing();
                if next != *ringing {
                    sound::stop();
                    *started = None;
                    if next.is_some() {
                        w.front();
                        if !sound::play() {
                            w.status("Audio playback failed. Check Windows output.");
                        }
                        *started = Some(Instant::now());
                    }
                    *ringing = next;
                }
                w.set(
                    PROMPT,
                    ringing.as_deref().unwrap_or(
                        "Next alarms and timers appear above. Times follow the local clock.",
                    ),
                );
                if ringing.is_some() || id == PRIMARY || id == SECONDARY {
                    *history = false;
                }
                w.set(
                    HISTORY,
                    if *history {
                        "Back to schedule"
                    } else {
                        "Missed reminders"
                    },
                );
                unsafe {
                    EnableWindow(w.child(PAUSE), i32::from(!*history));
                    EnableWindow(w.child(FIFTH), i32::from(!*history));
                    EnableWindow(w.child(ACK), i32::from(*history));
                    EnableWindow(w.child(THIRD), i32::from(ringing.is_some()));
                    EnableWindow(w.child(FOURTH), i32::from(ringing.is_some()));
                }
                let rows = if *history {
                    engine.history()
                } else {
                    engine.rows()
                };
                if *history && rows.is_empty() {
                    w.status("No missed reminders.");
                }
                w.rows(LIST, rows, id == PAUSE || id == ACK);
                let mut wait = engine.next_wait();
                if let Some(at) = *started {
                    let remaining = Duration::from_secs(60).saturating_sub(at.elapsed());
                    if remaining.is_zero() {
                        sound::stop();
                        *started = None;
                        w.status("Sound timed out. Dismiss or snooze the alarm.");
                    } else {
                        wait = Some(remaining.min(wait.unwrap_or(remaining)))
                    }
                }
                w.timer(wait);
                Ok(())
            }
        }
    }
}
impl Dashboard {
    fn handle(&mut self, w: &Window, id: i32) -> Result {
        if id == TICK as i32 || id == CHECK || id == PROCESSES {
            if w.minimized() || unsafe { IsWindowVisible(w.h) == 0 } {
                w.timer(None);
                return Ok(());
            }
            {
                let rows = if w.checked(PROCESSES) {
                    self.monitor.sample_processes()
                } else {
                    self.monitor.sample()
                };
                if id == PROCESSES {
                    self.warmup = 0;
                }
                if w.checked(PROCESSES) && rows.is_empty() {
                    // Sampling runs off-thread. Recheck the cache, not the OS, a few
                    // times before falling back to the normal battery-aware cadence.
                    if self.warmup < 5 {
                        self.warmup += 1;
                        w.rows(
                            LIST,
                            vec!["Reading process memory and CPU...".into()],
                            false,
                        );
                        w.timer(Some(Duration::from_millis(140)));
                        return Ok(());
                    }
                    w.rows(
                        LIST,
                        vec!["Process readings unavailable. Retrying...".into()],
                        false,
                    );
                } else {
                    self.warmup = 0;
                    w.rows(LIST, rows, id != PROCESSES);
                }
            }
            w.timer(cadence(
                w.checked(CHECK),
                self.monitor.on_battery(),
                w.minimized(),
            ));
        } else if id == IO_DONE as i32 {
            for i in [PRIMARY, SECONDARY] {
                unsafe {
                    EnableWindow(w.child(i), 1);
                }
            }
            let Some(rx) = self.job.take() else {
                return Ok(());
            };
            match rx.try_recv().map_err(|e| e.to_string())? {
                Job::Found(result) => {
                    self.devices = result.map_err(|e| format!("OpenRGB unavailable: {e}"))?;
                    w.rows(
                        MODULES,
                        self.devices.iter().map(|d| d.name.clone()).collect(),
                        false,
                    );
                    w.status(if self.devices.is_empty(){"No compatible memory found. Set supported RAM to Direct mode in OpenRGB."}else{"Select one module and choose a color. Do not rescan in OpenRGB during a change."});
                }
                Job::Sent(result) => {
                    result?;
                    w.status("Color request sent. Check the module visually; the server does not confirm application.");
                }
            }
        } else if (id == PRIMARY || id == SECONDARY) && self.job.is_none() {
            let request = if id == PRIMARY {
                self.devices.clear();
                w.rows(MODULES, vec![], false);
                None
            } else {
                let device = self
                    .devices
                    .get(w.selected(MODULES)?)
                    .ok_or("Find and select memory first.")?
                    .clone();
                let color = rgb(&w.get(INPUT))?;
                if !w.confirm(&format!(
                    "Send #{:02X}{:02X}{:02X} to {} through OpenRGB?",
                    color[0], color[1], color[2], device.name
                )) {
                    return Ok(());
                }
                Some((device, color))
            };
            let (tx, rx) = mpsc::channel();
            let hwnd = w.h as isize;
            std::thread::Builder::new()
                .name("OpenRGB request".into())
                .spawn(move || {
                    let result = match request {
                        None => Job::Found(ultra_lighting::discover()),
                        Some((d, c)) => Job::Sent(ultra_lighting::set_color(&d, c)),
                    };
                    let _ = tx.send(result);
                    unsafe {
                        PostMessageW(hwnd as HWND, IO_DONE, 0, 0);
                    }
                })
                .map_err(|e| e.to_string())?;
            self.job = Some(rx);
            for i in [PRIMARY, SECONDARY] {
                unsafe {
                    EnableWindow(w.child(i), 0);
                }
            }
            w.status("Contacting OpenRGB on this PC...");
        }
        Ok(())
    }
}
