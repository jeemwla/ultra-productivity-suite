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
        }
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
            c.unwrap_or_else(|| mix(a, b, q))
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
}
