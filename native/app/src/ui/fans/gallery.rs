//! Effect gallery: three category pills over a 4 x 2 grid of tiles. Each tile shows
//! the effect name and a strip of the colors it would draw with the current palette.
use super::kit::{self, *};
use super::*;
use std::cell::Cell;

const CLASS: &str = "UltraSuite.EffectGallery";
#[derive(Clone, Copy, PartialEq)]
enum Hit {
    Category(usize),
    Effect(usize),
}
thread_local! {
    static MODE: Cell<usize> = Cell::new(catalog::index("Ripple"));
    static SHOWN: Cell<usize> = const { Cell::new(1) };
    static HOT: Cell<Option<Hit>> = const { Cell::new(None) };
    static LOOK: Cell<Option<Style>> = const { Cell::new(None) };
}

pub(super) fn mode() -> usize {
    MODE.get()
}
pub(super) fn build(w: &Window) {
    unsafe {
        kit::register(CLASS, Some(proc), IDC_HAND);
        kit::create(w, CLASS, FAN_MODE, MODES[mode()]);
    }
}
/// Repaint the tile strips with the user's current colors.
pub(super) fn restyle(w: &Window, style: Style) {
    if LOOK.replace(Some(style)) != Some(style) {
        unsafe {
            kit::redraw(w.child(FAN_MODE));
        }
    }
}
unsafe fn choose(h: HWND, m: usize) {
    SHOWN.set(catalog::info(m).category);
    if MODE.replace(m) != m {
        kit::retitle(h, MODES[m]);
        kit::notify(h);
    }
    InvalidateRect(h, null(), 0);
}

struct Geometry {
    pills: Vec<RECT>,
    tiles: Vec<(usize, RECT)>,
}
fn geometry(h: HWND, width: i32, height: i32) -> Geometry {
    let s = |n| kit::scale(h, n);
    let gap = s(6);
    let pill_h = s(28);
    let pill_w = ((width - 2 * gap) / 3).min(s(112));
    let pills = (0..3)
        .map(|i| kit::rect(i * (pill_w + gap), 0, i * (pill_w + gap) + pill_w, pill_h))
        .collect();
    let top = pill_h + s(8);
    let tile_w = (width - 3 * gap) / 4;
    let tile_h = (height - top - gap) / 2;
    let tiles = catalog::members(SHOWN.get())
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let (col, row) = (i as i32 % 4, i as i32 / 4);
            let x = col * (tile_w + gap);
            let y = top + row * (tile_h + gap);
            (m, kit::rect(x, y, x + tile_w, y + tile_h))
        })
        .collect();
    Geometry { pills, tiles }
}
unsafe fn hit(h: HWND, at: (i32, i32)) -> Option<Hit> {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let g = geometry(h, r.right, r.bottom);
    if let Some(i) = g.pills.iter().position(|p| kit::inside(p, at)) {
        return Some(Hit::Category(i));
    }
    g.tiles
        .iter()
        .find(|(_, t)| kit::inside(t, at))
        .map(|(m, _)| Hit::Effect(*m))
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            kit::buffered(h, |dc, r| paint(h, dc, r));
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(h);
            match hit(h, kit::point(lp)) {
                Some(Hit::Category(i)) => {
                    SHOWN.set(i);
                    InvalidateRect(h, null(), 0);
                }
                Some(Hit::Effect(m)) => choose(h, m),
                None => (),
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
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
            match wp as u16 {
                VK_RIGHT | VK_DOWN => choose(h, catalog::step(mode(), true)),
                VK_LEFT | VK_UP => choose(h, catalog::step(mode(), false)),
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
    let g = geometry(h, r.right, r.bottom);
    let selected = mode();
    let home = catalog::info(selected).category;
    let hot = HOT.get();
    for (i, p) in g.pills.iter().enumerate() {
        let on = SHOWN.get() == i;
        let lit = hot == Some(Hit::Category(i));
        let bg = if on {
            MINT
        } else if lit {
            blend(PANEL, 0x263f58, 70)
        } else {
            PANEL
        };
        kit::round(dc, *p, s(14), bg, if on { MINT } else { EDGE });
        style::text(
            dc,
            catalog::CATEGORIES[i],
            *p,
            13,
            600,
            if on { RAIL } else { INK },
            DT_CENTER,
        );
        if !on && home == i {
            kit::disc(
                dc,
                p.right - s(12),
                (p.top + p.bottom) / 2,
                s(3),
                MINT,
                MINT,
            );
        }
    }
    let mut look = LOOK.get().unwrap_or_else(|| Style::new([0x39, 0xa8, 0xff]));
    look.light = 100.;
    for (m, t) in &g.tiles {
        let on = *m == selected;
        let lit = hot == Some(Hit::Effect(*m));
        let bg = if on {
            blend(PANEL, MINT, 16)
        } else if lit {
            blend(PANEL, 0x263f58, 70)
        } else {
            PANEL
        };
        let edge = if on {
            MINT
        } else if lit {
            blend(EDGE, MINT, 35)
        } else {
            EDGE
        };
        kit::round(dc, *t, s(9), bg, edge);
        let name = kit::rect(
            t.left + s(10),
            t.top + s(2),
            t.right - s(6),
            t.bottom - s(12),
        );
        // Narrow windows: a slightly smaller face keeps names like Northern lights whole.
        let face = if layout::logical(t.right - t.left) < 104 {
            12
        } else {
            13
        };
        style::text(dc, MODES[*m], name, face, 600, INK, 0);
        // Effect thumbnail: the colors this effect would draw right now.
        let strip = kit::rect(
            t.left + s(10),
            t.bottom - s(11),
            t.right - s(10),
            t.bottom - s(6),
        );
        let colors = thumbnail(*m, &look);
        let span = (strip.right - strip.left).max(1);
        for (i, c) in colors.iter().enumerate() {
            let a = strip.left + span * i as i32 / colors.len() as i32;
            let b = strip.left + span * (i as i32 + 1) / colors.len() as i32;
            kit::fill(dc, kit::rect(a, strip.top, b, strip.bottom), kit::hex(*c));
        }
    }
    if GetFocus() == h {
        if let Some((_, t)) = g.tiles.iter().find(|(m, _)| *m == selected) {
            let mut f = *t;
            InflateRect(&mut f, -s(3), -s(3));
            SetDCBrushColor(dc, kit::cref(0xabb4ff));
            FrameRect(dc, &f, GetStockObject(DC_BRUSH) as _);
        }
    }
}
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus;

/// The brightest each LED gets over a few moments: a moving comet becomes a strip
/// of the colors it sweeps through instead of one dot on black.
fn thumbnail(mode: usize, look: &Style) -> Vec<[u8; 3]> {
    let mut out = vec![[0u8; 3]; 24];
    for k in 0..8 {
        for (o, c) in out
            .iter_mut()
            .zip(effects::frame(mode, 24, k as f64 * 0.65, look))
        {
            if u32::from(c[0]) + u32::from(c[1]) + u32::from(c[2])
                > u32::from(o[0]) + u32::from(o[1]) + u32::from(o[2])
            {
                *o = c;
            }
        }
    }
    out
}
