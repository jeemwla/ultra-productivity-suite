//! Color circles for the selected effect. The circle count follows the effect:
//! Solid has one, motion effects take one to four, Gradient two to four, and
//! built-in scenes show their own palette instead. The wheel edits the ringed circle.
use super::kit::{self, *};
use super::*;
use std::cell::Cell;

const CLASS: &str = "UltraSuite.ColorCircles";
const SUGGEST: [[u8; 3]; 6] = [
    [0x57, 0xea, 0xd2],
    [0xff, 0x6f, 0xb5],
    [0xff, 0xc2, 0x4d],
    [0xff, 0xff, 0xff],
    [0x39, 0xa8, 0xff],
    [0x99, 0x5e, 0xff],
];
thread_local! {
    static COLORS: Cell<[[u8; 3]; 4]> = const {
        Cell::new([[0x39, 0xa8, 0xff], [0x99, 0x5e, 0xff], [0x57, 0xea, 0xd2], [0xff, 0x6f, 0xb5]])
    };
    static COUNT: Cell<usize> = const { Cell::new(2) };
    static PICK: Cell<usize> = const { Cell::new(0) };
    static HOT: Cell<Option<Hit>> = const { Cell::new(None) };
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Circle(usize),
    Add,
    Remove,
}

fn range() -> (usize, usize) {
    catalog::info(gallery::mode()).colors
}
/// Colors the current effect uses, always within its own minimum and maximum.
pub(super) fn effective() -> usize {
    let (min, max) = range();
    COUNT.get().clamp(min, max)
}
fn picked() -> usize {
    PICK.get().min(effective().saturating_sub(1))
}
pub(super) fn selected() -> Option<[u8; 3]> {
    (effective() > 0).then(|| COLORS.get()[picked()])
}
pub(super) fn build(w: &Window) {
    unsafe {
        kit::register(CLASS, Some(proc), IDC_HAND);
        kit::create(w, CLASS, SWATCHES, "");
    }
    refresh(w);
}
/// Call after the effect changes: grow to its minimum and retitle.
pub(super) fn refresh(w: &Window) {
    let (min, _) = range();
    if COUNT.get() < min {
        COUNT.set(min);
    }
    unsafe { retitle(w.child(SWATCHES)) }
}
unsafe fn retitle(h: HWND) {
    let n = effective();
    let title = if n == 0 {
        "Built-in colors".to_owned()
    } else {
        format!("{n} colors, color {} selected", picked() + 1)
    };
    kit::retitle(h, &title);
    kit::redraw(h);
}
/// The wheel changed: recolor the ringed circle. Returns whether anything changed.
pub(super) fn set_selected(w: &Window, c: [u8; 3]) -> bool {
    if effective() == 0 {
        return false;
    }
    let mut all = COLORS.get();
    let i = picked();
    if all[i] == c {
        return false;
    }
    all[i] = c;
    COLORS.set(all);
    unsafe { kit::redraw(w.child(SWATCHES)) };
    true
}
/// Copy the active colors into an effect style.
pub(super) fn apply(style: &mut Style) {
    let n = effective();
    if n == 0 {
        return;
    }
    let c = COLORS.get();
    style.stops = n as u8;
    style.first = c[0];
    style.last = c[n - 1];
    style.middle = [c[1.min(n - 1)], c[2.min(n - 1)]];
}

fn add() -> bool {
    let n = effective();
    if n >= range().1 {
        return false;
    }
    let mut all = COLORS.get();
    let fresh = SUGGEST
        .into_iter()
        .find(|s| !all[..n].contains(s))
        .unwrap_or([0xff, 0xff, 0xff]);
    all[n] = fresh;
    COLORS.set(all);
    COUNT.set(n + 1);
    PICK.set(n);
    true
}
fn remove() -> bool {
    let n = effective();
    if n <= range().0.max(1) {
        return false;
    }
    let i = picked();
    let mut all = COLORS.get();
    let total = COUNT.get();
    all[i..total].rotate_left(1);
    COLORS.set(all);
    COUNT.set(total - 1);
    PICK.set(i.saturating_sub(1));
    true
}

