use super::*;
use ultra_alarm::Engine;
use ultra_dock::Dock;
use ultra_sentinel::Monitor;

pub(super) const ALARM_MODE: i32 = 160;
pub(super) const TIMER_MODE: i32 = 161;
pub(super) const QUICK_1: i32 = 162;
pub(super) const QUICK_5: i32 = 163;
pub(super) const QUICK_10: i32 = 164;
pub(super) const QUICK_25: i32 = 165;

type Result<T = ()> = std::result::Result<T, String>;
enum Job {
    Found(Result<Vec<LampDevice>>),
    Sent(Result),
}
pub(super) enum Page {
    Suite(Box<dashboard::Hub>),
    Sentinel(Box<Dashboard>),
    Alarm {
        engine: Box<Engine>,
        ringing: Option<String>,
        started: Option<Instant>,
        history: bool,
        timer_mode: bool,
    },
    Dock(Box<Dock>),
}
pub(super) struct Dashboard {
    fans: fans::Fans,
    section: i32,
    monitor: Monitor,
    warmup: u8,
    devices: Vec<LampDevice>,
    job: Option<Receiver<Job>>,
}
impl Page {
    pub(super) fn build(app: App, w: &Window) -> Result<Self> {
        let page = match app {
            App::Suite => {
                w.control(
                    9,
                    "STATIC",
                    "Ultra Productivity Suite",
                    13,
                    [24, 24, 672, 138],
                );
                w.label(4, "LIVE OVERVIEW", [26, 188, 300, 24]);
                for (i, name) in ["PC Sentinel", "Code Red Alarm", "Ultra Dock"]
                    .iter()
                    .enumerate()
                {
                    w.button(
                        NAV + 1 + i as i32,
                        name,
                        [24, 220 + 103 * i as i32, 672, 90],
                    );
                }
                w.label(STATUS,"Select a card to open its app. This overview never runs alarms or changes settings.",[27,552,666,56]);
                Self::Suite(Box::new(dashboard::Hub::new()))
            }
            App::Sentinel => {
                for (id, title) in [
                    (SUMMARY, "Overview"),
                    (PROCESSES, "Processes"),
                    (SENSORS, "Sensors"),
                    (LIGHTS, "Lighting"),
                ] {
                    w.button(id, title, [0, 0, 0, 0]);
                }
                for i in 0..6 {
                    w.control(METRIC + i, "STATIC", "Reading", 13, [0, 0, 0, 0]);
                }
                fans::build(w);
                studio::build(w);
                w.label(4, "Monitoring pauses when hidden.", [190, 62, 300, 28]);
                w.check(CHECK, "Gaming mode (10 s)", [493, 59, 205, 30]);
                w.list(LIST, [22, 97, 676, 156]);
                w.label(5, "Windows Dynamic Lighting   /   RAM", [22, 268, 675, 27]);
                w.list(MODULES, [22, 300, 676, 76]);
                w.button(RAM_PAIR, "Live color on both sticks", [0; 4]);
                unsafe {
                    EnableWindow(
                        w.child(RAM_PAIR),
                        i32::from(
                            !cfg!(feature = "silent-test")
                                && ultra_lighting::corsair::pair_present(),
                        ),
                    );
                }
                w.button(PRIMARY, "Find devices", [22, 389, 184, 38]);
                w.label(6, "Hex color", [229, 398, 81, 25]);
                w.edit(INPUT, "00008B", [312, 392, 115, 32]);
                w.set(INPUT, "00008B");
                w.button(SECONDARY, "Apply color", [447, 389, 250, 38]);
                w.label(STATUS,"Windows Dynamic Lighting controls selected compatible devices only. Names are not type detection; confirm the exact target before applying.",[22,443,675,60]);
                Self::Sentinel(Box::new(Dashboard {
                    fans: Default::default(),
                    section: SUMMARY,
                    monitor: Monitor::new(),
                    warmup: 0,
                    devices: Vec::new(),
                    job: None,
                }))
            }
            App::Alarm => {
                let engine = Engine::open(&app.data()?)?;
                w.label(4,"Keep this app running. This alpha does not wake a sleeping PC. Use a backup alarm.",[22,58,675,42]);
                w.button(ALARM_MODE, "Alarm", [22, 102, 120, 38]);
                w.button(TIMER_MODE, "Timer", [152, 102, 120, 38]);
                w.edit(INPUT, "Alarm or timer name", [22, 102, 247, 34]);
                w.edit(TIME, "HH:MM or seconds", [280, 102, 173, 34]);
                w.button(PRIMARY, "Set alarm", [465, 99, 103, 39]);
                w.button(SECONDARY, "Start timer", [578, 99, 120, 39]);
                for (id, label) in [
                    (QUICK_1, "1 min"),
                    (QUICK_5, "5 min"),
                    (QUICK_10, "10 min"),
                    (QUICK_25, "25 min"),
                ] {
                    w.button(id, label, [22, 143, 100, 34]);
                }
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
                    timer_mode: false,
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
            Self::Suite(hub) => hub.handle(w, id),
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
                        if w.minimized() || unsafe { IsWindowVisible(w.h) == 0 } {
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
                timer_mode,
            } => {
                let label = w.get(INPUT);
                match id {
                    ALARM_MODE => *timer_mode = false,
                    TIMER_MODE => *timer_mode = true,
                    QUICK_1 | QUICK_5 | QUICK_10 | QUICK_25 => {
                        *timer_mode = true;
                        let minutes = match id {
                            QUICK_1 => 1,
                            QUICK_5 => 5,
                            QUICK_10 => 10,
                            _ => 25,
                        };
                        w.set(TIME, &(minutes * 60).to_string());
                    }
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
                    for control in [
                        ALARM_MODE,
                        TIMER_MODE,
                        QUICK_1,
                        QUICK_5,
                        QUICK_10,
                        QUICK_25,
                        5,
                        PHRASE,
                        MATH,
                        DAYS,
                        DAYS + 1,
                        DAYS + 2,
                        DAYS + 3,
                        DAYS + 4,
                        DAYS + 5,
                        DAYS + 6,
                    ] {
                        let quick = (QUICK_1..=QUICK_25).contains(&control);
                        visible(w.child(control), !quick || *timer_mode);
                    }
                    for control in [
                        5,
                        PHRASE,
                        MATH,
                        DAYS,
                        DAYS + 1,
                        DAYS + 2,
                        DAYS + 3,
                        DAYS + 4,
                        DAYS + 5,
                        DAYS + 6,
                    ] {
                        visible(w.child(control), !*timer_mode);
                    }
                    w.set(ALARM_MODE, if !*timer_mode { "● Alarm" } else { "Alarm" });
                    w.set(TIMER_MODE, if *timer_mode { "● Timer" } else { "Timer" });
                    visible(w.child(PRIMARY), !*timer_mode);
                    visible(w.child(SECONDARY), *timer_mode);
                    w.set(4,if *timer_mode {"Pick a duration or enter seconds, then start your timer."}else{"Enter a local time like 07:30. Leave repeat days blank for a one-time alarm."});
                    visible(w.child(RESPONSE), ringing.is_some());
                    visible(w.child(THIRD), ringing.is_some());
                    visible(w.child(FOURTH), ringing.is_some());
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
                if let Some(warning) = engine.persistence_warning() {
                    w.status(warning);
                }
                w.timer(wait.map(|d| d.min(Duration::from_secs(60))));
                Ok(())
            }
        }
    }
}
impl Dashboard {
    fn handle(&mut self, w: &Window, id: i32) -> Result {
        if matches!(id, SUMMARY | PROCESSES | SENSORS | LIGHTS) || id == TICK as i32 {
            if id != TICK as i32 {
                self.section = id;
            }
            let active = self.section;
            unsafe {
                style::section(w.h, active);
                for k in METRIC..METRIC + 6 {
                    visible(w.child(k), active == SUMMARY);
                }
                visible(w.child(LIST), matches!(active, PROCESSES | SENSORS));
                visible(w.child(CHECK), active != LIGHTS);
            }
            w.set(
                4,
                match active {
                    PROCESSES => "Top processes by memory  /  CPU use across all processors",
                    SENSORS => "All available readings  /  Live data from this computer",
                    LIGHTS => "Fan lighting   /   Gigabyte ARGB   ·   3 mirrored headers",
                    _ => "SYSTEM AT A GLANCE",
                },
            );
            studio::view(w, active == LIGHTS && !w.minimized());
            if active != LIGHTS || w.minimized() || studio::target() != FANS_TAB {
                self.fans.hide(w);
            }
            if active == LIGHTS {
                w.timer(None);
                if !w.minimized() && studio::target() == FANS_TAB {
                    self.fans.show(w)?;
                }
                return Ok(());
            }
            w.status(
                "Live readings pause while minimized. Gaming mode refreshes every 10 seconds.",
            );
        }
        if self.section == LIGHTS && studio::target() == RAM_TAB && (BOTH..=TWO).contains(&id) {
            studio::choose(w, id);
            w.set(INPUT, &studio::hex(studio::current()));
            w.set(
                RAM_PAIR,
                match id {
                    ONE => "Live color on Memory 1",
                    TWO => "Live color on Memory 2",
                    _ => "Live color on both sticks",
                },
            );
            return Ok(());
        }
        if self.section == LIGHTS && !w.minimized() && (WHEEL..=DETAILS).contains(&id) {
            if id == SCENE {
                unsafe {
                    InvalidateRect(w.child(SCENE), null(), 0);
                }
                return Ok(());
            }
            if matches!(id, RAM_TAB | DEVICE_TAB) {
                self.fans.hide(w);
            }
            studio::change(w, id);
            if id != WHEEL {
                studio::view(w, true);
            }
            if studio::target() == FANS_TAB && matches!(id, FANS_TAB | COLOR_A | COLOR_B | DETAILS)
            {
                self.fans.show(w)?;
            }
            return Ok(());
        }
        if id == fans::FINISHED as i32
            || (self.section == LIGHTS
                && studio::target() == FANS_TAB
                && !w.minimized()
                && matches!(id,FAN..=FAN_COUNT|PREVIEW..=REVERSE))
        {
            return self.fans.command(w, id);
        }
        if id == TICK as i32 || matches!(id, CHECK | PROCESSES | SUMMARY | SENSORS) {
            if w.minimized() || unsafe { IsWindowVisible(w.h) == 0 } {
                w.timer(None);
                return Ok(());
            }
            {
                let rows = if self.section == PROCESSES {
                    self.monitor.sample_processes()
                } else {
                    self.monitor.sample()
                };
                if self.section == SUMMARY {
                    for (i, (title, value, detail, percent)) in
                        dashboard::tiles(&rows).iter().enumerate()
                    {
                        let k = METRIC + i as i32;
                        let next = format!("{title}\n{value}\n{detail}\n{percent}");
                        if w.get(k) != next {
                            w.set(k, &next);
                            unsafe {
                                InvalidateRect(w.child(k), null(), 0);
                            }
                        }
                    }
                    w.timer(cadence(w.checked(CHECK), self.monitor.on_battery(), false));
                    return Ok(());
                }
                if id == PROCESSES {
                    self.warmup = 0;
                }
                if self.section == PROCESSES && rows.is_empty() {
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
                    self.devices = result?;
                    w.rows(
                        MODULES,
                        self.devices.iter().map(|d| d.name.clone()).collect(),
                        false,
                    );
                    w.status(if self.devices.is_empty(){"No eligible Windows Dynamic Lighting devices found."}else{"Select the intended device carefully; Windows may revoke control at any time."});
                }
                Job::Sent(result) => {
                    result?;
                    w.status("Color sent. Check the lights visually.");
                }
            }
        } else if id == RAM_PAIR
            && self.section == LIGHTS
            && self.job.is_none()
            && !cfg!(feature = "silent-test")
        {
            let color = rgb(&w.get(INPUT))?;
            let target = studio::stick();
            let pair = studio::pair();
            if !ultra_lighting::corsair::pair_present() {
                return Err("No supported Corsair pair detected.".into());
            }
            if studio::target() != RAM_TAB {
                return Ok(());
            }
            let (tx, rx) = mpsc::channel();
            let hwnd = w.h as isize;
            std::thread::Builder::new()
                .name("RAM lighting".into())
                .spawn(move || {
                    let _ = tx.send(Job::Sent(ram::request(color, target, pair)));
                    unsafe {
                        PostMessageW(hwnd as HWND, IO_DONE, 0, 0);
                    }
                })
                .map_err(|e| e.to_string())?;
            self.job = Some(rx);
            w.status("Waiting for the two memory controllers...");
        } else if (id == PRIMARY || id == SECONDARY) && self.job.is_none() && self.section == LIGHTS
        {
            let request = if id == PRIMARY {
                self.devices.clear();
                w.rows(MODULES, vec![], false);
                None
            } else {
                let device = self
                    .devices
                    .get(w.selected(MODULES)?)
                    .ok_or("Find and select a device first.")?
                    .clone();
                let color = rgb(&w.get(INPUT))?;
                if studio::target() != DEVICE_TAB || cfg!(feature = "silent-test") {
                    return Ok(());
                }
                Some((device, color))
            };
            let (tx, rx) = mpsc::channel();
            let hwnd = w.h as isize;
            std::thread::Builder::new()
                .name("Windows lighting request".into())
                .spawn(move || {
                    let result = match request {
                        None => Job::Found(ultra_lighting::lamp::discover_windows()),
                        Some((d, c)) => Job::Sent(ultra_lighting::lamp::set_windows_color(&d, c)),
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
            w.status("Querying Windows Dynamic Lighting devices...");
        }
        Ok(())
    }
}
unsafe fn visible(h: HWND, value: bool) {
    if (GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0) != value {
        ShowWindow(h, if value { SW_SHOWNA } else { SW_HIDE });
    }
}
