//! Hero fan preview. Draws the number of daisy-chained fans the user set per ARGB
//! header (one by default) and splits the LED strip across them the way the hardware
//! does. Sensor readings never decide how many fans are drawn: a hub or pump can
//! report a speed without being a lit fan. Blades spin at a pace derived from the
//! average of the measured fan sensors; when nothing is reported the text says so.
use super::*;
use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;

thread_local! {
    static SCENE: Cell<Option<Scene>> = const { Cell::new(None) };
    static ART: RefCell<Art> = RefCell::default();
    static RPM: RefCell<Vec<rpm::FanReading>> = const { RefCell::new(Vec::new()) };
    static MONITOR: RefCell<ultra_sentinel::Monitor> = RefCell::new(ultra_sentinel::Monitor::new());
    static LAST_POLL: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Blade angle, angular speed (rad/s) and the time of the last frame.
    static SPIN: Cell<(f32, f32, Option<Instant>)> = const { Cell::new((0., 0., None)) };
    static CHAIN: Cell<usize> = const { Cell::new(1) };
}
pub(super) fn chain() -> usize {
    CHAIN.get()
}
pub(super) fn set_chain(n: usize) {
    CHAIN.set(n.clamp(1, 3));
}
pub(super) fn update(w: &Window, scene: Option<Scene>) {
    SCENE.set(scene);
    if scene.is_none() {
        let (angle, _, _) = SPIN.get();
        SPIN.set((angle, 0., None));
    }
    if LAST_POLL
        .get()
        .is_none_or(|at| at.elapsed() >= Duration::from_millis(500))
    {
        LAST_POLL.set(Some(Instant::now()));
        let rows = MONITOR.with_borrow_mut(|m| m.fan_rows());
        RPM.with_borrow_mut(|r| *r = rpm::readings(&rows));
    }
    unsafe {
        InvalidateRect(w.child(PREVIEW), null(), 0);
    }
}

// Fan geometry in units of half the frame side.
const BLADES: usize = 7;
const HUB: f32 = 0.25;
const CAP: f32 = 0.13;
const TIP: f32 = 0.79;
const RING: f32 = 0.85;
const CORE: f32 = 0.028;
const OPEN: f32 = 0.92;
const SWEEP: f32 = 0.95;
const CORNER: f32 = 0.30;
const FRAME: [f32; 3] = [23., 30., 50.];
const HOLE: [f32; 3] = [9., 13., 24.];
const BLADE: [f32; 3] = [52., 62., 92.];
const HUB_COLOR: [f32; 3] = [31., 39., 62.];
const CAP_COLOR: [f32; 3] = [45., 56., 88.];

