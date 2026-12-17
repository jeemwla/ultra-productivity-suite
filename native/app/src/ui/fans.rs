//! One scene and monotonic clock for the three mirrored headers and the editor.
use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use ultra_lighting::effects::{self, Style, MODES, SOLID};
mod preview;
mod rpm;
pub(super) use preview::paint;
pub const FINISHED: u32 = WM_APP + 19;
pub const TIMER: usize = 2;
const PERIOD: Duration = Duration::from_millis(125);
pub fn build(w: &Window) {
    w.control(
        PREVIEW,
        "STATIC",
        "Three synchronized ARGB headers",
        13,
        [0; 4],
    );
    for (i, (id, label, value)) in [
        (FIRST, "Color A · hex", "39A8FF"),
        (LAST, "Color B · hex", "995EFF"),
        (SPEED, "Speed · 1–20", "8"),
        (LIGHT, "Light · 1–100%", "100"),
        (FAN_COUNT, "LEDs / header", "48"),
    ]
    .into_iter()
    .enumerate()
    {
        w.label(FAN_LABEL + i as i32, label, [0; 4]);
        w.edit(id, value, [0; 4]);
        w.set(id, value);
    }
    w.button(PREV, "‹", [0; 4]);
    w.button(FAN_MODE, "Ripple   ›", [0; 4]);
    w.check(REVERSE, "Reverse", [0; 4]);
    w.button(FAN, "Start fans", [0; 4]);
    w.button(FAN_STOP, "Stop", [0; 4]);
}

#[derive(Clone, Copy, PartialEq)]
struct Scene {
    mode: usize,
    style: Style,
    count: usize,
    epoch: Instant,
}
impl Scene {
    fn frame(self, now: Instant) -> Vec<[u8; 3]> {
        effects::frame(
            self.mode,
            self.count,
            now.duration_since(self.epoch).as_secs_f64(),
            &self.style,
        )
    }
    fn moving(self) -> bool {
        self.mode != SOLID && MODES[self.mode] != "Gradient"
    }
}
struct Worker {
    live: Arc<std::sync::Mutex<Scene>>,
    cancel: Arc<AtomicBool>,
    thread: std::thread::Thread,
    result: Receiver<Result<(), String>>,
}
#[derive(Default)]
pub(super) struct Fans {
    mode: usize,
    scene: Option<Scene>,
    worker: Option<Worker>,
    armed: Option<(Instant, Scene)>,
}
impl Fans {
    fn stop(&mut self) {
        self.armed = None;
        if let Some(worker) = &self.worker {
            worker.cancel.store(true, Ordering::Release);
            worker.thread.unpark();
        }
    }
    pub fn hide(&mut self, w: &Window) {
        if self.scene.is_none() && self.worker.is_none() {
            return;
        }
        self.stop();
        self.scene = None;
        unsafe {
            KillTimer(w.h, TIMER);
        }
        w.set(FAN, "Start fans");
    }
    fn settings(&self, w: &Window) -> Result<Scene, String> {
        let number = |id, max, error: &str| {
            w.get(id)
                .trim()
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=max).contains(n))
                .ok_or_else(|| error.to_owned())
        };
        let mut style = Style::new(rgb(&w.get(FIRST))?);
        style.last = rgb(&w.get(LAST))?;
        style.rate = number(SPEED, 20, "Speed must be 1 to 20.")? as f64;
        style.light = number(LIGHT, 100, "Brightness must be 1 to 100%.")? as f64;
        style.reverse = w.checked(REVERSE);
        let count = number(FAN_COUNT, 256, "Use 1 to 256 LEDs per fan header.")?;
        let epoch = self.scene.map_or_else(Instant::now, |s| s.epoch);
        Ok(Scene {
            mode: self.mode,
            style,
            count,
            epoch,
        })
    }
    fn schedule(&self, w: &Window) -> Result<(), String> {
        unsafe {
            KillTimer(w.h, TIMER);
            let interval = if self.scene.is_some() {
                16
            } else if self.armed.is_some() {
                250
            } else {
                return Ok(());
            };
            if SetTimer(w.h, TIMER, interval, None) == 0 {
                return Err("Could not schedule the fan preview.".into());
            }
        }
        Ok(())
    }
    pub fn show(&mut self, w: &Window) -> Result<(), String> {
        if self.armed.is_some() {
            return Ok(());
        }
        let scene = match self.settings(w) {
            Ok(s) => s,
            Err(e) => {
                self.scene = None;
                preview::update(w, None);
                self.schedule(w)?;
                return Err(e);
            }
        };
        if let Some(worker) = &self.worker {
            let mut live = worker
                .live
                .lock()
                .map_err(|_| "Lighting worker unavailable")?;
            if scene.count != live.count {
                return Err("Stop output before changing LED count.".into());
            }
            *live = scene;
            self.scene = Some(scene);
            preview::update(w, self.scene);
            return Ok(());
        }
        self.scene = Some(scene);
        preview::update(w, self.scene);
        w.status(if scene.mode == SOLID {
            "Preview only. Solid uses color A. Start fans requires confirmation."
        } else if matches!(
            MODES[scene.mode],
            "Rainbow wave"
                | "Firelight"
                | "Ocean"
                | "Prism"
                | "Sunrise"
                | "Lava"
                | "Northern lights"
                | "Color cycle"
        ) {
            "Preview only. This effect uses its own palette. Start fans requires confirmation."
        } else {
            "Preview only. Use ‹ and › to change effects. Start fans requires confirmation."
        });
        self.schedule(w)
    }
    pub fn command(&mut self, w: &Window, id: i32) -> Result<(), String> {
        if id == PREVIEW {
            if self
                .armed
                .is_some_and(|(at, _)| at.elapsed().as_secs() >= 15)
            {
                self.armed = None;
                w.set(FAN, "Start fans");
                w.status("Confirmation expired. No fan output started.");
                self.schedule(w)?;
            }
            if self.scene.is_some() {
                preview::update(w, self.scene);
            }
            return Ok(());
        }
        if id == FINISHED as i32 {
            let Some(worker) = self.worker.take() else {
                return Ok(());
            };
            for k in [FAN_COUNT, DETAILS] {
                unsafe {
                    EnableWindow(w.child(k), 1);
                }
            }
            w.set(FAN, "Start fans");
            let outcome = worker.result.try_recv().map_err(|e| e.to_string())?;
            if !w.minimized() && unsafe { IsWindowVisible(w.child(PREVIEW)) != 0 } {
                self.show(w)?;
                w.status("Output stopped. The last frame remains on the lights.");
            }
            return outcome;
        }
        if id == FAN_STOP {
            self.stop();
            if self.worker.is_some() {
                w.status("Stopping after the current transfer…");
                return Ok(());
            }
            w.set(FAN, "Start fans");
            return self.show(w);
        }
        if self.worker.is_some() && id == FAN {
            w.status("Fan lighting is live. Choose a new color or press Stop.");
            return Ok(());
        }
        if id != FAN {
            self.armed = None;
            if self.worker.is_none() {
                w.set(FAN, "Start fans");
            }
            if matches!(id, FAN_MODE | PREV) {
                let step = if id == PREV { MODES.len() - 1 } else { 1 };
                self.mode = (self.mode + step) % MODES.len();
                w.set(FAN_MODE, &format!("{}   ›", MODES[self.mode]));
            }
            return self.show(w);
        }
        let armed = self.armed.take();
        w.set(FAN, "Start fans");
        let scene = self.settings(w)?;
        if !armed.is_some_and(|(at, s)| at.elapsed().as_secs() < 15 && scene == s) {
            self.scene = Some(scene);
            self.armed = Some((Instant::now(), scene));
            self.schedule(w)?;
            w.set(FAN, "Confirm start");
            w.status(&format!("{} on all 3 ARGB headers, {} LEDs each. Close other RGB tools first. Confirm within 15 seconds or choose Stop.",MODES[self.mode],scene.count));
            return Ok(());
        }
        self.schedule(w)?;
        if cfg!(feature = "silent-test") {
            return Err("Hardware output is disabled in the test build.".into());
        }
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = cancel.clone();
        let live = Arc::new(std::sync::Mutex::new(scene));
        let source = live.clone();
        let target = w.h as isize;
        let handle = std::thread::Builder::new()
            .name("ARGB effect".into())
            .spawn(move || {
                let _ = tx.send(output(&source, &signal));
                unsafe {
                    PostMessageW(target as HWND, FINISHED, 0, 0);
                }
            })
            .map_err(|e| e.to_string())?;
        self.worker = Some(Worker {
            live,
            cancel,
            thread: handle.thread().clone(),
            result: rx,
        });
        for k in [FAN_COUNT, DETAILS] {
            unsafe {
                EnableWindow(w.child(k), 0);
            }
        }
        w.set(FAN, "Running");
        w.status("Fan lighting active. Stop holds the last frame; leaving the page stops output.");
        Ok(())
    }
}
impl Drop for Fans {
    fn drop(&mut self) {
        self.stop()
    }
}

