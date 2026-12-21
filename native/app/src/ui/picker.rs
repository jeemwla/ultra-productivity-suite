//! Owner-painted native RGB color picker.
use super::*;
use std::ptr::null_mut;

const CLASS: &str = "UltraSuite.NativeColorPicker";
const PRESETS: [[u8; 3]; 8] = [
    [0, 0, 139],     // navy blue
    [255, 255, 255], // white
    [0, 128, 128],   // teal
    [128, 0, 128],   // purple
    [255, 0, 0],     // red
    [255, 165, 0],   // orange
    [0, 160, 100],   // green
    [40, 120, 220],  // blue
];

struct State {
    rgb: [u8; 3],
    brightness: u8,
    dragging: bool,
    hue: f64,
    saturation: f64,
    wheel: Vec<u32>,
    wheel_size: (i32, i32),
}

/// Create the picker child (control id 110) inside `w`.
pub(super) fn build(w: &Window) {
    unsafe {
        let cls = super::w(CLASS);
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: cls.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let px = |n: i32| (n * w.dpi + 48) / 96;
        let mut r = RECT::default();
        GetClientRect(w.h, &mut r);
        CreateWindowExW(
            0,
            cls.as_ptr(),
            super::w("").as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            px(18),
            px(90),
            (r.right - px(36)).max(px(280)),
            px(334),
            w.h,
            WHEEL as _,
            instance,
            null_mut(),
        );
    }
}

/// Change the selected color without posting a user-action notification.
pub(super) fn set(w: &Window, rgb: [u8; 3]) {
    unsafe {
        let h = w.child(WHEEL);
        let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
        if !p.is_null() {
            (*p).rgb = rgb;
            (*p).brightness = rgb[0].max(rgb[1]).max(rgb[2]);
            (*p).hue = hue(rgb);
            let max = (*p).brightness as f64 / 255.0;
            let min = rgb[0].min(rgb[1]).min(rgb[2]) as f64 / 255.0;
            (*p).saturation = if max == 0.0 { 0.0 } else { (max - min) / max };
            (*p).wheel_size = (0, 0);
            InvalidateRect(h, null(), 0);
        }
    }
}

/// Return the currently selected sRGB channels in red, green, blue order.
pub(super) fn color(w: &Window) -> [u8; 3] {
    unsafe {
        let p = GetWindowLongPtrW(w.child(WHEEL), GWLP_USERDATA) as *const State;
        if p.is_null() {
            [0, 0, 0]
        } else {
            (*p).rgb
        }
    }
}

