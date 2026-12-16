//! Native fan effects: the same 18 effects as the 3.7 panel (plus Solid), from
//! `ultra_lighting::effects`. No device access until the user confirms a specific target.
use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use ultra_lighting::effects::{self, Style, MODES, SOLID};
pub const FINISHED: u32 = WM_APP + 19;
type Worker = (Arc<AtomicBool>, Receiver<Result<(), String>>);
#[derive(Default)]
pub(super) struct Fans {
    mode: usize,
    worker: Option<Worker>,
    armed: Option<(Instant, usize, [u8; 3], usize)>,
}
fn pixels(mode: usize, color: [u8; 3], n: usize, t: f64) -> Vec<[u8; 3]> {
    effects::frame(mode, n, t, &Style::new(color))
}
impl Fans {
    pub fn stop(&mut self) {
        self.armed = None;
        if let Some((flag, _)) = &self.worker {
            flag.store(true, Ordering::Release);
        }
    }
    pub fn command(&mut self, w: &Window, id: i32) -> Result<(), String> {
        if id == FINISHED as i32 {
            let Some((_, rx)) = self.worker.take() else {
                return Ok(());
            };
            w.set(FAN, "Start fans");
            w.set(FAN_STOP, "Stop");
            let result = rx.try_recv().map_err(|e| e.to_string())?;
            result?;
            w.status("Output stopped. The last frame remains on the lights.");
            return Ok(());
        }
        if id == FAN_STOP {
            self.stop();
            w.set(FAN, "Start fans");
            w.status("Stopped. No further frames requested.");
            return Ok(());
        }
        if self.worker.is_some() {
            w.status("Stop the active effect before starting another.");
            return Ok(());
        }
        if id == FAN_MODE {
            self.armed = None;
            self.mode = (self.mode + 1) % MODES.len();
            w.set(FAN, "Start fans");
            w.set(FAN_MODE, &format!("{}   ›", MODES[self.mode]));
            w.status("Effect selected. Click the effect name to cycle. No hardware changed.");
            return Ok(());
        }
        let color = rgb(&w.get(INPUT))?;
        let n = w
            .get(FAN_COUNT)
            .parse::<usize>()
            .ok()
            .filter(|v| (1..=256).contains(v))
            .ok_or("Use 1 to 256 LEDs per fan header.")?;
        if !self.armed.take().is_some_and(|(at, m, c, len)| {
            at.elapsed().as_secs() < 15 && (m, c, len) == (self.mode, color, n)
        }) {
            self.armed = Some((Instant::now(), self.mode, color, n));
            w.set(FAN, "Confirm start");
            w.status(&format!("{} on all 3 ARGB headers, {n} LEDs each. Close other RGB tools first. Confirm within 15 seconds or choose Stop.",MODES[self.mode]));
            return Ok(());
        }
        if cfg!(feature = "silent-test") {
            return Err("Hardware output is disabled in the test build.".into());
        }
        let mode = self.mode;
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let signal = cancel.clone();
        let target = w.h as isize;
        std::thread::Builder::new()
            .name("ARGB effect".into())
            .spawn(move || {
                let outcome = (|| {
                    let mut controller = ultra_lighting::board::Controller::open()?;
                    let start = Instant::now();
                    while !signal.load(Ordering::Acquire) {
                        let frame = pixels(mode, color, n, start.elapsed().as_secs_f64());
                        if signal.load(Ordering::Acquire) {
                            break;
                        }
                        controller.send(-1, &frame)?;
                        if mode == SOLID {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(125));
                    }
                    Ok(())
                })();
                let _ = tx.send(outcome);
                unsafe {
                    PostMessageW(target as HWND, FINISHED, 0, 0);
                }
            })
            .map_err(|e| e.to_string())?;
        self.worker = Some((cancel, rx));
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
#[test]
fn native_animation_frames() {
    assert_eq!(MODES.len(), 19, "all 18 3.7 effects plus Solid");
    for (mode, name) in MODES.iter().enumerate() {
        for n in [1, 19, 48, 256] {
            let a = pixels(mode, [140, 230, 72], n, 0.);
            assert_eq!(a.len(), n);
            if n == 48 && !matches!(*name, "Solid" | "Gradient") {
                assert_ne!(a, pixels(mode, [140, 230, 72], n, 1.3), "{name}");
            }
        }
    }
}
