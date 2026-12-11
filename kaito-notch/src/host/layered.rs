//! One layered window: Skia draws in stage DIP, UpdateLayeredWindow shows it with per-pixel alpha
//! (fully transparent pixels let clicks through to the windows below).
use super::screen::Display;
use crate::notch::RectF;
use skia_safe::{surfaces, AlphaType, Canvas, Color, ColorType, ImageInfo};
use windows::Win32::{
    Foundation::{COLORREF, HWND, POINT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE},
};

pub struct Layered { pub hwnd: HWND, shown: bool, pub px: (i32, i32, i32, i32) }

impl Layered {
    pub fn new(hwnd: HWND) -> Self { Layered { hwnd, shown: false, px: (0, 0, 0, 0) } }

    pub fn hide(&mut self) {
        if self.shown {
            unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); }
            self.shown = false;
        }
    }

    /// Draw `rect` (stage DIP) of the scene and show it there.
    pub fn present(&mut self, d: &Display, rect: RectF, draw: impl FnOnce(&Canvas)) {
        let x0 = (rect.x * d.scale).floor() as i32;
        let y0 = (rect.y * d.scale).floor() as i32;
        let x1 = ((rect.x + rect.w) * d.scale).ceil() as i32;
        let y1 = ((rect.y + rect.h) * d.scale).ceil() as i32;
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= 0 || h <= 0 { self.hide(); return; }
        let info = ImageInfo::new((w, h), ColorType::BGRA8888, AlphaType::Premul, None);
        let Some(mut surface) = surfaces::raster(&info, None, None) else { return };
        let c = surface.canvas();
        c.clear(Color::TRANSPARENT);
        c.translate((-x0 as f32, -y0 as f32));
        c.scale((d.scale, d.scale));
        draw(c);
        let Some(pm) = surface.peek_pixels() else { return };
        let Some(bytes) = pm.bytes() else { return };
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            if let Ok(dib) = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), bits as *mut u8, bytes.len().min((w * h * 4) as usize));
                let old = SelectObject(mem, dib.into());
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
                let dst = POINT { x: d.origin.0 + x0, y: d.origin.1 + y0 };
                let _ = windows::Win32::UI::WindowsAndMessaging::UpdateLayeredWindow(
                    self.hwnd, Some(screen), Some(&dst), Some(&SIZE { cx: w, cy: h }), Some(mem), Some(&POINT::default()), COLORREF(0), Some(&blend),
                    windows::Win32::UI::WindowsAndMessaging::ULW_ALPHA,
                );
                SelectObject(mem, old);
                let _ = DeleteObject(dib.into());
            }
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            if !self.shown {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.shown = true;
            }
        }
        self.px = (d.origin.0 + x0, d.origin.1 + y0, w, h);
    }
}