fn rgb_value(rgb: [u8; 3]) -> u32 {
    (u32::from(rgb[0]) << 16) | (u32::from(rgb[1]) << 8) | u32::from(rgb[2])
}
#[cfg(test)]
fn from_value(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}
fn hsv(h: f64, s: f64, v: f64) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    ]
}
fn hue(rgb: [u8; 3]) -> f64 {
    let [r, g, b] = rgb.map(|c| f64::from(c) / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    if d == 0.0 {
        0.0
    } else if hi == r {
        (60.0 * ((g - b) / d)).rem_euclid(360.0)
    } else if hi == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    }
}
fn scale(h: HWND, n: i32) -> i32 {
    unsafe { (n * GetDpiForWindow(h) as i32 + 48) / 96 }
}
fn coords(l: LPARAM) -> (i32, i32) {
    ((l as i16) as i32, ((l >> 16) as i16) as i32)
}
fn wheel_geometry(h: HWND, width: i32, height: i32) -> (i32, i32, i32) {
    let radius = scale(h, 132)
        .min((width * 28 / 100).max(scale(h, 48)))
        .min((height - scale(h, 136)).max(scale(h, 48)) / 2);
    (width * 33 / 100, scale(h, 18) + radius, radius.max(1))
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            let p = Box::into_raw(Box::new(State {
                rgb: [91, 141, 239],
                brightness: 239,
                dragging: false,
                hue: hue([91, 141, 239]),
                saturation: 0.62,
                wheel: Vec::new(),
                wheel_size: (0, 0),
            }));
            SetWindowLongPtrW(h, GWLP_USERDATA, p as isize);
            1
        }
        WM_NCDESTROY => {
            let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
            if !p.is_null() {
                drop(Box::from_raw(p));
            }
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_PAINT => {
            paint(h);
            0
        }
        WM_LBUTTONDOWN => {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(h);
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(h);
            if let Some(s) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State).as_mut() {
                s.dragging = true;
            }
            pointer(h, coords(lp));
            0
        }
        WM_MOUSEMOVE
            if (GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State)
                .as_ref()
                .is_some_and(|s| s.dragging) =>
        {
            pointer(h, coords(lp));
            0
        }
        WM_CAPTURECHANGED => {
            if let Some(s) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State).as_mut() {
                s.dragging = false;
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(s) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State).as_mut() {
                s.dragging = false;
            }
            windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
            0
        }
        WM_KEYDOWN => {
            let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
            if !p.is_null() {
                let delta = match wp as u16 {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LEFT => -5.0,
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_RIGHT => 5.0,
                    _ => 0.0,
                };
                if delta != 0.0 {
                    let s = &*p;
                    user_update(
                        h,
                        hsv(hue(s.rgb) + delta, 1.0, f64::from(s.brightness) / 255.0),
                    );
                    return 0;
                }
                match wp as u16 {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_UP => {
                        let s = &*p;
                        user_brightness(h, s.brightness.saturating_add(5));
                        return 0;
                    }
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_DOWN => {
                        let s = &*p;
                        user_brightness(h, s.brightness.saturating_sub(5));
                        return 0;
                    }
                    _ => (),
                }
            }
            DefWindowProcW(h, msg, wp, lp)
        }
        WM_GETDLGCODE => (DLGC_WANTARROWS | DLGC_WANTCHARS) as isize,
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

