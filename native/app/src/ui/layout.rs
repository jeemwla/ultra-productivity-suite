//! Every window is sized in logical pixels. Tables grow first; buttons and text
//! remain at the user's font scale, even when maximized on a wide monitor.
use super::*;
use std::cell::Cell;
thread_local! {
    static HOST:Cell<App>=const {Cell::new(App::Suite)};
    static SCALE:Cell<i32>=const {Cell::new(96)};
    static BORDERS:Cell<(i32,i32)>=const {Cell::new((16,39))};
    static COLLAPSED:Cell<bool>=const {Cell::new(false)};
}
pub fn configure(app: App, dpi: i32, border: i32, title: i32) {
    HOST.set(app);
    SCALE.set(dpi);
    BORDERS.set((border, title));
}
pub fn px(n: i32) -> i32 {
    (n * SCALE.get() + 48) / 96
}
pub fn logical(n: i32) -> i32 {
    (n * 96 + SCALE.get() / 2) / SCALE.get()
}
pub fn rail(width: i32) -> i32 {
    if width >= 940 {
        204
    } else {
        68
    }
}
pub unsafe fn kind(w: HWND) -> App {
    if GetAncestor(w, GA_ROOT) == w {
        return HOST.get();
    }
    match GetDlgCtrlID(w) {
        201 => App::Sentinel,
        202 => App::Alarm,
        203 => App::Dock,
        _ => App::Suite,
    }
}
pub unsafe fn minimum(l: LPARAM) {
    if l == 0 {
        return;
    }
    let info = &mut *(l as *mut MINMAXINFO);
    let (bw, bh) = BORDERS.get();
    info.ptMinTrackSize = POINT {
        x: px(if HOST.get() == App::Suite { 788 } else { 720 }) + bw,
        y: px(604) + bh,
    };
}
pub fn state_changed(minimized: bool) -> bool {
    COLLAPSED.replace(minimized) != minimized
}
unsafe fn place(owner: HWND, id: i32, x: i32, y: i32, w: i32, h: i32) {
    let child = GetDlgItem(owner, id);
    if child.is_null() {
        return;
    }
    let mut current = RECT::default();
    GetWindowRect(child, &mut current);
    let mut point = POINT {
        x: current.left,
        y: current.top,
    };
    ScreenToClient(owner, &mut point);
    let size = (px(x), px(y), px(w), px(h));
    if (
        point.x,
        point.y,
        current.right - current.left,
        current.bottom - current.top,
    ) != size
    {
        SetWindowPos(
            child,
            null_mut(),
            size.0,
            size.1,
            size.2,
            size.3,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOCOPYBITS,
        );
        InvalidateRect(child, null(), 0);
    }
}
pub unsafe fn arrange(root: HWND) {
    if root.is_null() || IsIconic(root) != 0 {
        return;
    }
    let mut r = RECT::default();
    GetClientRect(root, &mut r);
    let (width, height) = (logical(r.right), logical(r.bottom));
    if width <= 0 || height <= 0 {
        return;
    }
    if HOST.get() == App::Suite {
        let left = rail(width);
        for i in 0..4 {
            place(root, NAV + i, 10, 121 + i * 56, left - 20, 46);
        }
        for i in 0..4 {
            let page = GetDlgItem(root, 200 + i);
            if page.is_null() {
                continue;
            }
            place(root, 200 + i, left, 0, width - left, height);
            controls(page, width - left, height);
        }
    } else {
        controls(root, width, height);
    }
    InvalidateRect(root, null(), 1);
}
unsafe fn controls(h: HWND, width: i32, height: i32) {
    let app = kind(h);
    let w = width.clamp(720, 1360);
    let off = (width - w) / 2;
    let height = height.max(604);
    let base = if height > 950 && app == App::Suite {
        (height - 950) / 3
    } else {
        0
    };
    let set = |id, x, y, cx, cy| place(h, id, off + x, base + y, cx, cy);
    let right = w - 26;
    if app == App::Suite {
        let wide = w >= 910;
        let hero = if wide { 194 } else { 154 };
        set(9, 26, 26, w - 52, hero);
        set(4, 28, hero + 49, 360, 24);
        let y = hero + 84;
        let end = if wide {
            let cw = (w - 84) / 3;
            let ch = (height - y - 100).clamp(200, 292);
            for i in 0..3 {
                set(101 + i, 26 + i * (cw + 16), y, cw, ch);
            }
            y + ch
        } else {
            let ch = ((height - y - 96) / 3).clamp(88, 132);
            for i in 0..3 {
                set(101 + i, 26, y + i * (ch + 12), w - 52, ch);
            }
            y + 3 * ch + 24
        };
        set(STATUS, 28, end + 15, w - 56, 48);
    } else {
        set(86, 26, 25, 44, 44);
        set(9, 82, 30, w - 302, 40);
        set(8, right - 158, 40, 158, 26);
        match app {
            App::Sentinel => {
                set(PROCESSES, 26, 87, 160, 34);
                set(4, 199, 93, w - 420, 28);
                set(CHECK, right - 185, 87, 185, 34);
                let y = height - 286;
                set(LIST, 26, 137, w - 52, y - 153);
                set(5, 26, y, w - 52, 28);
                set(MODULES, 26, y + 36, w - 52, 74);
                set(PRIMARY, 26, y + 124, 179, 40);
                set(6, 219, y + 134, 76, 25);
                set(INPUT, 295, y + 125, 115, 38);
                set(SECONDARY, 423, y + 124, right - 423, 40);
                set(FAN, 26, y + 178, 142, 39);
                set(FAN_MODE, 180, y + 178, w - 515, 39);
                set(55, right - 293, y + 188, 110, 28);
                set(FAN_COUNT, right - 181, y + 178, 67, 39);
                set(FAN_STOP, right - 102, y + 178, 102, 39);
                set(STATUS, 26, y + 229, w - 52, 51);
            }
            App::Alarm => {
                set(4, 26, 80, w - 52, 28);
                set(INPUT, 26, 116, w - 496, 36);
                set(TIME, right - 433, 116, 172, 36);
                set(PRIMARY, right - 248, 115, 115, 38);
                set(SECONDARY, right - 123, 115, 123, 38);
                set(5, 26, 174, 75, 27);
                let dw = (w - 129) / 7;
                for i in 0..7 {
                    set(DAYS + i, 103 + i * dw, 166, dw - 6, 34);
                }
                set(PHRASE, 26, 212, w - 248, 36);
                set(MATH, right - 184, 212, 184, 36);
                let y = height - 210;
                set(LIST, 26, 263, w - 52, y - 276);
                set(PROMPT, 26, y, w - 52, 43);
                set(RESPONSE, 26, y + 48, w - 464, 38);
                set(THIRD, right - 399, y + 48, 110, 38);
                set(FOURTH, right - 279, y + 48, 134, 38);
                set(FIFTH, right - 135, y + 48, 135, 38);
                let bw = (w - 76) / 3;
                for (i, id) in [PAUSE, HISTORY, ACK].iter().enumerate() {
                    set(*id, 26 + (bw + 12) * i as i32, y + 98, bw, 38);
                }
                set(STATUS, 26, y + 151, w - 52, 54);
            }
            App::Dock => {
                set(4, 26, 86, w - 52, 30);
                let y = height - 130;
                set(LIST, 26, 128, w - 52, y - 146);
                set(PRIMARY, 26, y, 110, 40);
                set(INPUT, 149, y, w - 481, 40);
                set(SECONDARY, right - 294, y, 156, 40);
                set(THIRD, right - 126, y, 126, 40);
                set(STATUS, 26, y + 58, w - 52, 60);
            }
            _ => (),
        }
    }
    InvalidateRect(h, null(), 1);
}
#[test]
fn compact_rail_reserves_a_full_tool_panel() {
    for w in 788..2500 {
        assert!(w - rail(w) >= 720);
    }
}