/// Per-pixel values that only change when the size does.
struct Live {
    i: u32,
    turn: f32,
    base: [f32; 3],
    /// Blade-space angle before spinning, the blade's half width there (radians),
    /// arc length per radian in pixels, and how much of the pixel the blade length covers.
    angle: f32,
    half: f32,
    arc: f32,
    along: f32,
    tip: f32,
    hub: f32,
    cap: f32,
    core: f32,
    glow: f32,
}
#[derive(Default)]
struct Art {
    size: usize,
    background: u32,
    live: Vec<Live>,
    pixels: Vec<u32>,
}
// The release profile optimizes for size; keep the per-pixel helpers inline and
// written out per channel so the hot loop stays tight.
#[inline(always)]
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
fn unpack(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| ((c >> s) & 255) as f32)
}
#[inline(always)]
fn pack(c: [f32; 3]) -> u32 {
    let ch = |v: f32| {
        (if v > 255. {
            255.
        } else if v > 0. {
            v
        } else {
            0.
        }) as u32
    };
    (ch(c[0]) << 16) | (ch(c[1]) << 8) | ch(c[2])
}
#[inline(always)]
fn cover(signed_px: f32) -> f32 {
    let v = signed_px + 0.5;
    if v > 1. {
        1.
    } else if v > 0. {
        v
    } else {
        0.
    }
}
impl Art {
    fn prepare(&mut self, size: usize, background: u32) {
        if self.size == size && self.background == background {
            return;
        }
        self.size = size;
        self.background = background;
        self.pixels = vec![background; size * size];
        self.live.clear();
        let r = size as f32 / 2.;
        let bg = unpack(background);
        for i in 0..size * size {
            let x = ((i % size) as f32 + 0.5 - r) / r;
            let y = ((i / size) as f32 + 0.5 - r) / r;
            // Rounded-square frame with a soft top-left sheen.
            let qx = x.abs() - (1. - CORNER);
            let qy = y.abs() - (1. - CORNER);
            let outside = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - CORNER;
            let frame = cover(-outside * r - 0.5);
            let sheen = 1.0 + 0.10 * (1. - (x + y + 2.) / 4.);
            let mut c = mix(bg, FRAME.map(|v| v * sheen), frame);
            let edge = (1. - (outside * r + 1.5).abs()).clamp(0., 1.) * frame;
            c = mix(c, [52., 64., 96.], edge * 0.7);
            for (hx, hy) in [(-0.8, -0.8), (0.8, -0.8), (-0.8, 0.8), (0.8, 0.8)] {
                let d = (x - hx).hypot(y - hy);
                c = mix(c, HOLE, cover((0.075 - d) * r));
                c = mix(
                    c,
                    [40., 50., 78.],
                    cover(1. - ((d - 0.075) * r).abs()) * 0.5,
                );
            }
            let rho = x.hypot(y);
            c = mix(c, HOLE, cover((OPEN - rho) * r));
            c = mix(
                c,
                [46., 58., 90.],
                cover(1. - ((rho - OPEN) * r).abs()) * 0.8,
            );
            if rho < OPEN + 0.14 && frame > 0. {
                let dr = (rho - RING).abs();
                let turn = (x.atan2(-y) / TAU).rem_euclid(1.);
                let along = ((rho - HUB) / (TIP - HUB)).clamp(0., 1.);
                self.live.push(Live {
                    i: i as u32,
                    turn,
                    base: c,
                    angle: turn * TAU - SWEEP * along,
                    half: TAU / BLADES as f32 * 0.5 * (0.50 + 0.32 * along),
                    arc: rho * r,
                    along,
                    tip: cover((TIP - rho) * r) * cover((rho - HUB + 0.02) * r),
                    hub: cover((HUB - rho) * r),
                    cap: cover((CAP - rho) * r),
                    core: cover((CORE - dr) * r),
                    glow: 0.62 * (-dr / 0.055).exp() + 0.20 * (-dr / 0.2).exp(),
                });
            } else {
                self.pixels[i] = pack(c);
            }
        }
    }
    fn render(&mut self, leds: &[[u8; 3]], spin: f32) {
        let n = leds.len().max(1);
        let sector = TAU / BLADES as f32;
        let per = 1. / sector;
        // Blades repeat every sector, so a small positive offset lets truncation
        // stand in for floor/round (both are library calls on baseline x86-64).
        let spin = spin.rem_euclid(TAU);
        let leds: Vec<[f32; 3]> = leds.iter().map(|c| c.map(f32::from)).collect();
        for p in &self.live {
            let pos = p.turn * n as f32;
            let k = (pos as usize).min(n - 1);
            let a = leds.get(k).copied().unwrap_or([0.; 3]);
            let b = leds
                .get(if k + 1 == n { 0 } else { k + 1 })
                .copied()
                .unwrap_or(a);
            let led = mix(a, b, pos - k as f32);
            let mut c = p.base;
            if p.tip > 0. {
                let q = (p.angle - spin) * per + 16.5;
                let d = (q - (q as i32) as f32 - 0.5) * sector;
                let cov = cover((p.half - d.abs()) * p.arc) * p.tip;
                if cov > 0. {
                    let shade = 0.80 + 0.22 * (d / p.half).clamp(-1., 1.);
                    let lit = 0.10 + 0.14 * p.along;
                    let blade = [
                        BLADE[0] * shade + led[0] * lit,
                        BLADE[1] * shade + led[1] * lit,
                        BLADE[2] * shade + led[2] * lit,
                    ];
                    c = mix(c, blade, cov);
                }
            }
            if p.hub > 0. {
                c = mix(c, mix(HUB_COLOR, led, 0.05), p.hub);
                c = mix(c, CAP_COLOR, p.cap);
            }
            c = [
                c[0] + led[0] * p.glow,
                c[1] + led[1] * p.glow,
                c[2] + led[2] * p.glow,
            ];
            c = mix(
                c,
                [led[0] * 0.9 + 25., led[1] * 0.9 + 25., led[2] * 0.9 + 25.],
                p.core,
            );
            self.pixels[p.i as usize] = pack(c);
        }
    }
}

