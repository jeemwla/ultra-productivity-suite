//! What each effect needs from the user, so the editor shows only those controls.
//! Effect indexes match `ultra_lighting::effects::MODES`.
use ultra_lighting::effects::MODES;

pub(super) const CATEGORIES: [&str; 3] = ["Simple", "Motion", "Scenes"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Info {
    pub category: usize,
    /// Fewest and most user colors. `(0, 0)` means a built-in palette.
    pub colors: (usize, usize),
    pub moving: bool,
    pub size: bool,
    pub direction: bool,
    pub about: &'static str,
}

/// Display order inside each category. Every effect appears exactly once.
pub(super) const ORDER: [&str; 19] = [
    // Simple
    "Solid",
    "Breathing",
    "Gradient",
    "Color cycle",
    "Aurora",
    // Motion
    "Ripple",
    "Orbit",
    "Comet",
    "Twin spiral",
    "Meteor shower",
    "Pulse train",
    "Sparkle",
    // Scenes
    "Rainbow wave",
    "Prism",
    "Firelight",
    "Lava",
    "Ocean",
    "Sunrise",
    "Northern lights",
];

pub(super) fn index(name: &str) -> usize {
    MODES.iter().position(|m| *m == name).unwrap_or(0)
}

pub(super) fn info(mode: usize) -> Info {
    let (category, colors, size, direction, about) = match MODES.get(mode).copied() {
        Some("Solid") => (0, (1, 1), false, false, "One steady color on every LED."),
        Some("Breathing") => (
            0,
            (1, 4),
            false,
            false,
            "Fades in and out. With 3 or 4 colors, each breath takes the next one.",
        ),
        Some("Gradient") => (
            0,
            (2, 4),
            false,
            false,
            "A still blend from color to color.",
        ),
        Some("Color cycle") => (
            0,
            (0, 0),
            false,
            false,
            "The whole fan glides through every hue.",
        ),
        Some("Aurora") => (
            0,
            (1, 4),
            false,
            true,
            "Soft curtains of light drifting around.",
        ),
        Some("Ripple") => (
            1,
            (1, 4),
            true,
            true,
            "Waves ripple outward through your colors.",
        ),
        Some("Orbit") => (1, (1, 4), true, true, "A band of light circles the ring."),
        Some("Comet") => (1, (1, 4), true, true, "A bright head with a fading tail."),
        Some("Twin spiral") => (1, (1, 4), true, true, "Two arms chase each other."),
        Some("Meteor shower") => (1, (1, 4), true, true, "Short streaks race around the ring."),
        Some("Pulse train") => (1, (1, 4), true, true, "Three pulses travel together."),
        Some("Sparkle") => (1, (1, 4), true, false, "Random twinkles across the LEDs."),
        Some("Rainbow wave") => (2, (0, 0), false, true, "The full spectrum rolls around."),
        Some("Prism") => (
            2,
            (0, 0),
            false,
            true,
            "Bold blocks of rainbow color step around.",
        ),
        Some("Firelight") => (2, (0, 0), false, true, "Flickering embers in red and gold."),
        Some("Lava") => (2, (0, 0), false, true, "Slow molten reds and oranges."),
        Some("Ocean") => (2, (0, 0), false, true, "Deep blue and aqua swells."),
        Some("Sunrise") => (2, (0, 0), false, true, "Magenta dawn warming into gold."),
        Some("Northern lights") => (2, (0, 0), false, true, "Green and violet glows drifting."),
        _ => (0, (1, 1), false, false, "One steady color on every LED."),
    };
    Info {
        category,
        colors,
        moving: !matches!(MODES.get(mode).copied(), Some("Solid" | "Gradient") | None),
        size,
        direction,
        about,
    }
}

/// Effects of one category in display order.
pub(super) fn members(category: usize) -> Vec<usize> {
    ORDER
        .iter()
        .map(|name| index(name))
        .filter(|&m| info(m).category == category)
        .collect()
}

/// The next or previous effect in display order, crossing categories.
pub(super) fn step(mode: usize, forward: bool) -> usize {
    let at = ORDER.iter().position(|n| index(n) == mode).unwrap_or(0);
    let next = if forward {
        (at + 1) % ORDER.len()
    } else {
        (at + ORDER.len() - 1) % ORDER.len()
    };
    index(ORDER[next])
}

#[test]
fn every_effect_is_listed_once_with_sane_controls() {
    use std::collections::HashSet;
    let seen: HashSet<_> = ORDER.iter().map(|n| index(n)).collect();
    assert_eq!(seen.len(), MODES.len());
    for (mode, name) in MODES.iter().enumerate() {
        assert!(ORDER.contains(name), "{name} missing from gallery");
        let i = info(mode);
        assert!(i.colors.0 <= i.colors.1 && i.colors.1 <= 4, "{name}");
        assert!(!i.size || i.moving, "{name}: size without motion");
        assert!(
            members(i.category).len() <= 8,
            "category too full for two rows"
        );
    }
    // Built-in palettes ignore user colors; user-color effects really use them.
    for name in [
        "Rainbow wave",
        "Prism",
        "Firelight",
        "Lava",
        "Ocean",
        "Sunrise",
    ] {
        assert_eq!(info(index(name)).colors, (0, 0));
    }
    assert_eq!(info(index("Solid")).colors, (1, 1));
    assert_eq!(step(index("Ripple"), true), index("Orbit"));
    assert_eq!(step(index("Solid"), false), index("Northern lights"));
}
