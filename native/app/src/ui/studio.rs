//! One physical target and one editor. Input updates the preview only until explicitly enabled.
use super::*;
use std::cell::Cell;
thread_local! {
    static TARGET:Cell<i32>=const{Cell::new(FANS_TAB)};
    static SLOT:Cell<i32>=const{Cell::new(COLOR_A)};
    static RAM:Cell<bool>=const{Cell::new(false)};
    static ADV:Cell<bool>=const{Cell::new(false)};
    static COLOR:Cell<[u8;3]>=const{Cell::new([0,0,139])};
    static OTHER:Cell<[u8;3]>=const{Cell::new([56,220,190])};
    static MEMORY:Cell<[[u8;3];2]>=const{Cell::new([[0,0,139];2])};
    static STICK:Cell<i32>=const{Cell::new(BOTH)};
}
pub fn selected(id: i32) -> bool {
    TARGET.get() == id || SLOT.get() == id || STICK.get() == id
}
pub fn has_memory() -> bool {
    RAM.get()
}
pub fn target() -> i32 {
    TARGET.get()
}
pub fn shown_rgb() -> [u8; 3] {
    COLOR.get()
}
pub fn hex(c: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}
pub fn stick() -> u8 {
    (STICK.get() - BOTH) as u8
}
pub fn pair() -> [[u8; 3]; 2] {
    MEMORY.get()
}
pub fn current() -> [u8; 3] {
    pair()[usize::from(STICK.get() == TWO)]
}
pub fn store(c: [u8; 3]) {
    let mut mem = pair();
    if STICK.get() != TWO {
        mem[0] = c;
    }
    if STICK.get() != ONE {
        mem[1] = c;
    }
    MEMORY.set(mem);
}
pub fn choose(w: &Window, id: i32) {
    STICK.set(id);
    picker::set(w, current());
    paint_color(w, current());
    unsafe {
        for i in BOTH..=TWO {
            InvalidateRect(w.child(i), null(), 0);
        }
    }
}
pub fn choices(w: &Window) {
    for (id, title) in [(BOTH, "Both"), (ONE, "Memory 1"), (TWO, "Memory 2")] {
        w.button(id, title, [0; 4]);
    }
}
pub fn build(w: &Window) {
    choices(w);
    RAM.set(ultra_lighting::corsair::pair_present());
    for (id, title) in [
        (FANS_TAB, "Fans"),
        (RAM_TAB, "Memory"),
        (DEVICE_TAB, "Other devices"),
        (COLOR_A, "Main color"),
        (COLOR_B, "Accent color"),
        (TEMPO, "Speed: steady"),
        (DETAILS, "Set LED count"),
        (DIM, "Light: full"),
    ] {
        w.button(id, title, [0; 4]);
    }
    w.control(SCENE, "STATIC", "Lighting preview", 13, [0; 4]);
    picker::build(w);
}
pub fn paint_color(w: &Window, c: [u8; 3]) {
    COLOR.set(c);
    unsafe {
        InvalidateRect(w.child(SCENE), null(), 0);
    }
}
fn fan_field() -> i32 {
    if SLOT.get() == COLOR_A {
        FIRST
    } else {
        LAST
    }
}
pub fn change(w: &Window, id: i32) {
    match id {
        RAM_TAB if RAM.get() => TARGET.set(id),
        FANS_TAB | DEVICE_TAB => TARGET.set(id),
        COLOR_A | COLOR_B => SLOT.set(id),
        DETAILS => ADV.set(!ADV.get()),
        TEMPO => {
            let (s, t) = match w.get(SPEED).as_str() {
                "4" => ("10", "steady"),
                "16" => ("4", "slow"),
                _ => ("16", "fast"),
            };
            w.set(SPEED, s);
            w.set(TEMPO, &format!("Speed: {t}"));
        }
        DIM => {
            let (s, t) = match w.get(LIGHT).as_str() {
                "35" => ("65", "medium"),
                "65" => ("100", "full"),
                _ => ("35", "soft"),
            };
            w.set(LIGHT, s);
            w.set(DIM, &format!("Light: {t}"));
        }
        WHEEL => {
            let c = picker::color(w);
            match TARGET.get() {
                RAM_TAB => store(c),
                DEVICE_TAB => OTHER.set(c),
                _ => {
                    let k = fan_field();
                    if w.get(k) != hex(c) {
                        w.set(k, &hex(c));
                    }
                    return;
                }
            }
            paint_color(w, c);
            w.set(INPUT, &hex(c));
            return;
        }
        _ => {}
    }
}
pub fn view(w: &Window, enabled: bool) {
    let t = TARGET.get();
    let fans = enabled && t == FANS_TAB;
    let memory = enabled && t == RAM_TAB;
    let other = enabled && t == DEVICE_TAB;
    unsafe {
        let show = |k, on| {
            let h = w.child(k);
            if !h.is_null() && (GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0) != on {
                ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE });
            }
        };
        for k in [4, 5, 6, INPUT, FIRST, LAST, SPEED, LIGHT] {
            show(k, false);
        }
        for k in FAN_LABEL..FAN_LABEL + 5 {
            show(k, false);
        }
        for k in [FANS_TAB, DEVICE_TAB, WHEEL] {
            show(k, enabled);
        }
        show(RAM_TAB, enabled && RAM.get());
        show(SCENE, memory || other);
        show(RAM_PAIR, memory);
        for k in BOTH..=TWO {
            show(k, memory);
        }
        for k in [MODULES, PRIMARY, SECONDARY] {
            show(k, other);
        }
        for k in [
            PREVIEW, FAN, FAN_MODE, FAN_STOP, PREV, REVERSE, COLOR_A, COLOR_B, TEMPO, DIM, DETAILS,
        ] {
            show(k, fans);
        }
        show(FAN_COUNT, fans && ADV.get());
        for k in [FANS_TAB, RAM_TAB, DEVICE_TAB, COLOR_A, COLOR_B] {
            InvalidateRect(w.child(k), null(), 0);
        }
        if !enabled {
            KillTimer(w.h, 3);
            show(4, true);
            return;
        }
        if fans {
            KillTimer(w.h, 3);
        } else {
            SetTimer(w.h, 3, 40, None);
        }
        layout::arrange(w.h);
    }
    let c = if memory {
        current()
    } else if other {
        OTHER.get()
    } else {
        rgb(&w.get(fan_field())).unwrap_or([0, 0, 0])
    };
    picker::set(w, c);
    paint_color(w, c);
    if !fans {
        w.set(INPUT, &hex(c));
    }
    if memory {
        w.status(
            "Choose Both or a single stick. Live color requests Windows approval once per session.",
        );
    }
    if other {
        w.status("Find a device, select it, then apply the color to all its lights.");
    }
}
#[test]
fn no_unverified_target() {
    RAM.set(false);
    assert!(!has_memory());
    assert_eq!(target(), FANS_TAB);
}
