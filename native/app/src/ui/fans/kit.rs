//! Shared painting for the owner-drawn lighting controls. Colors are 0xRRGGBB and
//! match `style.rs`, so the gallery and color circles sit naturally on the page.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};

pub(super) const CANVAS: u32 = 0x101526;
pub(super) const RAIL: u32 = 0x090e1c;
pub(super) const PANEL: u32 = 0x19223a;
pub(super) const EDGE: u32 = 0x354461;
pub(super) const INK: u32 = 0xf0f3ff;
pub(super) const MUTED: u32 = 0xb0bfd9;
pub(super) const MINT: u32 = 0x57ead2;

pub(super) fn cref(v: u32) -> u32 {
    v.swap_bytes() >> 8
}
pub(super) fn hex(c: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, c[0], c[1], c[2]])
}
pub(super) fn blend(a: u32, b: u32, t: u32) -> u32 {
    let t = t.min(100);
    let mut out = 0;
    for n in [0, 8, 16] {
        out |= ((((a >> n) & 255) * (100 - t) + ((b >> n) & 255) * t) / 100) << n;
    }
    out
}
pub(super) fn scale(h: HWND, n: i32) -> i32 {
    unsafe { (n * GetDpiForWindow(h) as i32 + 48) / 96 }
}
pub(super) fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}
pub(super) unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    SetDCBrushColor(dc, cref(c));
    FillRect(dc, &r, GetStockObject(DC_BRUSH) as _);
}
pub(super) unsafe fn round(dc: HDC, r: RECT, radius: i32, bg: u32, edge: u32) {
    let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    let pen = SelectObject(dc, GetStockObject(DC_PEN));
    SetDCBrushColor(dc, cref(bg));
    SetDCPenColor(dc, cref(edge));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    SelectObject(dc, brush);
    SelectObject(dc, pen);
}
pub(super) unsafe fn disc(dc: HDC, cx: i32, cy: i32, radius: i32, bg: u32, edge: u32) {
    let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    let pen = SelectObject(dc, GetStockObject(DC_PEN));
    SetDCBrushColor(dc, cref(bg));
    SetDCPenColor(dc, cref(edge));
    Ellipse(
        dc,
        cx - radius,
        cy - radius,
        cx + radius + 1,
        cy + radius + 1,
    );
    SelectObject(dc, brush);
    SelectObject(dc, pen);
}
/// Paint through an off-screen bitmap so the control never flickers.
pub(super) unsafe fn buffered(h: HWND, draw: impl FnOnce(HDC, RECT)) {
    let mut ps = PAINTSTRUCT::default();
    let target = BeginPaint(h, &mut ps);
    if target.is_null() {
        return;
    }
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let dc = CreateCompatibleDC(target);
    let bitmap = CreateCompatibleBitmap(target, r.right.max(1), r.bottom.max(1));
    if !dc.is_null() && !bitmap.is_null() {
        let old = SelectObject(dc, bitmap);
        fill(dc, r, CANVAS);
        draw(dc, r);
        BitBlt(target, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
    }
    if !bitmap.is_null() {
        DeleteObject(bitmap);
    }
    if !dc.is_null() {
        DeleteDC(dc);
    }
    EndPaint(h, &ps);
}
pub(super) unsafe fn register(class: &str, proc: WNDPROC, cursor: *const u16) {
    let cls = super::w(class);
    let wc = WNDCLASSW {
        lpfnWndProc: proc,
        hInstance: GetModuleHandleW(null()),
        hCursor: LoadCursorW(null_mut(), cursor),
        lpszClassName: cls.as_ptr(),
        ..Default::default()
    };
    RegisterClassW(&wc);
}
pub(super) unsafe fn create(w: &Window, class: &str, id: i32, title: &str) {
    CreateWindowExW(
        0,
        super::w(class).as_ptr(),
        super::w(title).as_ptr(),
        WS_CHILD | WS_TABSTOP,
        0,
        0,
        0,
        0,
        w.h,
        id as _,
        GetModuleHandleW(null()),
        null(),
    );
}
pub(super) unsafe fn track(h: HWND) {
    let mut t = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as _,
        dwFlags: TME_LEAVE,
        hwndTrack: h,
        dwHoverTime: 0,
    };
    TrackMouseEvent(&mut t);
}
pub(super) fn point(l: LPARAM) -> (i32, i32) {
    ((l as i16) as i32, ((l >> 16) as i16) as i32)
}
pub(super) fn inside(r: &RECT, (x, y): (i32, i32)) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
/// Tell the page an editor value changed; handled by the state-owning loop.
pub(super) unsafe fn notify(h: HWND) {
    PostMessageW(GetParent(h), ACTION, GetDlgCtrlID(h) as _, 0);
}
pub(super) unsafe fn retitle(h: HWND, s: &str) {
    if !h.is_null() {
        SetWindowTextW(h, super::w(s).as_ptr());
    }
}
/// Repaint one control. A null handle would repaint every top-level window.
pub(super) unsafe fn redraw(h: HWND) {
    if !h.is_null() {
        InvalidateRect(h, null(), 0);
    }
}