unsafe fn pointer(h: HWND, (x, y): (i32, i32)) {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let (cx, cy, radius) = wheel_geometry(h, r.right, r.bottom);
    let (sx, ex) = (scale(h, 18), r.right - scale(h, 18));
    let slider_y = cy + radius + scale(h, 38);
    let preset_y = slider_y + scale(h, 47);
    if y >= cy - radius - scale(h, 12)
        && y <= cy + radius + scale(h, 12)
        && (x - cx).pow(2) + (y - cy).pow(2) <= (radius + scale(h, 12)).pow(2)
    {
        let angle = (f64::from(y - cy)).atan2(f64::from(x - cx)).to_degrees();
        let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const State;
        let v = if p.is_null() {
            1.0
        } else {
            f64::from((*p).brightness) / 255.0
        };
        let sat = (f64::from(x - cx).hypot(f64::from(y - cy)) / f64::from(radius)).clamp(0.0, 1.0);
        user_wheel(h, angle, sat, v);
    } else if (y - slider_y).abs() <= scale(h, 14) && x >= sx && x <= ex {
        let value = ((x - sx) * 255 / (ex - sx).max(1)) as u8;
        user_brightness(h, value);
    } else if (y - preset_y).abs() <= scale(h, 18) && x >= sx && x < ex {
        let idx = ((x - sx) * 8 / (ex - sx).max(1)).clamp(0, 7) as usize;
        user_update(h, PRESETS[idx]);
    }
}
unsafe fn user_update(h: HWND, rgb: [u8; 3]) {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
    if !p.is_null() {
        let changed = (*p).rgb != rgb;
        (*p).rgb = rgb;
        (*p).brightness = rgb[0].max(rgb[1]).max(rgb[2]);
        (*p).hue = hue(rgb);
        let max = (*p).brightness as f64 / 255.0;
        let min = rgb[0].min(rgb[1]).min(rgb[2]) as f64 / 255.0;
        (*p).saturation = if max == 0.0 { 0.0 } else { (max - min) / max };
        if changed {
            InvalidateRect(h, null(), 0);
            PostMessageW(GetParent(h), ACTION, WHEEL as _, 0);
        }
    }
}
unsafe fn user_brightness(h: HWND, value: u8) {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
    if !p.is_null() {
        let s = &*p;
        user_wheel(h, s.hue, s.saturation, f64::from(value) / 255.0);
    }
}
unsafe fn user_wheel(h: HWND, hue_value: f64, saturation: f64, value: f64) {
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
    if p.is_null() {
        return;
    }
    let s = &mut *p;
    let rgb = hsv(hue_value, saturation, value);
    let changed = s.rgb != rgb;
    s.rgb = rgb;
    s.hue = hue_value.rem_euclid(360.0);
    s.saturation = saturation.clamp(0.0, 1.0);
    s.brightness = (value * 255.0).round() as u8;
    if changed {
        InvalidateRect(h, null(), 0);
        PostMessageW(GetParent(h), ACTION, WHEEL as _, 0);
    }
}
fn colorref(rgb: [u8; 3]) -> u32 {
    u32::from(rgb[0]) | (u32::from(rgb[1]) << 8) | (u32::from(rgb[2]) << 16)
}
unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(h, &mut ps);
    if dc.is_null() {
        return;
    }
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    SetDCBrushColor(dc, colorref([16, 21, 38]));
    FillRect(dc, &r, GetStockObject(DC_BRUSH) as _);
    let (cx, cy, radius) = wheel_geometry(h, r.right, r.bottom);
    let size = radius * 2 + 1;
    let state_ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
    if !state_ptr.is_null() && (*state_ptr).wheel_size != (size, size) {
        let state = &mut *state_ptr;
        state.wheel = vec![rgb_value([16, 21, 38]); (size * size) as usize];
        for py in 0..size {
            for px in 0..size {
                let dx = px - radius;
                let dy = py - radius;
                let sat = f64::from(dx).hypot(f64::from(dy)) / f64::from(radius);
                if sat <= 1.0 {
                    state.wheel[(py * size + px) as usize] = rgb_value(hsv(
                        f64::from(dy).atan2(f64::from(dx)).to_degrees(),
                        sat,
                        1.0,
                    ));
                }
            }
        }
        state.wheel_size = (size, size);
    }
    if !state_ptr.is_null() {
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = size;
        bmi.bmiHeader.biHeight = -size;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        SetDIBitsToDevice(
            dc,
            cx - radius,
            cy - radius,
            size as u32,
            size as u32,
            0,
            0,
            0,
            size as u32,
            (*state_ptr).wheel.as_ptr().cast(),
            &bmi,
            DIB_RGB_COLORS,
        );
    }
    let old_pen = SelectObject(dc, GetStockObject(DC_PEN));
    let old_brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const State;
    let selected = if p.is_null() {
        [91, 141, 239]
    } else {
        (*p).rgb
    };
    let (mark_h, mark_s) = if state_ptr.is_null() {
        (hue(selected), 1.0)
    } else {
        ((*state_ptr).hue, (*state_ptr).saturation)
    };
    let mark_x = cx + (f64::from(radius) * mark_s * mark_h.to_radians().cos()) as i32;
    let mark_y = cy + (f64::from(radius) * mark_s * mark_h.to_radians().sin()) as i32;
    SetDCBrushColor(dc, colorref(selected));
    SetDCPenColor(dc, colorref([240, 243, 255]));
    Ellipse(
        dc,
        mark_x - scale(h, 7),
        mark_y - scale(h, 7),
        mark_x + scale(h, 7),
        mark_y + scale(h, 7),
    );
    let x0 = scale(h, 18);
    let x1 = r.right - x0;
    let slider_y = cy + radius + scale(h, 38);
    let bar_h = scale(h, 10);
    SetDCBrushColor(dc, colorref([32, 42, 64]));
    RoundRect(
        dc,
        x0,
        slider_y - bar_h / 2,
        x1,
        slider_y + bar_h / 2,
        bar_h,
        bar_h,
    );
    let bright = if p.is_null() { 239 } else { (*p).brightness };
    for i in 0..100 {
        let c = hsv(mark_h, mark_s, i as f64 / 99.0);
        SetDCBrushColor(dc, colorref(c));
        let xa = x0 + (x1 - x0) * i / 100;
        let xb = x0 + (x1 - x0) * (i + 1) / 100 + 1;
        let q = RECT {
            left: xa,
            top: slider_y - bar_h / 2,
            right: xb,
            bottom: slider_y + bar_h / 2,
        };
        FillRect(dc, &q, GetStockObject(DC_BRUSH) as _);
    }
    let knob = x0 + (x1 - x0) * i32::from(bright) / 255;
    SetDCBrushColor(dc, colorref([240, 243, 255]));
    Ellipse(
        dc,
        knob - scale(h, 7),
        slider_y - scale(h, 7),
        knob + scale(h, 7),
        slider_y + scale(h, 7),
    );
    let preset_y = slider_y + scale(h, 47);
    let gap = scale(h, 7);
    let sw = (x1 - x0 - gap * 7) / 8;
    for (i, c) in PRESETS.iter().enumerate() {
        let left = x0 + i as i32 * (sw + gap);
        SetDCBrushColor(dc, colorref(*c));
        SetDCPenColor(
            dc,
            colorref(if selected == *c {
                [240, 243, 255]
            } else {
                [53, 68, 97]
            }),
        );
        RoundRect(
            dc,
            left,
            preset_y - scale(h, 13),
            left + sw,
            preset_y + scale(h, 13),
            scale(h, 8),
            scale(h, 8),
        );
    }

    SetDCBrushColor(dc, colorref(selected));
    SetDCPenColor(dc, colorref([240, 243, 255]));
    let swatch_x = (cx + radius + r.right) / 2;
    let swatch_r = ((r.right - cx - radius) / 2 - scale(h, 10)).clamp(6, scale(h, 39));
    Ellipse(
        dc,
        swatch_x - swatch_r,
        cy - swatch_r,
        swatch_x + swatch_r,
        cy + swatch_r,
    );
    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
    let lx = layout::logical(swatch_x);
    let ly = layout::logical(cy + swatch_r);
    style::text(
        dc,
        "Selected",
        style::bounds(lx - 44, ly + 2, lx + 44, ly + 26),
        13,
        500,
        0xb0bfd9,
        DT_CENTER,
    );
    let label_y = layout::logical(slider_y);
    style::text(
        dc,
        "Brightness",
        style::bounds(18, label_y - 33, 160, label_y - 10),
        14,
        500,
        0xb0bfd9,
        0,
    );
    let width = layout::logical(r.right);
    style::text(
        dc,
        &format!("{}%", (u32::from(bright) * 100 + 127) / 255),
        style::bounds(width - 90, label_y - 33, width - 18, label_y - 10),
        14,
        500,
        0xeaf5fd,
        DT_RIGHT,
    );
    EndPaint(h, &ps);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn primary_hues_round_trip() {
        for (h, c) in [
            (0.0, [255, 0, 0]),
            (60.0, [255, 255, 0]),
            (120.0, [0, 255, 0]),
            (180.0, [0, 255, 255]),
            (240.0, [0, 0, 255]),
            (300.0, [255, 0, 255]),
        ] {
            assert_eq!(hsv(h, 1.0, 1.0), c);
            assert!((hue(c) - h).abs() < 0.001);
        }
    }
    #[test]
    fn requested_presets_are_exact() {
        assert!(PRESETS.contains(&[0, 0, 139]));
        assert!(PRESETS.contains(&[255, 255, 255]));
        assert!(PRESETS.contains(&[0, 128, 128]));
        assert!(PRESETS.contains(&[128, 0, 128]));
        assert!(PRESETS.contains(&[255, 0, 0]));
    }
    #[test]
    fn rgb_conversion_is_channel_ordered() {
        assert_eq!(
            from_value(rgb_value([0x12, 0x34, 0x56])),
            [0x12, 0x34, 0x56]
        );
    }
}
