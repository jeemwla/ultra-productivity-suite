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
pub unsafe fn kind(_: HWND) -> App {
    HOST.get()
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
    controls(root, width, height);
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
        let hero = if height > 720 { 148 } else { 114 };
        set(9, 26, 22, w - 52, hero);
        set(4, 28, hero + 38, 460, 24);
        set(8, right - 200, hero + 38, 200, 26);
        let y = hero + 74;
        let ch = ((height - y - 86) / 3).clamp(106, 155);
        for i in 0..3 {
            set(101 + i, 26, y + i * (ch + 12), w - 52, ch);
        }
        set(STATUS, 28, y + 3 * ch + 34, w - 56, 38);
    } else {
        set(86, 26, 25, 44, 44);
        set(9, 82, 30, w - 302, 40);
        set(8, right - 200, 40, 200, 26);
        match app {
            App::Sentinel => {
                let step = (w - 252) / 4;
                for (i, id) in [SUMMARY, PROCESSES, SENSORS, LIGHTS].iter().enumerate() {
                    set(*id, 26 + i as i32 * step, 88, step - 8, 39);
                }
                set(CHECK, right - 192, 88, 192, 39);
                set(4, 27, 145, w - 54, 25);
                let cw = (w - 80) / 3;
                let ch = ((height - 256) / 2).clamp(145, 242);
                for i in 0..6 {
                    set(
                        METRIC + i,
                        26 + (i % 3) * (cw + 14),
                        181 + (i / 3) * (ch + 14),
                        cw,
                        ch,
                    );
                }
                set(LIST, 26, 178, w - 52, height - 255);
                let y = 288 + (height - 604).min(134);
                set(PREVIEW, 26, 171, w - 52, y - 180);
                let step = (w - 42) / 5;
                for (i, id) in [FIRST, LAST, SPEED, LIGHT, FAN_COUNT]
                    .into_iter()
                    .enumerate()
                {
                    let x = 26 + i as i32 * step;
                    set(FAN_LABEL + i as i32, x, y, step - 8, 23);
                    set(id, x, y + 23, step - 10, 35);
                }
                set(PREV, 26, y + 68, 44, 38);
                set(FAN_MODE, 78, y + 68, w - 511, 38);
                set(REVERSE, right - 398, y + 68, 126, 38);
                set(FAN, right - 260, y + 68, 150, 38);
                set(FAN_STOP, right - 100, y + 68, 100, 38);
                set(5, 26, y + 121, w - 248, 24);
                set(RAM_PAIR, right - 192, y + 112, 192, 34);
                set(MODULES, 26, y + 149, w - 52, height - 269 - y);
                let y = height - 112;
                set(PRIMARY, 26, y, 179, 40);
                set(6, 219, y + 10, 76, 25);
                set(INPUT, 295, y + 1, 115, 38);
                set(SECONDARY, 423, y, right - 423, 40);
                set(STATUS, 26, height - 60, w - 52, 52);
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
