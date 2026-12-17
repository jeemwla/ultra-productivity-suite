//! Fan lighting editor: effect gallery, color circles that follow the effect, a hero
//! fan preview and effect-aware chips. One scene and monotonic clock drive the preview
//! and the mirrored ARGB headers, so what you see is what the fans get.
use super::*;
use std::cell::Cell;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use ultra_lighting::effects::{self, Style, MODES};
mod catalog;
mod gallery;
mod kit;
mod preview;
mod rpm;
mod swatches;
pub(super) use preview::paint;
pub const FINISHED: u32 = WM_APP + 19;
pub const TIMER: usize = 2;
const PERIOD: Duration = Duration::from_millis(125);

const SPEEDS: [(&str, f64); 4] = [("Slow", 4.), ("Steady", 8.), ("Fast", 13.), ("Rapid", 19.)];
const SIZES: [(&str, f64); 3] = [("Small", 3.), ("Medium", 5.), ("Large", 8.)];
const LIGHTS: [(&str, f64); 4] = [("25%", 25.), ("50%", 50.), ("75%", 75.), ("100%", 100.)];
const CHIPS: [i32; 4] = [TEMPO, SIZE, REVERSE, DIM];
/// Every control this editor owns, for routing and visibility.
pub const CONTROLS: [i32; 12] = [
    PREVIEW, FAN_MODE, SWATCHES, TEMPO, SIZE, REVERSE, DIM, DETAILS, CHAIN, FAN_LABEL, FAN_COUNT,
    FAN,
];
thread_local! {
    static SETUP: Cell<bool> = const { Cell::new(false) };
    static PACE: Cell<u32> = const { Cell::new(0) };
}
fn frame_interval(w: &Window) -> u32 {
    if unsafe { GetForegroundWindow() } == w.root {
        16
    } else {
        50
    }
}

