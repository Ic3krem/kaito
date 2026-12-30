//! One picture on the panel: Skia draws in stage DIP on the CPU, Core Animation shows it with per-pixel alpha.
use crate::host::Display;
use crate::notch::RectF;
use objc2::rc::Retained;
use objc2_core_foundation::{CFData, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB};
use objc2_quartz_core::{CALayer, CATransaction};
use skia_safe::{surfaces, AlphaType, Canvas, Color, ColorType, ImageInfo};

pub struct Surface {
    layer: Retained<CALayer>,
    /// Pixels from the top left of all screens (as `host::cursor`), and the picture there.
    px: (i32, i32, i32, i32),
    bgra: Vec<u8>,
}

impl Surface {
    pub fn new(root: &CALayer) -> Self {
        let layer = CALayer::new();
        layer.setHidden(true);
        root.addSublayer(&layer);
        Surface { layer, px: (0, 0, 0, 0), bgra: Vec::new() }
    }

    pub fn hide(&mut self) {
        if self.bgra.is_empty() { return; }
        self.bgra.clear();
        still(|| self.layer.setHidden(true));
    }

    /// Is there a visible pixel at this point? The same rule Windows uses for clicks on a layered window.
    pub fn painted(&self, (x, y): (i32, i32)) -> bool {
        let (x0, y0, w, h) = self.px;
        let (x, y) = (x - x0, y - y0);
        x >= 0 && y >= 0 && x < w && y < h && self.bgra.get(((y * w + x) * 4 + 3) as usize).is_some_and(|a| *a > 0)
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
        let row = w as usize * 4;
        self.bgra.clear();
        self.bgra.resize(row * h as usize, 0);
        {
            let Some(mut surface) = surfaces::wrap_pixels(&info, &mut self.bgra, row, None) else { return };
            let c = surface.canvas();
            c.clear(Color::TRANSPARENT);
            c.translate((-x0 as f32, -y0 as f32));
            c.scale((d.scale, d.scale));
            draw(c);
        }
        self.px = (d.origin.0 + x0, d.origin.1 + y0, w, h);
        let Some(img) = image(&self.bgra, w as usize, h as usize) else { return };
        let s = d.scale as f64;
        // layers count from the bottom left
        let frame = CGRect::new(CGPoint::new(x0 as f64 / s, d.screen.h as f64 - y1 as f64 / s), CGSize::new(w as f64 / s, h as f64 / s));
        still(|| {
            self.layer.setContentsScale(s);
            self.layer.setFrame(frame);
            unsafe { self.layer.setContents(Some(img.as_ref())); }
            self.layer.setHidden(false);
        });
    }
}

/// Position and picture change together, without Core Animation's own fade.
fn still(f: impl FnOnce()) {
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    f();
    CATransaction::commit();
}

fn image(bgra: &[u8], w: usize, h: usize) -> Option<objc2_core_foundation::CFRetained<CGImage>> {
    let data = CFData::from_bytes(bgra);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    unsafe { CGImage::new(w, h, 8, 32, w * 4, Some(&space), info, Some(&provider), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault) }
}
