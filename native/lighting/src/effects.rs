//! Fan lighting effects shared by the native PC Sentinel preview and its ARGB output.
//! A line-for-line port of `pc_sentinel/frontend/fan_effects.js` (3.7), so both apps draw
//! the same colors. Pure math only: no device access, timers or fan-speed commands.
use std::f64::consts::TAU;

/// The 18 effects of the 3.7 renderer, in its order, then the native-only static "Solid".
pub const MODES: [&str; 19] = [
    "Ripple",
    "Orbit",
    "Aurora",
    "Comet",
    "Rainbow wave",
    "Twin spiral",
    "Breathing",
    "Firelight",
    "Ocean",
    "Meteor shower",
    "Prism",
    "Sunrise",
    "Pulse train",
    "Sparkle",
    "Lava",
    "Northern lights",
    "Gradient",
    "Color cycle",
    "Solid",
];
/// Index of "Solid": one frame, then output stops (the lights keep it).
pub const SOLID: usize = 18;

/// The same controls as the 3.7 Fan lighting panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub first: [u8; 3],
    pub last: [u8; 3],
    /// Speed, 1..=20 (the panel shows rate / 10 as a multiplier).
    pub rate: f64,
    /// Spread, 1..=10.
    pub width: f64,
    /// Brightness percent, 1..=100.
    pub light: f64,
    pub reverse: bool,
    /// Ripple origin around the ring, 0..1.
    pub origin: f64,
    /// Colors between `first` and `last`, used only when `stops` is 3 or 4.
    pub middle: [[u8; 3]; 2],
    /// How many user colors the effect blends, 1..=4. Two is the 3.7 behavior.
    pub stops: u8,
}
impl Style {
    /// The 3.7 panel defaults, with `first` as the primary color.
    pub fn new(first: [u8; 3]) -> Self {
        Self {
            first,
            last: [0x99, 0x5e, 0xff],
            rate: 8.,
            width: 5.,
            light: 100.,
            reverse: false,
            origin: 0.,
            middle: [[0x57, 0xea, 0xd2], [0xff, 0x6f, 0xb5]],
            stops: 2,
        }
    }
    /// The user colors in order, `first` to `last`.
    pub fn palette(&self) -> Vec<[u8; 3]> {
        match self.stops {
            0 | 1 => vec![self.first],
            2 => vec![self.first, self.last],
            3 => vec![self.first, self.middle[0], self.last],
            _ => vec![self.first, self.middle[0], self.middle[1], self.last],
        }
    }
    /// Position `q` (0..=1) along the user colors. Two stops is exactly `mix(first, last, q)`.
    fn shade(&self, q: f64) -> [f64; 3] {
        let p = self.palette();
        if p.len() == 1 {
            return f(p[0]);
        }
        let pos = q.clamp(0., 1.) * (p.len() - 1) as f64;
        let i = (pos.floor() as usize).min(p.len() - 2);
        mix(f(p[i]), f(p[i + 1]), pos - i as f64)
    }
}

fn wrap(n: f64) -> f64 {
    n - n.floor()
}
fn wave(n: f64) -> f64 {
    0.5 + 0.5 * (n * TAU).cos()
}
fn mix(a: [f64; 3], b: [f64; 3], v: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i] * (1. - v) + b[i] * v)
}
fn hue(h: f64) -> [f64; 3] {
    [0., 2., 1.].map(|k| 255. * ((wrap(h + k / 3.) * 6. - 3.).abs() - 1.).clamp(0., 1.))
}
fn f(c: [u8; 3]) -> [f64; 3] {
    c.map(f64::from)
}

