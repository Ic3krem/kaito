//! Renders the open animation frame by frame (ink + island) into one PNG. Dev check, not a gate:
//! KAITO_FRAMES=<out.png> [KAITO_FROM_REST=1] cargo test --test open_frames -- --ignored  (zoomed on the bottom-left corner)
use kaito_notch::ink::State;
use kaito_notch::notch::{Notch, Screen};
use kaito_notch::ui::eyes::EyePose;
use kaito_notch::ui::island::Island;
use skia_safe::{surfaces, Color, EncodedImageFormat, Rect};

#[test]
#[ignore]
fn open_animation_frames() {
    let out = std::env::var("KAITO_FRAMES").expect("KAITO_FRAMES=<out.png>");
    let screen = Screen { w: 1920.0, h: 1080.0, taskbar: 40.0 };
    let mut now = 1_000;
    let mut n = Notch::new(screen, now);
    let isl = Island::sample();
    for _ in 0..300 { now += 16; if !n.tick(now, 0.016) { break; } }
    let (w, h) = isl.measure(n.edge());
    n.set_content_size(w, h);
    if std::env::var("KAITO_FROM_REST").is_ok() { n.set(State::Rest, now); for _ in 0..300 { now += 16; n.tick(now, 0.016); } }
    n.set(State::Open, now);
    let (cw, ch, s) = (90.0f32, 90.0f32, 6.0f32);
    let frames = [2usize, 4, 6, 8, 10, 12, 16, 20, 30, 45, 60, 90];
    let mut sheet = surfaces::raster_n32_premul(((cw * s) as i32 * 4, (ch * s) as i32 * 3)).unwrap();
    sheet.canvas().clear(Color::from_rgb(235, 235, 235));
    let mut k = 0;
    for f in 1..=120 {
        now += 16;
        n.tick(now, 0.016);
        if !frames.contains(&f) { continue; }
        let c = sheet.canvas();
        c.save();
        c.translate(((k % 4) as f32 * cw * s, (k / 4) as f32 * ch * s));
        c.clip_rect(Rect::from_wh(cw * s, ch * s), None, None);
        c.scale((s, s));
        let g = n.island_geo();
        c.translate((-(g.x - 20.0), -(g.y + g.h - 60.0)));
        n.paint_ink(c, now as f32 / 1000.0);
        let (_, open, _) = n.show();
        if open { isl.paint(c, n.island_geo(), n.edge(), n.open_h(), n.pill_w(), EyePose::default(), now); }
        c.restore();
        k += 1;
    }
    let png = sheet.image_snapshot().encode(None, EncodedImageFormat::PNG, None).unwrap();
    std::fs::write(out, png.as_bytes()).unwrap();
}
