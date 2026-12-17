//! Paint one anti-aliased ring and reuse its bitmap for all three headers.
use super::*;
use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
thread_local! {
    static SCENE:Cell<Option<Scene>>=const{Cell::new(None)};
    static RING:RefCell<Ring>=RefCell::default();
    static RPM:RefCell<Vec<rpm::FanReading>>=RefCell::new(Vec::new());
    static MONITOR:RefCell<ultra_sentinel::Monitor>=RefCell::new(ultra_sentinel::Monitor::new());
    static EPOCH:Instant=Instant::now();
    static LAST_POLL:Cell<Option<Instant>>=const{Cell::new(None)};
}
pub(super) fn update(w: &Window, scene: Option<Scene>) {
    SCENE.set(scene);
    if LAST_POLL
        .get()
        .is_none_or(|at| at.elapsed() >= Duration::from_millis(500))
    {
        LAST_POLL.set(Some(Instant::now()));
        let rows = MONITOR.with_borrow_mut(|m| m.fan_rows());
        RPM.with_borrow_mut(|r| *r = rpm::readings(&rows));
    }
    unsafe {
        InvalidateRect(w.child(PREVIEW), null(), 0);
    }
}
#[derive(Default)]
struct Ring {
    pixels: Vec<u32>,
    samples: Vec<(usize, f32, f32)>,
}
impl Ring {
    fn render(&mut self, size: usize, background: u32, colors: &[[u8; 3]]) {
        // Cache polar coordinates and the light falloff until the window resizes.
        if self.pixels.len() != size * size {
            self.pixels = vec![background; size * size];
            self.samples.clear();
            let radius = size as f32 / 2.;
            for i in 0..size * size {
                let x = (i % size) as f32 + 0.5 - radius;
                let y = (i / size) as f32 + 0.5 - radius;
                let d = (x.hypot(y) / radius - 0.73).abs();
                if d < 0.26 {
                    let intensity = (1. - d / 0.26).powi(3) * 0.4
                        + 0.83 * ((0.084 - d) * radius + 0.5).clamp(0., 1.);
                    self.samples
                        .push((i, (x.atan2(-y) / TAU).rem_euclid(1.), intensity.min(1.)));
                }
            }
        }
        for &(i, angle, alpha) in &self.samples {
            let p = angle * colors.len() as f32;
            let a = colors[p as usize % colors.len()];
            let b = colors[(p as usize + 1) % colors.len()];
            let mut pixel = 0;
            for j in 0..3 {
                let base = ((background >> (16 - j * 8)) & 255) as f32;
                let value = a[j] as f32 + (b[j] as f32 - a[j] as f32) * p.fract();
                pixel = (pixel << 8) | (base + (value - base) * alpha) as u32;
            }
            self.pixels[i] = pixel;
        }
    }
}
pub(in crate::ui) unsafe fn paint(dc: HDC, r: RECT, background: u32) {
    let fans = RPM.with_borrow(|v| v.clone());
    let Some(scene) = SCENE.get() else {
        return;
    };
    let now = Instant::now();
    let elapsed = EPOCH.with(|t| now.saturating_duration_since(*t).as_secs_f32());
    let width = layout::logical(r.right);
    let height = layout::logical(r.bottom);
    let capacity = (width / 98).clamp(3, 6) as usize;
    let pages = fans.len().div_ceil(capacity).max(1);
    let page = (elapsed as usize / 5) % pages;
    let current = &fans[(page * capacity)..fans.len().min((page + 1) * capacity)];
    let n = if current.is_empty() {
        3
    } else {
        current.len() as i32
    };
    let avg = rpm::average(&fans);
    let mut title = if fans.is_empty() {
        "Preview only  ·  RPM unavailable".to_string()
    } else if let Some(value) = avg {
        format!(
            "{value} RPM average   ·   {} spinning",
            fans.iter().filter(|f| f.rpm.is_some_and(|n| n > 0)).count()
        )
    } else {
        "No spinning fans reported".to_owned()
    };
    if pages > 1 {
        title.push_str(&format!("   {}/{}", page + 1, pages));
    }
    style::text(
        dc,
        &title,
        style::bounds(6, 0, width - 6, 27),
        14,
        600,
        0x9de9df,
        DT_CENTER,
    );
    let size = layout::px((height - 72).min(width / n - 6).clamp(30, 190));
    let colors = scene.frame(now);
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = size;
    info.bmiHeader.biHeight = -size;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    RING.with_borrow_mut(|ring| {
        ring.render(size as usize, background, &colors);
        let old = SelectObject(dc, GetStockObject(DC_BRUSH));
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        for k in 0..n {
            let cx = (2 * k + 1) * r.right / (2 * n);
            let cy = layout::px((height - 15) / 2);
            SetDIBitsToDevice(
                dc,
                cx - size / 2,
                cy - size / 2,
                size as u32,
                size as u32,
                0,
                0,
                0,
                size as u32,
                ring.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
            let reading = current.get(k as usize);
            let speed = reading.and_then(|f| f.rpm);
            let angle = elapsed
                * speed.map_or(if reading.is_none() { 1.3 } else { 0. }, |s| {
                    s as f32 / 540.0
                });
            let radius = size as f32 * 0.30;
            for j in 0..7 {
                let a = angle + j as f32 * TAU / 7.;
                let pt = |off: f32, dist: f32| POINT {
                    x: cx + ((a + off).cos() * radius * dist) as i32,
                    y: cy + ((a + off).sin() * radius * dist) as i32,
                };
                let points = [
                    pt(0., 0.1),
                    pt(-0.21, 0.74),
                    pt(-0.13, 0.95),
                    pt(0.19, 0.99),
                    pt(0.34, 0.74),
                    pt(0.18, 0.3),
                ];
                let [r, g, b] = colors[j * colors.len() / 7];
                SetDCBrushColor(
                    dc,
                    u32::from_le_bytes([r / 3 + 24, g / 3 + 32, b / 3 + 46, 0]),
                );
                Polygon(dc, points.as_ptr(), 6);
            }
            let hub = (size / 13).max(2);
            SetDCBrushColor(dc, 0x493427);
            Ellipse(dc, cx - hub, cy - hub, cx + hub, cy + hub);
            let x = k * width / n;
            let right = (k + 1) * width / n;
            let label = reading.map_or("Fan preview", |f| f.label.as_str());
            let value = match speed {
                Some(0) => "Stopped".into(),
                Some(v) => format!("{v} RPM"),
                None => "No reading".into(),
            };
            style::text(
                dc,
                label,
                style::bounds(x + 2, height - 43, right - 2, height - 23),
                13,
                600,
                0xeff6ff,
                DT_CENTER,
            );
            style::text(
                dc,
                &value,
                style::bounds(x + 2, height - 24, right - 2, height - 4),
                12,
                450,
                0xb0bfd9,
                DT_CENTER,
            );
        }
        SelectObject(dc, old);
        SelectObject(dc, pen);
    });
}
