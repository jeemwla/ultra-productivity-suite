//! Native fan effects. No device access until the user confirms a specific target.
use super::*;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
const MODES: [&str; 9] = [
    "Ripple",
    "Orbit",
    "Comet",
    "Breathing",
    "Rainbow",
    "Ocean",
    "Firelight",
    "Twin pulse",
    "Solid",
];
pub const FINISHED: u32 = WM_APP + 19;
type Worker = (Arc<AtomicBool>, Receiver<Result<(), String>>);
#[derive(Default)]
pub(super) struct Fans {
    mode: usize,
    worker: Option<Worker>,
    armed: Option<(Instant, usize, [u8; 3], usize)>,
}
fn pixels(mode: usize, color: [u8; 3], n: usize, t: f32) -> Vec<[u8; 3]> {
    use std::f32::consts::TAU;
    let wave = |v: f32| 0.5 + 0.5 * (v * TAU).cos();
    (0..n)
        .map(|i| {
            let x = i as f32 / n as f32;
            let q = wave(x - t);
            let p = wave(2. * x.min(1. - x) - t);
            let bright = match mode {
                0 => 0.08 + 0.92 * p.powi(4),
                1 => 0.06 + 0.94 * q.powi(5),
                2 => 0.08 + 0.92 * (-8. * (t - x).rem_euclid(1.)).exp(),
                3 => 0.06 + 0.94 * wave(t),
                7 => 0.05 + 0.95 * wave(2. * x - t).powi(3),
                _ => 1.,
            };
            let c = match mode {
                4 => [0., 0.3333, 0.6666].map(|a| (255. * wave(x + a - t)) as u8),
                5 => [8, (70. + 161. * q) as u8, (148. + 105. * q) as u8],
                6 => [240, (46. + 105. * wave(x * 5. + t)) as u8, 12],
                _ => color,
            };
            c.map(|v| (v as f32 * bright) as u8)
        })
        .collect()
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
                        let frame = pixels(mode, color, n, start.elapsed().as_secs_f32() / 4.);
                        if signal.load(Ordering::Acquire) {
                            break;
                        }
                        controller.send(-1, &frame)?;
                        if mode == 8 {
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
    for mode in 0..MODES.len() {
        for n in [1, 19, 48, 256] {
            let a = pixels(mode, [140, 230, 72], n, 0.);
            assert_eq!(a.len(), n);
            if n == 48 && mode != 8 {
                assert_ne!(a, pixels(mode, [140, 230, 72], n, 0.3));
            }
        }
    }
}
