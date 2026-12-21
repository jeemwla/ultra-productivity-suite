//! Native, double-buffered controls. Nothing runs between input events.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::{
    Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
    Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT},
    Shell::{DefSubclassProc, SetWindowSubclass},
};
const CANVAS: u32 = 0x101526;
const RAIL: u32 = 0x090e1c;
const PANEL: u32 = 0x19223a;
const EDGE: u32 = 0x354461;
const INK: u32 = 0xf0f3ff;
const MUTED: u32 = 0xb0bfd9;
const ACCENT: u32 = 0xabb4ff;
const MINT: u32 = 0x57ead2;
const CORAL: u32 = 0xff9688;
const VIOLET: u32 = 0xc0acff;
fn accent(app: App) -> u32 {
    match app {
        App::Suite => ACCENT,
        App::Sentinel => MINT,
        App::Alarm => CORAL,
        App::Dock => VIOLET,
    }
}
fn index(i: usize) -> u32 {
    [ACCENT, MINT, CORAL, VIOLET][i.min(3)]
}
pub fn is_toggle(id: i32) -> bool {
    matches!(id, CHECK | MATH) || (DAYS..DAYS + 7).contains(&id)
}
const PROPERTY: &[u16] = &[85, 108, 116, 114, 97, 67, 104, 101, 99, 107, 0];
const LEVEL: &[u16] = &[85, 108, 116, 114, 97, 76, 101, 118, 101, 108, 0];
fn chip(id: i32) -> bool {
    matches!(id, TEMPO | SIZE | REVERSE | DIM | CHAIN)
}
/// Remember which of `count` steps an option chip is on, for its level dots.
pub unsafe fn level(h: HWND, level: usize, count: usize) {
    let packed = ((count.min(255) << 8) | level.min(255)) + 1;
    if GetPropW(h, LEVEL.as_ptr()) as usize != packed {
        SetPropW(h, LEVEL.as_ptr(), packed as _);
        InvalidateRect(h, null(), 0);
    }
}
pub unsafe fn checked(h: HWND) -> bool {
    !GetPropW(h, PROPERTY.as_ptr()).is_null()
}
pub unsafe fn toggle(h: HWND) {
    if checked(h) {
        RemovePropW(h, PROPERTY.as_ptr());
    } else {
        SetPropW(h, PROPERTY.as_ptr(), 1usize as _);
    }
    effect(h);
    InvalidateRect(h, null(), 0);
}
pub unsafe fn caption(h: HWND) {
    use windows_sys::Win32::Graphics::Dwm::*;
    let dark = u32::from(!CONTRAST.get());
    let _ = DwmSetWindowAttribute(
        h,
        DWMWA_USE_IMMERSIVE_DARK_MODE as _,
        (&dark as *const u32).cast(),
        4,
    );
    if dark != 0 {
        for (k, v) in [(35u32, RAIL), (34, EDGE), (36, INK)] {
            let c = color(v);
            let _ = DwmSetWindowAttribute(h, k, (&c as *const u32).cast(), 4);
        }
    }
}
pub unsafe fn field(h: HWND, edit: bool) {
    if !edit {
        SetWindowSubclass(h, Some(empty_list), 3, 0);
    }
    SetWindowTheme(h, w("DarkMode_Explorer").as_ptr(), null());
    if edit {
        SetWindowSubclass(h, Some(entry), 2, 0);
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}
unsafe extern "system" fn empty_list(
    h: HWND,
    m: u32,
    a: WPARAM,
    b: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    let result = DefSubclassProc(h, m, a, b);
    if m == WM_PAINT && !CONTRAST.get() && SendMessageW(h, LB_GETCOUNT, 0, 0) == 0 {
        let dc = GetDC(h);
        if !dc.is_null() {
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let description = match (layout::kind(GetParent(h)), GetDlgCtrlID(h)) {
                (App::Alarm, _) => "No reminders in this list",
                (App::Sentinel, MODULES) => "No memory selected. Fan lighting works independently.",
                (App::Dock, _) => "Open a window to see it here.",
                _ => "Waiting for readings...",
            };
            text(dc, description, r, 15, 450, MUTED, DT_CENTER);
            ReleaseDC(h, dc);
        }
    }
    result
}
unsafe extern "system" fn entry(
    h: HWND,
    m: u32,
    a: WPARAM,
    b: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if !CONTRAST.get() {
        match m {
            WM_NCCALCSIZE if b != 0 => {
                let r = &mut *(b as *mut RECT);
                let gap = ((r.bottom - r.top - px(21)) / 2).max(0);
                InflateRect(r, -px(3), -gap);
                return 0;
            }
            WM_NCPAINT => {
                let dc = GetWindowDC(h);
                if !dc.is_null() {
                    let mut r = RECT::default();
                    GetWindowRect(h, &mut r);
                    let (x, y) = (r.left, r.top);
                    OffsetRect(&mut r, -x, -y);
                    let mut inner = RECT::default();
                    GetClientRect(h, &mut inner);
                    let mut pt = POINT::default();
                    ClientToScreen(h, &mut pt);
                    OffsetRect(&mut inner, pt.x - x, pt.y - y);
                    ExcludeClipRect(dc, inner.left, inner.top, inner.right, inner.bottom);
                    fill(dc, r, CANVAS);
                    let focus = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == h;
                    rounded(
                        dc,
                        r,
                        8,
                        PANEL,
                        if focus {
                            accent(layout::kind(GetParent(h)))
                        } else {
                            EDGE
                        },
                    );
                    ReleaseDC(h, dc);
                }
                return 0;
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                let result = DefSubclassProc(h, m, a, b);
                RedrawWindow(h, null(), null_mut(), RDW_FRAME | RDW_INVALIDATE);
                return result;
            }
            _ => (),
        }
    }
    DefSubclassProc(h, m, a, b)
}

const TIMER: usize = 9321;
#[test]
fn dark_text_contrast() {
    fn luminance(c: u32) -> f64 {
        let channel = |shift: u32| {
            let v = f64::from((c >> shift) & 255) / 255.;
            if v < 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }
    for fg in [INK, MUTED, ACCENT, MINT, CORAL, VIOLET] {
        for bg in [CANVAS, RAIL, PANEL] {
            assert!((luminance(fg) + 0.05) / (luminance(bg) + 0.05) >= 4.5);
        }
    }
}
thread_local! {
    static DPI:Cell<i32>=const{Cell::new(96)};

    static ACTIVE:Cell<i32>=const{Cell::new(NAV)};
    static HOT:Cell<HWND>=const{Cell::new(null_mut())};
    static CONTRAST:Cell<bool>=const{Cell::new(false)};
}
pub fn configure(dpi: i32, app: App) {
    DPI.set(dpi);
    let _ = app;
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
pub(super) unsafe fn text(
    dc: HDC,
    s: &str,
    mut r: RECT,
    size: i32,
    weight: i32,
    c: u32,
    align: u32,
) {
    thread_local! {static CACHE:std::cell::RefCell<std::collections::HashMap<(i32,i32),HFONT>>=std::cell::RefCell::new(std::collections::HashMap::new());}
    let font = CACHE.with_borrow_mut(|fonts| {
        *fonts.entry((px(size), weight)).or_insert_with(|| {
            CreateFontW(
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
            )
        })
    });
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
}
pub(super) fn bounds(x: i32, y: i32, r: i32, b: i32) -> RECT {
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
    fill(dc, r, CANVAS);
}
unsafe fn banner(dc: HDC, r: RECT, progress: f64) {
    let clip = CreateRoundRectRgn(0, 0, r.right + 1, r.bottom + 1, px(32), px(32));
    SelectClipRgn(dc, clip);
    DeleteObject(clip);
    let vertices = [
        TRIVERTEX {
            x: 0,
            y: 0,
            Red: 0x1b00,
            Green: 0x2500,
            Blue: 0x5000,
            Alpha: 0xffff,
        },
        TRIVERTEX {
            x: r.right,
            y: r.bottom,
            Red: 0x4500,
            Green: 0x3900,
            Blue: 0xb300,
            Alpha: 0xffff,
        },
    ];
    let span = GRADIENT_RECT {
        UpperLeft: 0,
        LowerRight: 1,
    };
    GradientFill(
        dc,
        vertices.as_ptr(),
        2,
        (&span as *const GRADIENT_RECT).cast(),
        1,
        GRADIENT_FILL_RECT_H,
    );
    let pen = SelectObject(dc, GetStockObject(DC_PEN));
    for j in 0..42 {
        let f = j as f64 / 41.;
        SetDCPenColor(dc, color(blend(0x5c57e8, 0x81e9fa, (100. * f) as u32)));
        let mut pts = [POINT::default(); 121];
        for (i, p) in pts.iter_mut().enumerate() {
            let u = i as f64 / 120.;
            p.x = px(354) + (u * f64::from(r.right - px(350))) as i32;
            let intro = (1.0 - progress).powi(3);
            p.y = ((132.0 - 75. * u
                + 52. * (u * 6.3 - 0.5 + 1.7 * f + intro * 1.2).sin()
                + (f - 0.5) * 90.
                + 90. * (1. - u).powi(8))
                * f64::from(r.bottom)
                / 138.) as i32;
        }
        Polyline(dc, pts.as_ptr(), pts.len() as i32);
    }
    SelectObject(dc, pen);
    let y = (layout::logical(r.bottom) - 84) / 2;
    icon(dc, 1, 24, y + 11, 58);
    text(
        dc,
        "Ultra Productivity Suite",
        bounds(93, y, 462, y + 49),
        28,
        650,
        INK,
        0,
    );
    text(
        dc,
        "Live overview   /   This PC",
        bounds(95, y + 45, 425, y + 76),
        16,
        450,
        0xd8e5ff,
        0,
    );
}
fn lines(title: &str) -> Vec<&str> {
    title.lines().collect()
}
unsafe fn metric(dc: HDC, r: RECT, id: i32, title: &str) {
    let data = lines(title);
    let field = |i: usize| data.get(i).copied().unwrap_or("");
    let w = layout::logical(r.right);
    let h = layout::logical(r.bottom);
    let a = [MINT, ACCENT, VIOLET, 0x73cafa, 0xffbd83, 0x91eabb][(id - METRIC) as usize];
    let ink = if field(1) == "Unavailable" {
        MUTED
    } else {
        INK
    };
    rounded(dc, r, 15, blend(PANEL, a, 4), blend(PANEL, a, 21));
    let y = (h - 128) / 2;
    text(dc, field(0), bounds(17, y, w - 10, y + 27), 15, 600, a, 0);
    let size = if field(1).len() > 10 {
        23
    } else if w < 240 {
        28
    } else {
        34
    };
    text(
        dc,
        field(1),
        bounds(16, y + 28, w - 8, y + 74),
        size,
        650,
        ink,
        0,
    );
    text(
        dc,
        field(2),
        bounds(17, y + 79, w - 10, y + 104),
        14,
        400,
        MUTED,
        0,
    );
    if let Ok(p @ 0..=100) = field(3).parse::<i32>() {
        rounded(dc, bounds(17, y + 115, w - 17, y + 121), 3, EDGE, EDGE);
        if p > 0 {
            rounded(
                dc,
                bounds(17, y + 115, 17 + (w - 34) * p / 100, y + 121),
                3,
                a,
                a,
            );
        }
    }
}

unsafe fn draw_lights(dc: HDC, r: RECT) {
    let width = layout::logical(r.right);
    let height = layout::logical(r.bottom);
    let [red, green, blue] = studio::shown_rgb();
    let tint = u32::from_be_bytes([0, red, green, blue]);
    let pair = ram::active() || studio::target() == RAM_TAB;
    rounded(dc, r, 16, RAIL, EDGE);
    let mid = height / 2;
    let phase = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
        * 1.8;
    let count = if pair { 2 } else { 1 };
    let size = (height / 5).clamp(32, 60);
    for i in 0..count {
        let tint = if pair {
            let c = studio::pair()[i as usize];
            u32::from_be_bytes([0, c[0], c[1], c[2]])
        } else {
            tint
        };
        let y = mid + (2 * i - count + 1) * (size + 12) / 2 - size / 2;
        rounded(
            dc,
            bounds(20, y, width - 20, y + size),
            10,
            blend(PANEL, tint, 15),
            blend(EDGE, tint, 30),
        );
        for j in 0..10 {
            let x = 26 + j * (width - 52) / 10;
            let end = 26 + (j + 1) * (width - 52) / 10;
            let pulse = ((phase - j as f64 * 0.5).cos() + 1.) * 4.;
            rounded(
                dc,
                bounds(x, y + 5, end - 1, y + size / 2),
                4,
                blend(tint, INK, pulse as u32),
                tint,
            );
            if pair {
                fill(
                    dc,
                    bounds(x + 3, y + size - 5, end - 3, y + size - 2),
                    0xb69c66,
                );
            }
        }
    }
    text(
        dc,
        if pair {
            "Corsair Vengeance RGB"
        } else {
            "Device preview"
        },
        bounds(10, 6, width - 10, 38),
        17,
        600,
        INK,
        DT_CENTER,
    );
    text(
        dc,
        if pair {
            match studio::stick() {
                1 => "Memory 1   ·   Upper preview",
                2 => "Memory 2   ·   Lower preview",
                _ => "Both memory sticks",
            }
        } else {
            "Preview   ·   One solid color"
        },
        bounds(6, height - 38, width - 6, height - 6),
        14,
        450,
        MUTED,
        DT_CENTER,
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
        let app = layout::kind(GetParent(h));
        let ac = accent(app);
        let high = CONTRAST.get();
        let dark = if chosen {
            blend(PANEL, ac, 19)
        } else if d.itemID.is_multiple_of(2) {
            PANEL
        } else {
            0x161f34
        };
        let bg = if high {
            color(GetSysColor(if chosen {
                COLOR_HIGHLIGHT
            } else {
                COLOR_WINDOW
            }))
        } else {
            dark
        };
        let ink = if high {
            color(GetSysColor(if chosen {
                COLOR_HIGHLIGHTTEXT
            } else {
                COLOR_WINDOWTEXT
            }))
        } else {
            INK
        };
        fill(dc, r, bg);
        if d.itemID != u32::MAX {
            let len = SendMessageW(h, LB_GETTEXTLEN, d.itemID as _, 0);
            if (0..=4096).contains(&len) {
                let mut buf = vec![0u16; len as usize + 1];
                SendMessageW(h, LB_GETTEXT, d.itemID as _, buf.as_mut_ptr() as _);
                let label = String::from_utf16_lossy(&buf[..len as usize]);
                if chosen {
                    fill(dc, RECT { right: px(4), ..r }, ac);
                }
                r.left += px(15);
                r.right -= px(12);
                let pair = match app {
                    App::Dock => label.split_once("    /    "),
                    App::Sentinel if id == LIST => label.split_once(": "),
                    _ => None,
                };
                if let Some((key, value)) = pair {
                    let end = r.left + ((r.right - r.left) / 3).clamp(px(144), px(285));
                    text(
                        dc,
                        key,
                        RECT {
                            right: end - px(12),
                            ..r
                        },
                        14,
                        600,
                        if high { ink } else { ac },
                        0,
                    );
                    text(dc, value, RECT { left: end, ..r }, 15, 450, ink, 0);
                } else {
                    text(dc, &label, r, 15, 450, ink, 0);
                }
            }
        }
        if focused {
            SetDCBrushColor(dc, color(ACCENT));
            FrameRect(dc, &r, GetStockObject(DC_BRUSH) as _);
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
    let nav =
        matches!(id, SUMMARY | PROCESSES | SENSORS | LIGHTS | RAM_TAB..=DEVICE_TAB | BOTH..=TWO);
    let hover = GetWindowLongPtrW(h, GWLP_USERDATA).clamp(0, 100) as u32;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let disabled = d.itemState & ODS_DISABLED != 0;
    let selected = nav && (ACTIVE.get() == id || studio::selected(id));
    fill(dc, r, CANVAS);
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
    } else if d.CtlType == ODT_STATIC && id == SCENE {
        draw_lights(dc, r);
    } else if d.CtlType == ODT_STATIC && id == PREVIEW {
        rounded(dc, r, 14, RAIL, EDGE);
        fans::paint(dc, r, RAIL);
    } else if d.CtlType == ODT_STATIC && id == 86 {
        icon(
            dc,
            (nav_id(layout::kind(GetParent(h))) - NAV + 1) as usize,
            0,
            0,
            44,
        );
    } else if d.CtlType == ODT_STATIC && (METRIC..METRIC + 6).contains(&id) {
        metric(dc, r, id, &title);
    } else if d.CtlType == ODT_STATIC {
        banner(
            dc,
            r,
            GetWindowLongPtrW(h, GWLP_USERDATA).clamp(0, 100) as f64 / 100.,
        );
    } else if chip(id) {
        // Option chip: small label, the current value, and one dot per step.
        let ac = MINT;
        let bg = if disabled {
            0x1b2335
        } else if pressed {
            blend(PANEL, ac, 30)
        } else {
            blend(PANEL, 0x263f58, hover)
        };
        rounded(dc, r, 9, bg, blend(EDGE, ac, hover / 2));
        let (label, value) = title.split_once(": ").unwrap_or(("", &title));
        let width = layout::logical(r.right);
        let high = layout::logical(r.bottom);
        let packed = GetPropW(h, LEVEL.as_ptr()) as usize;
        let (count, step) = if packed == 0 {
            (0, 0)
        } else {
            ((packed - 1) >> 8, (packed - 1) & 255)
        };
        // Narrow chips keep the words and drop the dots.
        let dots = if count > 2 && width >= 112 {
            count as i32
        } else {
            0
        };
        let room = if dots > 0 { dots * 9 + 14 } else { 10 };
        let mid = high / 2;
        text(
            dc,
            label,
            bounds(12, mid - 17, width - room, mid),
            11,
            500,
            MUTED,
            0,
        );
        text(
            dc,
            value,
            bounds(12, mid - 2, width - room, mid + 17),
            14,
            600,
            INK,
            0,
        );
        for i in 0..dots {
            let x = width - room + 4 + i * 9;
            let lit = i <= step as i32;
            let old = SelectObject(dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(dc, GetStockObject(DC_PEN));
            SetDCBrushColor(dc, color(if lit { ac } else { EDGE }));
            SetDCPenColor(dc, color(if lit { ac } else { EDGE }));
            Ellipse(dc, px(x), px(mid - 3), px(x + 7), px(mid + 4));
            SelectObject(dc, old);
            SelectObject(dc, pen);
        }
    } else if nav {
        let bg = if selected {
            MINT
        } else {
            blend(PANEL, 0x263f58, hover)
        };
        rounded(dc, r, 9, bg, if selected { MINT } else { EDGE });
        text(
            dc,
            &title,
            r,
            15,
            600,
            if selected { RAIL } else { INK },
            DT_CENTER,
        );
    } else if (101..=103).contains(&id) {
        let i = (id - 101) as usize;
        let ac = index(i + 1);
        let pct = if pressed { 100 } else { hover };
        let tint = blend(PANEL, ac, 16);
        rounded(
            dc,
            r,
            16,
            blend(blend(PANEL, ac, 4), tint, pct),
            blend(blend(PANEL, ac, 24), ac, pct),
        );
        let width = layout::logical(r.right);
        let high = layout::logical(r.bottom);
        let mid = high / 2;
        let stats = lines(&title);
        rounded(dc, bounds(20, mid - 28, 76, mid + 28), 14, tint, tint);
        icon(dc, i + 2, 26, mid - 22, 44);
        text(
            dc,
            stats.first().copied().unwrap_or(""),
            bounds(94, mid - 28, 274, mid + 4),
            19,
            600,
            INK,
            0,
        );
        text(
            dc,
            "Open app  ↗",
            bounds(94, mid + 5, 275, mid + 30),
            14,
            550,
            ac,
            0,
        );
        fill(dc, bounds(269, 18, 270, high - 18), blend(PANEL, ac, 22));
        let n = stats.len().saturating_sub(1).clamp(1, 4) as i32;
        let step = if n == 4 { 23 } else { 26 };
        let start = mid - n * step / 2;
        if stats.len() < 2 {
            text(
                dc,
                "Checking…",
                bounds(295, 0, width - 30, high),
                16,
                450,
                MUTED,
                0,
            );
        }
        for (line, v) in stats.iter().skip(1).take(4).enumerate() {
            let y = start + step * line as i32;
            text(
                dc,
                v,
                bounds(294, y, width - 16, y + step),
                if line == 0 { 17 } else { 15 },
                if line == 0 { 600 } else { 450 },
                if line == 0 { ac } else { INK },
                0,
            );
        }
    } else {
        let app = layout::kind(GetParent(h));
        let ac = accent(app);
        let primary = matches!(id, FAN | RAM_PAIR | DONE)
            || (app == App::Sentinel && id == SECONDARY)
            || id == PRIMARY && app != App::Sentinel
            || id == THIRD && app == App::Alarm && !disabled;
        let on = is_toggle(id) && checked(h);
        let bg = if disabled {
            0x1b2335
        } else if pressed {
            blend(PANEL, ac, 42)
        } else if primary {
            blend(ac, INK, hover / 3)
        } else {
            blend(
                if on { blend(PANEL, ac, 19) } else { PANEL },
                blend(PANEL, ac, 32),
                hover,
            )
        };
        let fg = if disabled {
            0x94a0b9
        } else if primary && !pressed {
            RAIL
        } else if on {
            ac
        } else if id == FIFTH {
            CORAL
        } else {
            INK
        };
        rounded(
            dc,
            r,
            9,
            bg,
            if on {
                ac
            } else if primary || disabled {
                bg
            } else {
                blend(EDGE, ac, hover)
            },
        );
        let name = if on { format!("✓  {title}") } else { title };
        text(dc, &name, r, 14, 600, fg, DT_CENTER);
    }
    if focused {
        InflateRect(&mut r, -4, -4);
        SetDCBrushColor(dc, color(ACCENT));
        FrameRect(dc, &r, GetStockObject(DC_BRUSH) as _);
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
pub unsafe fn section(h: HWND, id: i32) {
    let old = ACTIVE.replace(id);
    if old == id {
        return;
    }
    for i in [old, id] {
        let child = GetDlgItem(h, i);
        if !child.is_null() {
            InvalidateRect(child, null(), 0);
        }
    }
}
pub unsafe fn start_banner(h: HWND) {
    let hero = GetDlgItem(h, 9);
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
            if checked(h) {
                RemovePropW(h, PROPERTY.as_ptr());
            }
            RemovePropW(h, LEVEL.as_ptr());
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
                PANEL
            } else {
                CANVAS
            };
            SetDCBrushColor(dc, color(bg));
            SetBkColor(dc, color(bg));
            SetTextColor(
                dc,
                color(if id == STATUS || id == 8 {
                    MUTED
                } else if id == 9 || id == 5 || (id == 4 && GetDlgCtrlID(h) == 200) {
                    accent(layout::kind(h))
                } else {
                    INK
                }),
            );
            Some(GetStockObject(DC_BRUSH) as _)
        }
        _ => None,
    }
}
