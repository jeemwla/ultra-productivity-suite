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
    if ram::active() {
        set(9, 26, 20, w - 258, 42);
        set(8, right - 192, 30, 192, 28);
        set(WHEEL, 26, 90, w / 2 - 44, height - 180);
        set(SCENE, w / 2, 152, w / 2 - 26, height - 317);
        let step = (w / 2 - 14) / 3;
        for i in 0..3 {
            set(BOTH + i, w / 2 + step * i, 94, step - 10, 40);
        }
        set(DONE, w / 2, height - 133, w / 2 - 26, 44);
        set(STATUS, 26, height - 68, w - 52, 55);
        return;
    }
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
                let n = if studio::has_memory() { 3 } else { 2 };
                let tab = (w - 44) / n;
                set(FANS_TAB, 26, 144, tab - 8, 38);
                set(RAM_TAB, 26 + tab, 144, tab - 8, 38);
                set(DEVICE_TAB, 26 + (n - 1) * tab, 144, tab - 8, 38);
                let left = ((w - 68) * 43 / 100).clamp(280, 480);
                let x = 26 + left + 16;
                let width = right - x;
                let end = height - 72;
                let half = (width - 8) / 2;
                if studio::target() == FANS_TAB {
                    // Left: color circles over the wheel, or one palette card for scenes.
                    if fans::shown(WHEEL) {
                        set(SWATCHES, 26, 196, left, 96);
                        set(WHEEL, 26, 296, left, (end - 296).min(460));
                    } else {
                        set(SWATCHES, 26, 198, left, 176.min(end - 198));
                    }
                    // Right: preview, gallery, option chips, then start.
                    let start = end - 40;
                    let options = start - 48;
                    let gallery = options - 124;
                    set(PREVIEW, x, 198, width, gallery - 210);
                    set(FAN_MODE, x, gallery, width, 114);
                    let chips = fans::chips();
                    // Fill the row with up to four chips; fewer keep a natural width.
                    let n = chips.len().max(3) as i32;
                    for (i, id) in chips.iter().enumerate() {
                        let i = i as i32;
                        set(
                            *id,
                            x + (width + 8) * i / n,
                            options,
                            (width + 8) / n - 8,
                            40,
                        );
                    }
                    let chain = width * 42 / 100;
                    set(CHAIN, x, options, chain, 40);
                    set(FAN_LABEL, x + chain + 8, options, width - chain - 92, 40);
                    set(FAN_COUNT, right - 72, options + 1, 72, 38);
                    set(DETAILS, x, start, 96, 40);
                    set(FAN, x + 104, start, width - 200, 40);
                    set(FAN_STOP, right - 88, start, 88, 40);
                } else {
                    set(WHEEL, 26, 198, left, (end - 198).min(540));
                }
                for i in 0..3 {
                    set(
                        BOTH + i,
                        x + (width + 6) * i / 3,
                        198,
                        (width + 6) / 3 - 6,
                        38,
                    );
                }
                if studio::target() == RAM_TAB {
                    set(SCENE, x, 247, width, end - 305);
                } else {
                    set(SCENE, x, 198, width, (end - 198) / 2);
                }
                set(RAM_PAIR, x, end - 46, width, 44);
                let list_y = 206 + (end - 198) / 2;
                set(MODULES, x, list_y, width, end - list_y - 51);
                set(PRIMARY, x, end - 42, half, 40);
                set(SECONDARY, x + half + 8, end - 42, half, 40);
                set(STATUS, 26, height - 60, w - 52, 52);
            }
            App::Alarm => {
                set(4, 26, 80, w - 52, 28);
                set(pages::ALARM_MODE, 26, 116, 112, 38);
                set(pages::TIMER_MODE, 146, 116, 112, 38);
                set(INPUT, 26, 164, w - 500, 36);
                set(TIME, right - 435, 164, 172, 36);
                set(PRIMARY, right - 125, 163, 125, 38);
                set(SECONDARY, right - 125, 163, 125, 38);
                for (i, id) in [
                    pages::QUICK_1,
                    pages::QUICK_5,
                    pages::QUICK_10,
                    pages::QUICK_25,
                ]
                .iter()
                .enumerate()
                {
                    set(*id, 26 + i as i32 * 108, 208, 98, 34);
                }
                set(5, 26, 258, 75, 27);
                let dw = (w - 129) / 7;
                for i in 0..7 {
                    set(DAYS + i, 103 + i * dw, 250, dw - 6, 34);
                }
                set(PHRASE, 26, 296, w - 248, 36);
                set(MATH, right - 184, 296, 184, 36);
                let y = height - 210;
                set(LIST, 26, 340, w - 52, y - 353);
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
                set(4, 26, 86, w - 52, 44);
                let y = height - 145;
                set(LIST, 26, 142, w - 52, y - 160);
                set(PRIMARY, 26, y, 120, 42);
                set(INPUT, 160, y, w - 514, 42);
                set(SECONDARY, right - 334, y, 178, 42);
                set(THIRD, right - 146, y, 146, 42);
                set(STATUS, 26, y + 58, w - 52, 68);
            }
            _ => (),
        }
    }
    InvalidateRect(h, null(), 1);
}
