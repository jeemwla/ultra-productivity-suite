//! Native, double-buffered controls. Nothing runs between input events.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::{
    Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
    Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
    Shell::{DefSubclassProc, SetWindowSubclass},
};
const CANVAS: u32 = 0xf4f6fb;
const RAIL: u32 = 0x111b32;
const INK: u32 = 0x182544;
const MUTED: u32 = 0x536584;
const ACCENT: u32 = 0x514fe4;
const TIMER: usize = 9321;
thread_local! {
    static DPI:Cell<i32>=const{Cell::new(96)};
    static HUB:Cell<bool>=const{Cell::new(false)};
    static ACTIVE:Cell<i32>=const{Cell::new(NAV)};
    static HOT:Cell<HWND>=const{Cell::new(null_mut())};
    static CONTRAST:Cell<bool>=const{Cell::new(false)};
}
pub fn configure(dpi: i32, app: App) {
    DPI.set(dpi);
    HUB.set(app == App::Suite);
    unsafe {
        contrast();
    }
}
unsafe fn contrast() {
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as _,
        ..Default::default()
    };
    SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        hc.cbSize,
        (&mut hc as *mut HIGHCONTRASTW).cast(),
        0,
    );
    CONTRAST.set(hc.dwFlags & HCF_HIGHCONTRASTON != 0);
}
fn px(v: i32) -> i32 {
    (v * DPI.get() + 48) / 96
}
fn color(v: u32) -> u32 {
    v.swap_bytes() >> 8
}
fn blend(a: u32, b: u32, t: u32) -> u32 {
    let mut out = 0;
    for n in [0, 8, 16] {
        out |= ((((a >> n) & 255) * (100 - t) + ((b >> n) & 255) * t) / 100) << n;
    }
    out
}
unsafe fn text(dc: HDC, s: &str, mut r: RECT, size: i32, weight: i32, c: u32, align: u32) {
    let font = CreateFontW(
        -px(size),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w("Segoe UI").as_ptr(),
    );
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color(c));
    DrawTextW(
        dc,
        w(s).as_ptr(),
        -1,
        &mut r,
        DT_NOPREFIX | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | align,
    );
    SelectObject(dc, old);
    DeleteObject(font);
}
fn bounds(x: i32, y: i32, r: i32, b: i32) -> RECT {
    RECT {
        left: px(x),
        top: px(y),
        right: px(r),
        bottom: px(b),
    }
}
unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    SetDCBrushColor(dc, color(c));
    FillRect(dc, &r, GetStockObject(DC_BRUSH) as _);
}
unsafe fn rounded(dc: HDC, r: RECT, radius: i32, bg: u32, edge: u32) {
    let old = SelectObject(dc, GetStockObject(DC_BRUSH));
    let pen = SelectObject(dc, GetStockObject(DC_PEN));
    SetDCBrushColor(dc, color(bg));
    SetDCPenColor(dc, color(edge));
    RoundRect(
        dc,
        r.left,
        r.top,
        r.right,
        r.bottom,
        px(2 * radius),
        px(2 * radius),
    );
    SelectObject(dc, old);
    SelectObject(dc, pen);
}
unsafe fn icon(dc: HDC, id: usize, x: i32, y: i32, size: i32) {
    let n = px(size);
    let h = LoadImageW(
        GetModuleHandleW(null()),
        id as _,
        IMAGE_ICON,
        n,
        n,
        LR_SHARED,
    );
    if !h.is_null() {
        DrawIconEx(dc, px(x), px(y), h, n, n, 0, null_mut(), DI_NORMAL);
    }
}
unsafe fn backdrop(h: HWND, dc: HDC) {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let rail = HUB.get() && GetAncestor(h, GA_ROOT) == h;
    fill(dc, r, if rail { RAIL } else { CANVAS });
    if !rail {
        return;
    }
    icon(dc, 1, 19, 25, 42);
    text(
        dc,
        "Ultra Suite",
        bounds(70, 24, 201, 66),
        21,
        650,
        0xffffff,
        DT_LEFT,
    );
    text(
        dc,
        "WORKSPACE",
        bounds(25, 86, 195, 112),
        12,
        600,
        0x9caed0,
        DT_LEFT,
    );
    fill(dc, bounds(20, 512, 184, 513), 0x2e405f);
    rounded(dc, bounds(23, 539, 32, 548), 5, 0x51e5bc, 0x51e5bc);
    text(
        dc,
        "Local session",
        bounds(43, 527, 195, 560),
        14,
        600,
        0xdbe6ff,
        DT_LEFT,
    );
    text(
        dc,
        env!("CARGO_PKG_VERSION"),
        bounds(23, 563, 195, 591),
        13,
        400,
        0xa6b6d5,
        DT_LEFT,
    );
}
unsafe fn banner(dc: HDC, r: RECT, progress: f64) {
    let clip = CreateRoundRectRgn(0, 0, r.right + 1, r.bottom + 1, px(32), px(32));
    SelectClipRgn(dc, clip);
    DeleteObject(clip);
    for x in 0..r.right {
        let c = blend(0x222356, 0x524be6, (x * 100 / r.right) as u32);
        fill(
            dc,
            RECT {
                left: x,
                right: x + 1,
                ..r
            },
            c,
        );
    }
    let pen = SelectObject(dc, GetStockObject(DC_PEN));
    for j in 0..42 {
        let f = j as f64 / 41.;
        SetDCPenColor(dc, color(blend(0x5c57e8, 0x81e9fa, (100. * f) as u32)));
        let mut pts = [POINT::default(); 121];
        for (i, p) in pts.iter_mut().enumerate() {
            let u = i as f64 / 120.;
            p.x = px(353) + (u * f64::from(px(336))) as i32;
            let intro = (1.0 - progress).powi(3);
            p.y = ((132.0 - 75. * u
                + 52. * (u * 6.3 - 0.5 + 1.7 * f + intro * 1.2).sin()
                + (f - 0.5) * 90.
                + 90. * (1. - u).powi(8))
                * f64::from(DPI.get())
                / 96.) as i32;
        }
        Polyline(dc, pts.as_ptr(), pts.len() as i32);
    }
    SelectObject(dc, pen);
    text(
        dc,
        "Overview",
        bounds(26, 16, 340, 66),
        32,
        650,
        0xffffff,
        0,
    );
    text(
        dc,
        "Choose a tool to get started.",
        bounds(28, 66, 364, 94),
        17,
        450,
        0xe8ebff,
        0,
    );
    text(
        dc,
        "Your work stays open as you switch tabs.",
        bounds(28, 92, 370, 120),
        14,
        400,
        0xc4ccef,
        0,
    );
}
unsafe fn draw(d: &DRAWITEMSTRUCT) {
    let id = d.CtlID as i32;
    let h = d.hwndItem;
    let mut r = d.rcItem;
    let focused = d.itemState & ODS_FOCUS != 0 && d.itemState & ODS_NOFOCUSRECT == 0;
    if d.CtlType == ODT_LISTBOX {
        let dc = d.hDC;
        let chosen = d.itemState & ODS_SELECTED != 0;
        fill(
            dc,
            r,
            if chosen {
                0xdddfff
            } else if d.itemID.is_multiple_of(2) {
                0xffffff
            } else {
                0xf0f3f9
            },
        );
        if d.itemID != u32::MAX {
            let len = SendMessageW(h, LB_GETTEXTLEN, d.itemID as _, 0);
            if (0..=4096).contains(&len) {
                let mut buf = vec![0u16; len as usize + 1];
                SendMessageW(h, LB_GETTEXT, d.itemID as _, buf.as_mut_ptr() as _);
                let label = String::from_utf16_lossy(&buf[..len as usize]);
                r.left += px(12);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, color(if chosen { 0x302db2 } else { INK }));
                DrawTextW(
                    dc,
                    w(&label).as_ptr(),
                    -1,
                    &mut r,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                );
            }
        }
        if focused {
            DrawFocusRect(dc, &r);
        }
        return;
    }
    let dc = CreateCompatibleDC(d.hDC);
    let bitmap = CreateCompatibleBitmap(d.hDC, r.right, r.bottom);
    if dc.is_null() || bitmap.is_null() {
        if !dc.is_null() {
            DeleteDC(dc);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        return;
    }
    let old = SelectObject(dc, bitmap);
    let mut buf = [0u16; 256];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), 256);
    let title = String::from_utf16_lossy(&buf[..n as usize]);
    let nav = HUB.get() && GetParent(h) == GetAncestor(h, GA_ROOT) && (100..104).contains(&id);
    let hover = GetWindowLongPtrW(h, GWLP_USERDATA).clamp(0, 100) as u32;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let disabled = d.itemState & ODS_DISABLED != 0;
    let selected = nav && ACTIVE.get() == id;
    fill(dc, r, if nav { RAIL } else { CANVAS });
    if CONTRAST.get() {
        let bg = if selected || pressed {
            COLOR_HIGHLIGHT
        } else {
            COLOR_WINDOW
        };
        let fg = if selected || pressed {
            COLOR_HIGHLIGHTTEXT
        } else {
            COLOR_WINDOWTEXT
        };
        FillRect(dc, &r, GetSysColorBrush(bg));
        FrameRect(dc, &r, GetSysColorBrush(fg));
        text(dc, &title, r, 16, 600, color(GetSysColor(fg)), DT_CENTER);
    } else if d.CtlType == ODT_STATIC {
        banner(
            dc,
            r,
            GetWindowLongPtrW(h, GWLP_USERDATA).clamp(0, 100) as f64 / 100.,
        );
    } else if nav {
        let bg = if pressed {
            0x3830bb
        } else if selected {
            ACCENT
        } else {
            blend(RAIL, 0x263654, hover)
        };
        rounded(dc, r, 10, bg, bg);
        icon(dc, (id - 99) as usize, 13, 11, 24);
        text(
            dc,
            &title,
            bounds(46, 0, 178, 46),
            15,
            if selected { 650 } else { 500 },
            if selected { 0xffffff } else { 0xcfdcf4 },
            0,
        );
    } else if (101..=103).contains(&id) {
        let i = (id - 101) as usize;
        let detail = [
            "View live hardware readings, top processes and memory lighting.",
            "Set alarms, start timers and review missed reminders.",
            "Organize open windows by app and switch between groups.",
        ][i];
        let tint = [0xe7f9f9, 0xffeef1, 0xf0ecff][i];
        let accent = [0x007f88, 0xc3294d, 0x5944d6][i];
        let pct = if pressed { 100 } else { hover };
        rounded(
            dc,
            r,
            14,
            blend(0xffffff, tint, pct),
            blend(0xdde4f0, accent, pct),
        );
        rounded(dc, bounds(17, 16, 75, 74), 14, tint, tint);
        icon(dc, i + 2, 24, 23, 44);
        text(dc, &title, bounds(94, 12, 573, 46), 20, 600, INK, 0);
        text(dc, detail, bounds(94, 44, 610, 76), 15, 400, MUTED, 0);
        let x = 612 + (pct / 22) as i32;
        rounded(dc, bounds(x, 28, x + 34, 62), 16, tint, tint);
        text(
            dc,
            "→",
            bounds(x, 25, x + 34, 61),
            21,
            600,
            accent,
            DT_CENTER,
        );
    } else {
        let primary = id == PRIMARY || id == THIRD && GetDlgCtrlID(GetParent(h)) == 202;
        let bg = if disabled {
            0xe6ebf4
        } else if pressed {
            0x3f36bc
        } else if primary {
            blend(ACCENT, 0x3931c2, hover)
        } else {
            blend(0xffffff, 0xe3e7ff, hover)
        };
        let fg = if disabled {
            0x7785a1
        } else if primary || pressed {
            0xffffff
        } else if id == FIFTH {
            0xb32140
        } else {
            INK
        };
        rounded(
            dc,
            r,
            8,
            bg,
            if primary || disabled { bg } else { 0xcdd6e8 },
        );
        text(dc, &title, r, 14, 600, fg, DT_CENTER);
    }
    if focused {
        InflateRect(&mut r, -4, -4);
        DrawFocusRect(dc, &r);
    }
    BitBlt(
        d.hDC,
        0,
        0,
        d.rcItem.right,
        d.rcItem.bottom,
        dc,
        0,
        0,
        SRCCOPY,
    );
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
}
pub unsafe fn select(h: HWND, id: i32) {
    let old = ACTIVE.replace(id);
    let hero = GetDlgItem(GetDlgItem(h, 200), 9);
    if !hero.is_null() {
        KillTimer(hero, TIMER);
        if id == NAV {
            let mut enabled: i32 = 0;
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            );
            let animate = enabled != 0 && !CONTRAST.get();
            SetWindowLongPtrW(hero, GWLP_USERDATA, if animate { 0 } else { 100 });
            if animate {
                SetTimer(hero, TIMER, 20, Some(ribbon));
            }
            InvalidateRect(hero, null(), 0);
        }
    }
    for i in [old, id] {
        let child = GetDlgItem(h, i);
        if !child.is_null() {
            InvalidateRect(child, null(), 0);
        }
    }
}
unsafe extern "system" fn ribbon(h: HWND, _: u32, id: usize, _: u32) {
    let progress = (GetWindowLongPtrW(h, GWLP_USERDATA) + 5).min(100);
    SetWindowLongPtrW(h, GWLP_USERDATA, progress);
    InvalidateRect(h, null(), 0);
    if progress == 100 || IsWindowVisible(h) == 0 || CONTRAST.get() {
        KillTimer(h, id);
    }
}
unsafe fn effect(h: HWND) {
    let mut on: i32 = 0;
    SystemParametersInfoW(
        SPI_GETCLIENTAREAANIMATION,
        0,
        (&mut on as *mut i32).cast(),
        0,
    );
    if !CONTRAST.get() && on != 0 {
        SetTimer(h, TIMER, 16, None);
    } else {
        SetWindowLongPtrW(h, GWLP_USERDATA, if HOT.get() == h { 100 } else { 0 });
        InvalidateRect(h, null(), 0);
    }
}
unsafe extern "system" fn button(
    h: HWND,
    m: u32,
    a: WPARAM,
    b: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    match m {
        WM_MOUSEMOVE if HOT.get() != h => {
            HOT.set(h);
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as _,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            effect(h);
        }
        WM_MOUSELEAVE => {
            if HOT.get() == h {
                HOT.set(null_mut());
            }
            effect(h);
        }
        WM_TIMER if a == TIMER => {
            let goal = if HOT.get() == h { 100 } else { 0 };
            let v = GetWindowLongPtrW(h, GWLP_USERDATA);
            let next = v + (goal - v).clamp(-16, 16);
            SetWindowLongPtrW(h, GWLP_USERDATA, next);
            InvalidateRect(h, null(), 0);
            if next == goal {
                KillTimer(h, TIMER);
            }
            return 0;
        }
        WM_NCDESTROY => {
            if HOT.get() == h {
                HOT.set(null_mut());
            }
            KillTimer(h, TIMER);
        }
        _ => (),
    }
    DefSubclassProc(h, m, a, b)
}
pub unsafe fn watch(h: HWND) {
    SetWindowSubclass(h, Some(button), 1, 0);
}
pub unsafe fn handle(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> Option<LRESULT> {
    match m {
        WM_SETTINGCHANGE => {
            contrast();
            None
        }
        WM_ERASEBKGND if !CONTRAST.get() => {
            backdrop(h, a as HDC);
            Some(1)
        }
        WM_DRAWITEM if b != 0 => {
            let d = &*(b as *const DRAWITEMSTRUCT);
            if matches!(d.CtlType, ODT_STATIC | ODT_BUTTON | ODT_LISTBOX) {
                draw(d);
                Some(1)
            } else {
                None
            }
        }
        WM_MEASUREITEM if b != 0 => {
            let d = &mut *(b as *mut MEASUREITEMSTRUCT);
            d.itemHeight = px(29) as u32;
            Some(1)
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX
            if !CONTRAST.get() =>
        {
            let dc = a as HDC;
            let id = GetDlgCtrlID(b as HWND);
            let bg = if m == WM_CTLCOLOREDIT || m == WM_CTLCOLORLISTBOX {
                0xffffff
            } else {
                CANVAS
            };
            SetDCBrushColor(dc, color(bg));
            SetBkColor(dc, color(bg));
            SetTextColor(
                dc,
                color(if id == STATUS || id == 8 {
                    MUTED
                } else if id == 4 && GetDlgCtrlID(h) == 200 {
                    ACCENT
                } else {
                    INK
                }),
            );
            Some(GetStockObject(DC_BRUSH) as _)
        }
        _ => None,
    }
}