fn thousands(v: u32) -> String {
    let s = v.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
/// Advance the blades from the measured average. Integrating the angle keeps the
/// motion continuous when a new reading arrives.
fn advance(now: Instant, target: f32) -> f32 {
    let (angle, speed, last) = SPIN.get();
    let dt = last.map_or(0., |t| {
        now.saturating_duration_since(t).as_secs_f32().min(0.1)
    });
    let speed = speed + (target - speed) * (dt * 2.5).min(1.);
    let angle = (angle + speed * dt).rem_euclid(TAU);
    SPIN.set((angle, speed, Some(now)));
    angle
}

pub(in crate::ui) unsafe fn paint(dc: HDC, r: RECT, background: u32) {
    let Some(scene) = SCENE.get() else {
        return;
    };
    let s = layout::px;
    let fans = RPM.with_borrow(|v| v.clone());
    let average = rpm::average(&fans);
    let spinning = fans.iter().filter(|f| f.rpm.is_some_and(|n| n > 0)).count();
    // A comfortable on-screen pace: real blades at 1,000+ RPM would only flicker.
    let target = match average {
        Some(v) => (v as f32 / 540.).min(6.),
        None if fans.is_empty() => 1.2,
        None => 0.,
    };
    let now = Instant::now();
    let spin = advance(now, target);
    let colors = scene.frame(now);
    let chain = CHAIN.get();
    let (w, h) = (r.right, r.bottom);
    let pad = s(16);
    // Text beside the fans or below them, whichever leaves the fans larger.
    let n = chain as i32;
    let beside = (h - s(24)).min((w * 56 / 100 - (n - 1) * s(18)) / n);
    let below = (h - s(62)).min((w - 2 * pad) / n - s(14));
    let text_room = w - (pad + s(6) + n * beside + (n - 1) * s(18) + s(24)) - pad;
    let side_by_side = beside >= below && text_room >= s(170);
    let size = if side_by_side { beside } else { below }.clamp(s(36), s(300));
    let gap = s(18);
    let total = chain as i32 * size + (chain as i32 - 1) * gap;
    let (x0, cy) = if side_by_side {
        (pad + s(6), h / 2)
    } else {
        ((w - total) / 2, (h - s(50)) / 2 + s(4))
    };
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = size;
    info.bmiHeader.biHeight = -size;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    ART.with_borrow_mut(|art| {
        art.prepare(size as usize, background);
        for k in 0..chain {
            // Daisy-chained fans each take the next run of LEDs on the header.
            let n = colors.len();
            let slice: Vec<[u8; 3]> = if n >= chain {
                colors[k * n / chain..(k + 1) * n / chain].to_vec()
            } else {
                vec![colors.get(k % n.max(1)).copied().unwrap_or([0; 3])]
            };
            art.render(&slice, spin + k as f32 * 0.9);
            SetDIBitsToDevice(
                dc,
                x0 + k as i32 * (size + gap),
                cy - size / 2,
                size as u32,
                size as u32,
                0,
                0,
                0,
                size as u32,
                art.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
        }
    });
    let about = catalog::info(scene.mode);
    let detail = match swatches::effective() {
        0 => format!(
            "{}  ·  built-in colors",
            catalog::CATEGORIES[about.category]
        ),
        1 => format!("{}  ·  1 color", catalog::CATEGORIES[about.category]),
        n => format!("{}  ·  {n} colors", catalog::CATEGORIES[about.category]),
    };
    let speed = average.map_or_else(
        || {
            if fans.is_empty() {
                "No fan speed".to_owned()
            } else {
                "Stopped".to_owned()
            }
        },
        |v| format!("{} RPM", thousands(v)),
    );
    let source = match (average, fans.is_empty()) {
        (Some(_), _) if spinning == 1 => "From 1 fan sensor".to_owned(),
        (Some(_), _) => format!("Average of {spinning} fan sensors"),
        (None, true) => "Not reported here  ·  preview spin".to_owned(),
        (None, false) => "Every reported fan reads 0 RPM".to_owned(),
    };
    let sync = if chain > 1 {
        format!("{chain} fans per header share its LEDs")
    } else {
        "Same effect on every ARGB header".to_owned()
    };
    if side_by_side {
        let left = x0 + total + s(24);
        let right = w - pad;
        let line = |top: i32, bottom: i32| kit::rect(left, cy + top, right, cy + bottom);
        let ink = 0xf0f3ff;
        let muted = 0xb0bfd9;
        let mint = 0x57ead2;
        if h >= s(160) {
            style::text(dc, MODES[scene.mode], line(-s(70), -s(42)), 21, 650, ink, 0);
            style::text(dc, &detail, line(-s(42), -s(20)), 13, 450, muted, 0);
            style::text(dc, &speed, line(-s(6), s(26)), 24, 650, mint, 0);
            style::text(dc, &source, line(s(26), s(46)), 13, 450, muted, 0);
            style::text(dc, &sync, line(s(52), s(72)), 13, 450, muted, 0);
        } else {
            // Short box: name, speed and where the speed comes from.
            style::text(dc, MODES[scene.mode], line(-s(40), -s(15)), 17, 650, ink, 0);
            style::text(dc, &speed, line(-s(14), s(14)), 21, 650, mint, 0);
            style::text(dc, &source, line(s(15), s(35)), 12, 450, muted, 0);
        }
    } else {
        let top = h - s(46);
        style::text(
            dc,
            &format!("{}   ·   {speed}", MODES[scene.mode]),
            kit::rect(pad, top, w - pad, top + s(22)),
            15,
            650,
            0xf0f3ff,
            DT_CENTER,
        );
        style::text(
            dc,
            &format!("{source}   ·   {sync}"),
            kit::rect(pad, top + s(21), w - pad, top + s(40)),
            12,
            450,
            0xb0bfd9,
            DT_CENTER,
        );
    }
}

#[test]
fn chained_fans_split_the_strip_and_spin_stays_continuous() {
    let mut art = Art::default();
    art.prepare(96, 0x090e1c);
    assert!(
        art.live.len() > 96 * 96 / 2,
        "lit area covers the fan opening"
    );
    let red = vec![[255, 0, 0]; 8];
    art.render(&red, 0.);
    let center = art.pixels[48 * 96 + 48];
    let ring = art
        .live
        .iter()
        .find(|p| p.core >= 1.)
        .map(|p| art.pixels[p.i as usize])
        .unwrap();
    assert!(ring >> 16 & 255 > 200, "LED ring shows the LED color");
    assert!(center >> 16 & 255 < 120, "hub stays dark");
    assert_eq!(thousands(1175), "1,175");
    assert_eq!(thousands(980), "980");
    let t0 = Instant::now();
    SPIN.set((0., 0., None));
    advance(t0, 4.);
    let a = advance(t0 + Duration::from_millis(50), 4.);
    let b = advance(t0 + Duration::from_millis(100), 0.5);
    assert!(b > a && b - a < 0.5, "a new reading eases, never jumps");
}

#[test]
#[ignore = "timing probe; run with --release --ignored --nocapture"]
fn render_cost() {
    let mut art = Art::default();
    art.prepare(170, 0x090e1c);
    let leds = vec![[200, 80, 255]; 48];
    let t = Instant::now();
    for i in 0..300 {
        art.render(&leds, i as f32 * 0.03);
    }
    let each = t.elapsed() / 300;
    println!(
        "render 170px: {each:?} per frame, {} live pixels",
        art.live.len()
    );
    let t = Instant::now();
    art.size = 0;
    art.prepare(170, 0x090e1c);
    println!("prepare 170px: {:?}", t.elapsed());
}
