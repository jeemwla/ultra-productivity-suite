//! Paint one anti-aliased ring and reuse its bitmap for all three headers.
use super::*;
use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
thread_local! {
    static SCENE:Cell<Option<Scene>>=const{Cell::new(None)};
    static RING:RefCell<Ring>=RefCell::default();
}
pub(super) fn update(w: &Window, scene: Option<Scene>) {
    SCENE.set(scene);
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
    let Some(scene) = SCENE.get() else { return };
    let size = r.bottom.min(r.right / 3).min(360);
    if size < 4 {
        return;
    }
    let colors = scene.frame(Instant::now());
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = size;
    info.bmiHeader.biHeight = -size;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    RING.with_borrow_mut(|ring| {
        ring.render(size as usize, background, &colors);
        for k in [1, 3, 5] {
            SetDIBitsToDevice(
                dc,
                k * r.right / 6 - size / 2,
                (r.bottom - size) / 2,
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
        }
    });
}