/// Colors for `n` LEDs at time `t` seconds. `mode` indexes [`MODES`].
pub fn frame(mode: usize, n: usize, t: f64, s: &Style) -> Vec<[u8; 3]> {
    let (a, b) = (f(s.first), f(s.last));
    let phase = t * s.rate / 40. * if s.reverse { -1. } else { 1. };
    let width = s.width / 10.;
    (0..n)
        .map(|i| {
            let x = wrap(i as f64 / n as f64 - s.origin);
            let dist = 2. * x.min(1. - x);
            let trail = wrap(phase - x);
            let spark = wave(phase * (1 + i % 5) as f64 + i as f64 * 0.61803);
            let (mut q, mut v, mut c) = (wave(x - phase), 1., None);
            match MODES.get(mode).copied().unwrap_or("Solid") {
                "Ripple" => {
                    q = wave(dist - phase);
                    v = 0.08 + 0.92 * q.powf(2. + 8. * (1. - width));
                }
                "Orbit" => v = 0.08 + 0.92 * q.powf(1. + 8. * (1. - width)),
                "Aurora" => {
                    q = wave(x + phase + 0.24 * (TAU * (2. * x - phase)).sin());
                    v = 0.25 + 0.75 * wave(x - phase * 0.6);
                }
                "Comet" => {
                    q = 1. - trail;
                    v = 0.05 + 0.95 * (-trail * 6. / width).exp();
                }
                "Rainbow wave" => c = Some(hue(x - phase)),
                "Twin spiral" => {
                    q = wave(2. * x - phase);
                    v = 0.15 + 0.85 * q.powf(2. / width);
                }
                "Breathing" => {
                    q = wave(phase);
                    v = 0.06 + 0.94 * q;
                    // Three or four colors take turns, changing at the dimmest point.
                    if s.stops >= 3 {
                        let p = s.palette();
                        let k = phase.round().rem_euclid(p.len() as f64) as usize;
                        c = Some(f(p[k.min(p.len() - 1)]));
                    }
                }
                "Firelight" => {
                    c = Some(mix([255., 34., 0.], [255., 185., 35.], spark * 0.75));
                    v = 0.4 + 0.6 * wave(phase * 1.5 + 3. * x + 0.1 * spark);
                }
                "Ocean" => {
                    c = Some(mix([10., 33., 144.], [25., 255., 237.], q));
                    v = 0.5 + 0.5 * wave(x * 2. + phase);
                }
                "Meteor shower" => v = 0.04 + 0.96 * (-wrap(trail * 3.) * 5. / width).exp(),
                "Prism" => c = Some(hue((wrap(x - phase) * 6.).floor() / 6.)),
                "Sunrise" => {
                    c = Some(mix(
                        [130., 18., 96.],
                        [255., 190., 61.],
                        wave(phase * 0.45 + x * 0.15),
                    ))
                }
                "Pulse train" => {
                    q = wave(3. * x - phase);
                    v = 0.05 + 0.95 * q.powf(1. / width);
                }
                "Sparkle" => {
                    q = spark;
                    v = 0.08 + 0.92 * spark.powf(6. / width);
                }
                "Lava" => {
                    c = Some(mix(
                        [125., 0., 14.],
                        [255., 109., 5.],
                        wave(phase + x + 0.25 * wave(x * 3. - phase)),
                    ))
                }
                "Northern lights" => {
                    c = Some(mix(
                        [73., 37., 219.],
                        [23., 255., 146.],
                        wave(2. * x + phase),
                    ));
                    v = 0.15 + 0.85 * wave(phase * 0.7 - x);
                }
                "Gradient" => q = wave(x),
                "Color cycle" => c = Some(hue(phase)),
                _ => c = Some(a),
            }
            // JavaScript Math.round: halves round up.
            c.unwrap_or_else(|| {
                if s.stops == 2 {
                    mix(a, b, q)
                } else {
                    s.shade(q)
                }
            })
            .map(|ch| (ch * v * s.light / 100. + 0.5).floor().clamp(0., 255.) as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(c: &str) -> [u8; 3] {
        [0, 2, 4].map(|i| u8::from_str_radix(&c[i..i + 2], 16).unwrap())
    }

    /// `tests/fixtures/fan_effects_js.txt` is generated from the 3.7 renderer by
    /// `tests/fan_effects_fixture.cjs`. Lines: mode|n|t|first|last|rate|width|light|reverse|origin|colors...
    #[test]
    fn matches_the_3_7_javascript_renderer() {
        let text = include_str!("../tests/fixtures/fan_effects_js.txt");
        let mut checked = 0;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let p: Vec<&str> = line.split('|').collect();
            let mode = MODES.iter().position(|m| *m == p[0]).expect(p[0]);
            let s = Style {
                first: hex(p[3]),
                last: hex(p[4]),
                rate: p[5].parse().unwrap(),
                width: p[6].parse().unwrap(),
                light: p[7].parse().unwrap(),
                reverse: p[8] == "1",
                origin: p[9].parse().unwrap(),
                ..Style::new([0; 3])
            };
            let n: usize = p[1].parse().unwrap();
            let got = frame(mode, n, p[2].parse().unwrap(), &s);
            let want: Vec<[u8; 3]> = p[10].split(',').map(hex).collect();
            assert_eq!(got.len(), want.len());
            for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                for ch in 0..3 {
                    assert!(
                        g[ch].abs_diff(w[ch]) <= 1,
                        "{} LED {i}: {g:?} vs JS {w:?}",
                        p[0]
                    );
                }
            }
            checked += 1;
        }
        assert!(checked >= 18 * 3, "fixture covers every 3.7 effect");
    }

    #[test]
    fn every_mode_animates_except_static_ones_and_sizes_hold() {
        let s = Style::new([0, 0xd7, 0xcf]);
        for (mode, name) in MODES.iter().enumerate() {
            for n in [1, 19, 48, 256] {
                assert_eq!(frame(mode, n, 0., &s).len(), n);
            }
            let moves = frame(mode, 48, 0., &s) != frame(mode, 48, 1.3, &s);
            assert_eq!(moves, !matches!(*name, "Gradient" | "Solid"), "{name}");
        }
        assert_eq!(frame(SOLID, 3, 9., &s), vec![[0, 0xd7, 0xcf]; 3]);
        assert!(frame(0, 0, 0., &s).is_empty());
    }

    fn mode(name: &str) -> usize {
        MODES.iter().position(|m| *m == name).unwrap()
    }

    #[test]
    fn one_color_effects_only_change_brightness() {
        let mut s = Style::new([0, 0, 200]);
        s.stops = 1;
        for name in ["Ripple", "Comet", "Orbit", "Sparkle"] {
            for c in frame(mode(name), 24, 0.7, &s) {
                assert_eq!([c[0], c[1]], [0, 0], "{name} leaked another hue: {c:?}");
            }
        }
    }

    #[test]
    fn extra_stops_reach_every_user_color() {
        let mut s = Style::new([255, 0, 0]);
        s.middle = [[0, 255, 0], [0, 0, 255]];
        s.last = [255, 255, 255];
        for stops in [3u8, 4] {
            s.stops = stops;
            assert_eq!(s.palette().len(), stops as usize);
            let ring = frame(mode("Gradient"), 96, 0., &s);
            for want in s.palette() {
                let near = ring
                    .iter()
                    .any(|c| (0..3).all(|i| c[i].abs_diff(want[i]) <= 12));
                assert!(near, "{stops} stops: missing {want:?}");
            }
        }
        // Two stops stay the 3.7 blend.
        s.stops = 2;
        let two = frame(mode("Gradient"), 8, 0., &s);
        let legacy = Style {
            middle: [[9, 9, 9]; 2],
            ..s
        };
        assert_eq!(two, frame(mode("Gradient"), 8, 0., &legacy));
    }

    #[test]
    fn breathing_with_three_colors_takes_turns() {
        let mut s = Style::new([255, 0, 0]);
        s.middle[0] = [0, 255, 0];
        s.last = [0, 0, 255];
        s.stops = 3;
        s.rate = 40.; // one breath per second
        let peaks: Vec<[u8; 3]> = (0..4)
            .map(|k| frame(mode("Breathing"), 1, k as f64, &s)[0])
            .collect();
        assert_eq!(
            peaks,
            vec![[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 0, 0]]
        );
    }
}
