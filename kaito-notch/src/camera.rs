//! Living in a real camera notch: finding it, and Kaito's shape around it. Pure; the Mac host feeds in screen numbers.
use crate::ink::{Cmd, State, R_OPEN};
use crate::notch::RectF;

/// The free strip on each side of the camera: eyes left, signs right.
pub const WING: f32 = 40.0;
/// The text row under the camera.
pub const ROW: f32 = 26.0;
/// After the pointer leaves, the wings give the menu bar back soon.
pub const BUMP_IDLE_MS: u64 = 1_500;

/// The camera in the screen's own points, or None for a screen without one. `top` is the height macOS keeps clear;
/// `left` and `right` are the menu bar strips beside the camera as (x, width).
pub fn from_screen(w: f32, top: f32, left: Option<(f32, f32)>, right: Option<(f32, f32)>) -> Option<RectF> {
    let ((lx, lw), (rx, _)) = (left?, right?);
    let (x, end) = (lx + lw, rx);
    (top > 0.0 && x > 0.0 && end < w && (80.0..=400.0).contains(&(end - x))).then_some(RectF { x, y: 0.0, w: end - x, h: top })
}

/// `KAITO_FAKE_NOTCH=185x32`: a pretend camera of that size in the middle, for pictures on Macs without one.
pub fn fake(size: &str, screen_w: f32) -> Option<RectF> {
    let (w, h) = size.split_once('x')?;
    let (w, h): (f32, f32) = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    from_screen(screen_w, h, Some((0.0, (screen_w - w) / 2.0)), Some(((screen_w + w) / 2.0, (screen_w - w) / 2.0)))
}

/// (along, depth) of the shape in each state. `pill_w`, `open_w` and `open_h` come from the island's `measure`.
pub fn sizes(cam: RectF, st: State, pill_w: f32, open_w: f32, open_h: f32, pull: f32) -> (f32, f32) {
    let bump = (cam.w + 2.0 * WING, cam.h);
    match st {
        State::Bump => bump,
        State::Pill => (pill_w, cam.h + ROW),
        State::Open => (open_w, open_h),
        State::Pull => {
            let q = (pull / 150.0).min(1.0);
            (bump.0 + (open_w - bump.0) * q, bump.1 + (open_h - bump.1).min(pull))
        }
        State::Rest | State::Float => (cam.w, cam.h),
    }
}

/// The outline: straight up into the screen edge, no flares, so at rest it is the camera's own shape.
pub fn outline(cam: RectF, a: f32, o: f32) -> Vec<Cmd> {
    let grown = ((o - cam.h) / 50.0).clamp(0.0, 1.0);
    let r = (10.0 + (R_OPEN - 10.0) * grown).min(a / 2.0).min(o);
    vec![Cmd::M(0.0, -1.0), Cmd::L(0.0, o - r), Cmd::Q(0.0, o, r, o), Cmd::L(a - r, o), Cmd::Q(a, o, a, o - r), Cmd::L(a, -1.0), Cmd::Z]
}

/// The pretend camera, striped so anything it hides shows up as missing in a picture.
pub fn paint_marked(c: &skia_safe::Canvas, cam: RectF) {
    use skia_safe::{Color, Paint, RRect, Rect};
    let mut p = Paint::default();
    p.set_anti_alias(true).set_color(Color::from_rgb(0x3a, 0x1f, 0x4d));
    c.save();
    c.clip_rrect(RRect::new_rect_xy(Rect::from_xywh(cam.x, -10.0, cam.w, cam.h + 10.0), 10.0, 10.0), None, true);
    c.draw_paint(&p);
    p.set_color(Color::from_rgb(0x8a, 0x4f, 0xb0)).set_stroke_width(2.0);
    for i in 0..((cam.w + cam.h) / 12.0) as i32 { let x = cam.x + i as f32 * 12.0; c.draw_line((x, 0.0), (x - cam.h, cam.h), &p); }
    c.restore();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_gap_between_the_strips() {
        assert_eq!(from_screen(1512.0, 32.0, Some((0.0, 663.5)), Some((848.5, 663.5))), Some(RectF { x: 663.5, y: 0.0, w: 185.0, h: 32.0 }));
    }

    #[test]
    fn no_camera_when_the_numbers_do_not_say_so() {
        let strip = |gap: f32| (Some((0.0, (1512.0 - gap) / 2.0)), Some(((1512.0 + gap) / 2.0, (1512.0 - gap) / 2.0)));
        let find = |top, (l, r)| from_screen(1512.0, top, l, r);
        assert!(find(32.0, strip(80.0)).is_some() && find(32.0, strip(400.0)).is_some());
        assert_eq!(find(0.0, strip(185.0)), None, "monitor, MacBook Neo, or the lid is closed");
        assert_eq!(find(32.0, strip(79.0)), None);
        assert_eq!(find(32.0, strip(401.0)), None);
        assert_eq!(find(32.0, (None, strip(185.0).1)), None);
        assert_eq!(find(32.0, (strip(185.0).0, None)), None);
        assert_eq!(find(32.0, (Some((0.0, 0.0)), Some((185.0, 100.0)))), None, "no strip on the left");
        assert_eq!(find(f32::NAN, strip(185.0)), None);
    }

    #[test]
    fn a_pretend_camera_sits_in_the_middle() {
        assert_eq!(fake("185x32", 1512.0), Some(RectF { x: 663.5, y: 0.0, w: 185.0, h: 32.0 }));
        assert_eq!(fake("abc", 1512.0), None);
        assert_eq!(fake("20x32", 1512.0), None);
    }
}