struct Geometry {
    diameter: i32,
    cy: i32,
    centers: Vec<i32>,
    plus: Option<i32>,
    badge: Option<(i32, i32, i32)>,
}
fn geometry(h: HWND) -> Geometry {
    let s = |n| kit::scale(h, n);
    let diameter = s(36);
    let step = diameter + s(14);
    let cy = s(30) + diameter / 2;
    let n = effective();
    let centers: Vec<i32> = (0..n as i32)
        .map(|i| s(2) + diameter / 2 + i * step)
        .collect();
    let plus = (n < range().1).then(|| s(2) + diameter / 2 + n as i32 * step);
    let badge = (n > range().0.max(1)).then(|| {
        let x = centers[picked()];
        (x + diameter * 36 / 100, cy - diameter * 36 / 100, s(9))
    });
    Geometry {
        diameter,
        cy,
        centers,
        plus,
        badge,
    }
}
fn hit(h: HWND, (x, y): (i32, i32)) -> Option<Hit> {
    let g = geometry(h);
    let near = |cx: i32, cy: i32, r: i32| (x - cx).pow(2) + (y - cy).pow(2) <= r * r;
    if let Some((bx, by, br)) = g.badge {
        if near(bx, by, br + kit::scale(h, 2)) {
            return Some(Hit::Remove);
        }
    }
    let r = g.diameter / 2 + kit::scale(h, 4);
    if let Some(i) = g.centers.iter().position(|&cx| near(cx, g.cy, r)) {
        return Some(Hit::Circle(i));
    }
    g.plus.filter(|&cx| near(cx, g.cy, r)).map(|_| Hit::Add)
}
unsafe fn act(h: HWND, what: Hit) {
    let changed = match what {
        Hit::Circle(i) => PICK.replace(i) != i,
        Hit::Add => add(),
        Hit::Remove => remove(),
    };
    if changed {
        retitle(h);
        kit::notify(h);
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    match msg {
        WM_PAINT => {
            kit::buffered(h, |dc, r| paint(h, dc, r));
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            SetFocus(h);
            if let Some(what) = hit(h, kit::point(lp)) {
                act(h, what);
            }
            0
        }
        WM_MOUSEMOVE => {
            let now = hit(h, kit::point(lp));
            if HOT.replace(now) != now {
                kit::track(h);
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            HOT.set(None);
            InvalidateRect(h, null(), 0);
            0
        }
        WM_KEYDOWN => {
            let n = effective();
            match wp as u16 {
                VK_RIGHT if n > 0 => act(h, Hit::Circle((picked() + 1) % n)),
                VK_LEFT if n > 0 => act(h, Hit::Circle((picked() + n - 1) % n)),
                VK_ADD | VK_OEM_PLUS | VK_INSERT => act(h, Hit::Add),
                VK_SUBTRACT | VK_OEM_MINUS | VK_DELETE => act(h, Hit::Remove),
                _ => return DefWindowProcW(h, msg, wp, lp),
            }
            0
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            InvalidateRect(h, null(), 0);
            0
        }
        WM_GETDLGCODE => DLGC_WANTARROWS as isize,
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

unsafe fn paint(h: HWND, dc: HDC, r: RECT) {
    let s = |n| kit::scale(h, n);
    let info = catalog::info(gallery::mode());
    let n = effective();
    if n == 0 {
        builtin(h, dc, r, info);
        return;
    }
    let (min, max) = info.colors;
    style::text(
        dc,
        "Colors",
        kit::rect(0, 0, r.right / 2, s(22)),
        14,
        600,
        INK,
        0,
    );
    let count = match (min, max) {
        (1, 1) => "One color".to_owned(),
        _ if n < max => format!("{n} of {max}   ·   + adds a color"),
        _ => format!("{n} of {max}"),
    };
    style::text(
        dc,
        &count,
        kit::rect(r.right / 3, 0, r.right, s(22)),
        13,
        450,
        MUTED,
        DT_RIGHT,
    );
    let g = geometry(h);
    let hot = HOT.get();
    let colors = COLORS.get();
    let radius = g.diameter / 2;
    for (i, &cx) in g.centers.iter().enumerate() {
        let on = i == picked();
        if on {
            kit::disc(dc, cx, g.cy, radius + s(4), INK, INK);
            kit::disc(dc, cx, g.cy, radius + s(2), CANVAS, CANVAS);
        } else if hot == Some(Hit::Circle(i)) {
            kit::disc(dc, cx, g.cy, radius + s(2), EDGE, EDGE);
        }
        let c = kit::hex(colors[i]);
        kit::disc(dc, cx, g.cy, radius, c, blend(c, INK, 18));
    }
    if let Some(cx) = g.plus {
        let lit = hot == Some(Hit::Add);
        kit::disc(
            dc,
            cx,
            g.cy,
            radius,
            if lit { blend(PANEL, MINT, 18) } else { PANEL },
            if lit { MINT } else { EDGE },
        );
        let box_ = kit::rect(
            cx - radius,
            g.cy - radius - s(1),
            cx + radius,
            g.cy + radius - s(1),
        );
        style::text(
            dc,
            "+",
            box_,
            22,
            500,
            if lit { MINT } else { MUTED },
            DT_CENTER,
        );
    }
    if let Some((bx, by, br)) = g.badge {
        let lit = hot == Some(Hit::Remove);
        kit::disc(dc, bx, by, br, if lit { 0xff9688 } else { PANEL }, EDGE);
        let box_ = kit::rect(bx - br, by - br - s(1), bx + br, by + br - s(1));
        style::text(
            dc,
            "×",
            box_,
            13,
            700,
            if lit { RAIL } else { INK },
            DT_CENTER,
        );
    }
    let y = g.cy + radius + s(8);
    style::text(
        dc,
        info.about,
        kit::rect(0, y, r.right, y + s(22)),
        13,
        450,
        MUTED,
        0,
    );
    if GetFocus() == h {
        let cx = g.centers[picked()];
        let f = kit::rect(
            cx - radius - s(7),
            g.cy - radius - s(7),
            cx + radius + s(7),
            g.cy + radius + s(7),
        );
        SetDCBrushColor(dc, kit::cref(0xabb4ff));
        FrameRect(dc, &f, GetStockObject(DC_BRUSH) as _);
    }
}

/// Built-in palette card for scenes such as Rainbow wave.
unsafe fn builtin(h: HWND, dc: HDC, r: RECT, info: catalog::Info) {
    let s = |n| kit::scale(h, n);
    kit::round(dc, r, s(14), PANEL, EDGE);
    let top = s(18);
    let pad = s(20);
    style::text(
        dc,
        "Built-in colors",
        kit::rect(pad, top, r.right - pad, top + s(26)),
        17,
        650,
        INK,
        0,
    );
    let strip = kit::rect(pad, top + s(38), r.right - pad, top + s(66));
    let mut look = Style::new([0, 0, 0]);
    look.light = 100.;
    let colors = effects::frame(gallery::mode(), 48, 0.6, &look);
    let span = (strip.right - strip.left).max(1);
    for (i, c) in colors.iter().enumerate() {
        let a = strip.left + span * i as i32 / colors.len() as i32;
        let b = strip.left + span * (i as i32 + 1) / colors.len() as i32;
        kit::fill(dc, kit::rect(a, strip.top, b, strip.bottom), kit::hex(*c));
    }
    style::text(
        dc,
        info.about,
        kit::rect(pad, top + s(78), r.right - pad, top + s(100)),
        14,
        450,
        INK,
        0,
    );
    style::text(
        dc,
        "Speed and brightness still apply.",
        kit::rect(pad, top + s(102), r.right - pad, top + s(124)),
        13,
        450,
        MUTED,
        0,
    );
    style::text(
        dc,
        "For your own colors, pick a Simple or Motion effect.",
        kit::rect(pad, top + s(124), r.right - pad, top + s(146)),
        13,
        450,
        MUTED,
        0,
    );
}
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;

#[test]
fn circles_follow_the_effect() {
    // Defaults: Ripple, two colors.
    assert_eq!(effective(), 2);
    assert!(add() && add());
    assert_eq!(effective(), 4);
    assert!(!add(), "four is the most any effect takes");
    PICK.set(1);
    assert!(remove());
    assert_eq!(effective(), 3);
    assert_eq!(picked(), 0);
    let mut s = Style::new([0; 3]);
    apply(&mut s);
    assert_eq!(s.stops, 3);
    assert_eq!(s.palette(), COLORS.get()[..3].to_vec());
    assert!(remove() && remove());
    assert!(!remove(), "at least one color stays");
}