pub fn build(w: &Window) {
    w.control(PREVIEW, "STATIC", "Fan preview", 13, [0; 4]);
    gallery::build(w);
    swatches::build(w);
    for id in [TEMPO, SIZE, REVERSE, DIM, CHAIN] {
        w.button(id, "", [0; 4]);
    }
    w.button(DETAILS, "Setup", [0; 4]);
    // Right-aligned and vertically centered beside its field.
    w.control(FAN_LABEL, "STATIC", "LEDs per header", 0x282, [0; 4]);
    w.edit(FAN_COUNT, "48", [0; 4]);
    w.set(FAN_COUNT, "48");
    w.button(FAN, "Start fans", [0; 4]);
    w.button(FAN_STOP, "Stop", [0; 4]);
    Fans::default().label(w);
}
/// Whether a fan control belongs on screen for the current effect and setup state.
pub fn shown(id: i32) -> bool {
    let info = catalog::info(gallery::mode());
    let setup = SETUP.get();
    match id {
        TEMPO => !setup && info.moving,
        SIZE => !setup && info.size,
        REVERSE => !setup && info.direction,
        DIM => !setup,
        CHAIN | FAN_LABEL | FAN_COUNT => setup,
        WHEEL => swatches::effective() > 0,
        PREVIEW | FAN_MODE | SWATCHES | DETAILS | FAN | FAN_STOP => true,
        _ => false,
    }
}
/// Visible option chips, left to right.
pub fn chips() -> Vec<i32> {
    CHIPS.into_iter().filter(|&id| shown(id)).collect()
}
/// The ringed color circle, for the wheel.
pub fn selected_color() -> Option<[u8; 3]> {
    swatches::selected()
}
pub fn owns(id: i32) -> bool {
    CONTROLS.contains(&id) || matches!(id, FAN_STOP | WHEEL)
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
        catalog::info(self.mode).moving
    }
}
struct Worker {
    live: Arc<std::sync::Mutex<Scene>>,
    cancel: Arc<AtomicBool>,
    thread: std::thread::Thread,
    result: Receiver<Result<(), String>>,
}
pub(super) struct Fans {
    scene: Option<Scene>,
    worker: Option<Worker>,
    armed: Option<(Instant, Scene)>,
    speed: usize,
    size: usize,
    light: usize,
    reverse: bool,
}
impl Default for Fans {
    fn default() -> Self {
        Self {
            scene: None,
            worker: None,
            armed: None,
            speed: 1,
            size: 1,
            light: 3,
            reverse: false,
        }
    }
}
fn chip(w: &Window, id: i32, label: &str, value: &str, level: usize, count: usize) {
    let text = format!("{label}: {value}");
    if w.get(id) != text {
        w.set(id, &text);
    }
    unsafe { style::level(w.child(id), level, count) };
}
impl Fans {
    fn label(&self, w: &Window) {
        chip(
            w,
            TEMPO,
            "Speed",
            SPEEDS[self.speed].0,
            self.speed,
            SPEEDS.len(),
        );
        chip(w, SIZE, "Size", SIZES[self.size].0, self.size, SIZES.len());
        let way = if self.reverse { "Reverse" } else { "Forward" };
        chip(w, REVERSE, "Direction", way, usize::from(self.reverse), 2);
        chip(
            w,
            DIM,
            "Brightness",
            LIGHTS[self.light].0,
            self.light,
            LIGHTS.len(),
        );
        let n = preview::chain();
        chip(w, CHAIN, "Fans per header", &n.to_string(), n - 1, 3);
        w.set(DETAILS, if SETUP.get() { "Done" } else { "Setup" });
    }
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
        preview::update(w, None);
        unsafe {
            KillTimer(w.h, TIMER);
        }
        // The worker finishes its current transfer before FINISHED arrives.
        w.set(
            FAN,
            if self.worker.is_some() {
                "Stopping…"
            } else {
                "Start fans"
            },
        );
    }
    fn settings(&self, w: &Window) -> Result<Scene, String> {
        let mode = gallery::mode();
        let info = catalog::info(mode);
        let mut style = Style::new([0x39, 0xa8, 0xff]);
        swatches::apply(&mut style);
        style.rate = SPEEDS[self.speed].1;
        // Hidden options keep their saved value but do not affect this effect.
        style.width = if info.size { SIZES[self.size].1 } else { 5. };
        style.light = LIGHTS[self.light].1;
        style.reverse = self.reverse && info.direction;
        let count = w
            .get(FAN_COUNT)
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=256).contains(n))
            .ok_or("Setup: use 1 to 256 LEDs per header.")?;
        let epoch = self.scene.map_or_else(Instant::now, |s| s.epoch);
        Ok(Scene {
            mode,
            style,
            count,
            epoch,
        })
    }
    fn schedule(&self, w: &Window) -> Result<(), String> {
        unsafe {
            KillTimer(w.h, TIMER);
            let interval = if self.scene.is_some() {
                frame_interval(w)
            } else if self.armed.is_some() {
                250
            } else {
                return Ok(());
            };
            if SetTimer(w.h, TIMER, interval, None) == 0 {
                return Err("Could not schedule the fan preview.".into());
            }
            PACE.set(interval);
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
        gallery::restyle(w, scene.style);
        if let Some(worker) = &self.worker {
            let mut live = worker
                .live
                .lock()
                .map_err(|_| "Lighting worker unavailable")?;
            if scene.count != live.count {
                return Err("Stop output before changing the LED count.".into());
            }
            *live = scene;
            self.scene = Some(scene);
            preview::update(w, self.scene);
            return Ok(());
        }
        self.scene = Some(scene);
        preview::update(w, self.scene);
        w.status(if SETUP.get() {
            "Preview only. Match your hardware: fans chained on one header and that header's total LEDs."
        } else if swatches::effective() == 0 {
            "Preview only. This scene brings its own colors. Start fans asks you to confirm once."
        } else {
            "Preview only. Select a color circle, then pick its color on the wheel. Start fans asks you to confirm once."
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
                // 60 fps while you are using Sentinel, 20 fps behind other windows.
                if PACE.get() != frame_interval(w) {
                    self.schedule(w)?;
                }
            }
            return Ok(());
        }
        if id == FINISHED as i32 {
            let Some(worker) = self.worker.take() else {
                return Ok(());
            };
            unsafe {
                EnableWindow(w.child(FAN_COUNT), 1);
            }
            w.set(FAN, "Start fans");
            let outcome = worker.result.try_recv().map_err(|e| e.to_string())?;
            if !w.minimized() && unsafe { IsWindowVisible(w.child(PREVIEW)) != 0 } {
                // Report the worker's own result, even if the preview cannot restart.
                let _ = self.show(w);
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
        if id == FAN {
            return self.start(w);
        }
        // Everything else edits the look. Any edit cancels a pending confirmation.
        if id == WHEEL && !swatches::set_selected(w, picker::color(w)) {
            return Ok(());
        }
        let mut relayout = false;
        match id {
            TEMPO => self.speed = (self.speed + 1) % SPEEDS.len(),
            SIZE => self.size = (self.size + 1) % SIZES.len(),
            DIM => self.light = (self.light + 1) % LIGHTS.len(),
            REVERSE => self.reverse = !self.reverse,
            CHAIN => preview::set_chain(preview::chain() % 3 + 1),
            DETAILS => {
                SETUP.set(!SETUP.get());
                relayout = true;
            }
            FAN_MODE => {
                swatches::refresh(w);
                relayout = true;
            }
            SWATCHES => {
                if let Some(c) = swatches::selected() {
                    picker::set(w, c);
                }
                relayout = swatches::effective() == 0;
            }
            _ => (),
        }
        self.label(w);
        self.armed = None;
        if self.worker.is_none() {
            w.set(FAN, "Start fans");
        }
        if relayout {
            studio::view(w, true);
        }
        self.show(w)
    }
    fn start(&mut self, w: &Window) -> Result<(), String> {
        if self.worker.is_some() {
            w.status("Fan lighting is live. Edits apply as you make them, or press Stop.");
            return Ok(());
        }
        let armed = self.armed.take();
        w.set(FAN, "Start fans");
        let scene = self.settings(w)?;
        if !armed.is_some_and(|(at, s)| at.elapsed().as_secs() < 15 && scene == s) {
            self.scene = Some(scene);
            self.armed = Some((Instant::now(), scene));
            self.schedule(w)?;
            w.set(FAN, "Confirm start");
            w.status(&format!("{} on all 3 ARGB headers, {} LEDs each. Close other RGB tools first. Confirm within 15 seconds or choose Stop.",MODES[scene.mode],scene.count));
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
        unsafe {
            EnableWindow(w.child(FAN_COUNT), 0);
        }
        w.set(FAN, "Running");
        w.status("Fan lighting active. Edits apply live; Stop holds the last frame; leaving the page stops output.");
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
#[test]
fn chips_follow_the_effect() {
    let solid = catalog::info(catalog::index("Solid"));
    assert!(!solid.moving && !solid.size && !solid.direction);
    let comet = catalog::info(catalog::index("Comet"));
    assert!(comet.moving && comet.size && comet.direction);
    // Default effect is Ripple: speed, size, direction and brightness.
    assert_eq!(chips(), vec![TEMPO, SIZE, REVERSE, DIM]);
}