// Stay on the original grid, skipping missed slots rather than queuing old frames.
fn next_slot(due: Instant, now: Instant) -> Instant {
    let late = now.saturating_duration_since(due);
    let remainder = Duration::from_nanos((late.as_nanos() % PERIOD.as_nanos()) as u64);
    now + (PERIOD - remainder)
}
fn output(source: &std::sync::Mutex<Scene>, cancel: &AtomicBool) -> Result<(), String> {
    let mut controller = ultra_lighting::board::Controller::open()?;
    let mut due = Instant::now();
    let mut last = None;
    while !cancel.load(Ordering::Acquire) {
        let ready = controller.ready_at()?.unwrap_or(due).max(due);
        let now = Instant::now();
        if now < ready {
            std::thread::park_timeout(ready - now);
            continue;
        }
        let scene = *source.lock().map_err(|_| "Lighting worker unavailable")?;
        if !scene.moving() && last == Some(scene) {
            due = next_slot(due, now);
            continue;
        }
        let frame = scene.frame(now);
        if cancel.load(Ordering::Acquire) {
            break;
        }
        controller.send(-1, &frame)?;
        last = Some(scene);
        due = next_slot(due, Instant::now());
    }
    Ok(())
}
#[test]
fn skips_stalls_without_drift() {
    let start = Instant::now();
    for (elapsed, next) in [(0, 125), (45, 125), (126, 250), (478, 500), (1000, 1125)] {
        assert_eq!(
            next_slot(start, start + Duration::from_millis(elapsed)),
            start + Duration::from_millis(next)
        );
    }
}
#[test]
fn native_animation_frames() {
    assert_eq!(MODES.len(), 19);
    let epoch = Instant::now();
    for mode in 0..MODES.len() {
        for count in [1, 19, 48, 256] {
            let scene = Scene {
                mode,
                count,
                epoch,
                style: Style::new([140, 230, 72]),
            };
            let a = scene.frame(epoch);
            assert_eq!(a.len(), count);
            if count == 48 {
                assert_eq!(
                    a != scene.frame(epoch + Duration::from_millis(1300)),
                    scene.moving()
                );
            }
        }
    }
}
