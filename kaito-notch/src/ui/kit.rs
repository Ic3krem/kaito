//! Tiny Skia drawing kit for the island: fonts, text with ellipsis, rounded rects, hit regions.
use crate::notch::RectF;
use skia_safe::{font_style::{Slant, Weight, Width}, Canvas, Color, Font, FontMgr, FontStyle, Paint, RRect, Rect, Typeface};
use std::{cell::{OnceCell, RefCell}, collections::HashMap};

thread_local! {
    static FACES: OnceCell<[Typeface; 4]> = const { OnceCell::new() };
    static FALLBACK: RefCell<HashMap<char, Option<Typeface>>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy)]
pub enum W { Regular, Semibold, Bold, Mono }

/// Text, code and symbol families of each system.
#[cfg(not(target_os = "macos"))]
const FAMILIES: [&str; 3] = ["Segoe UI", "Consolas", "Segoe UI Symbol"];
#[cfg(target_os = "macos")]
const FAMILIES: [&str; 3] = [".AppleSystemUIFont", "Menlo", "Apple Symbols"];

/// The system's own text face.
pub fn font(w: W, size: f32) -> Font {
    FACES.with(|f| {
        let faces = f.get_or_init(|| {
            let mgr = FontMgr::new();
            let get = |fam: &str, st: FontStyle| mgr.match_family_style(fam, st).or_else(|| mgr.legacy_make_typeface(None, st)).expect("a system font");
            [
                get(FAMILIES[0], FontStyle::normal()),
                // DirectWrite has no "Segoe UI Semibold" family: 600 is a weight of "Segoe UI".
                get(FAMILIES[0], FontStyle::new(Weight::SEMI_BOLD, Width::NORMAL, Slant::Upright)),
                get(FAMILIES[0], FontStyle::bold()),
                get(FAMILIES[1], FontStyle::normal()),
            ]
        });
        let tf = match w { W::Regular => &faces[0], W::Semibold => &faces[1], W::Bold => &faces[2], W::Mono => &faces[3] };
        let mut f = Font::new(tf.clone(), size);
        f.set_subpixel(true);
        f.set_edging(skia_safe::font::Edging::AntiAlias);
        f
    })
}

/// `s` split into runs, each with a font that has its glyphs: the primary face, else the system fallback
/// for that character (as the browser does for ▶ ↺ ✓ and emoji in task titles or song names).
fn runs(s: &str, f: &Font) -> Vec<(String, Font)> {
    let tf = f.typeface();
    let mut v: Vec<(String, Font)> = Vec::new();
    let mut cur: Option<Typeface> = None;
    for ch in s.chars() {
        let face = if tf.unichar_to_glyph(ch as i32) != 0 { tf.clone() } else {
            // Segoe UI Symbol first, as Chrome picks it for ⏮ ⏭ ▶ (the system match returns colour emoji).
            FALLBACK.with(|c| c.borrow_mut().entry(ch).or_insert_with(|| {
                let mgr = FontMgr::new();
                mgr.match_family_style(FAMILIES[2], tf.font_style()).filter(|t| t.unichar_to_glyph(ch as i32) != 0)
                    .or_else(|| mgr.match_family_style_character("", tf.font_style(), &[], ch as i32))
            }).clone()).unwrap_or_else(|| tf.clone())
        };
        if cur.as_ref().is_some_and(|c| c.unique_id() == face.unique_id()) {
            v.last_mut().unwrap().0.push(ch);
        } else {
            let mut nf = f.clone();
            nf.set_typeface(face.clone());
            v.push((ch.to_string(), nf));
            cur = Some(face);
        }
    }
    v
}

pub fn width(s: &str, f: &Font) -> f32 { runs(s, f).iter().map(|(t, f)| f.measure_str(t, None).0).sum() }

/// `s` cut to fit `max` with "…" (text-overflow: ellipsis).
pub fn fit(s: &str, f: &Font, max: f32) -> String {
    if width(s, f) <= max { return s.to_string(); }
    let chars: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let t: String = chars[..mid].iter().collect::<String>() + "…";
        if width(&t, f) <= max { lo = mid } else { hi = mid - 1 }
    }
    chars[..lo].iter().collect::<String>() + "…"
}

/// RGB + alpha 0..1.
pub fn rgba(rgb: u32, a: f32) -> Color {
    Color::from_argb((a.clamp(0.0, 1.0) * 255.0).round() as u8, (rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}
pub fn white(a: f32) -> Color { rgba(0xffffff, a) }

pub fn paint(c: Color) -> Paint {
    let mut p = Paint::default();
    p.set_anti_alias(true);
    p.set_color(c);
    p
}

pub fn rect(r: RectF) -> Rect { Rect::from_xywh(r.x, r.y, r.w, r.h) }

pub fn rrect(cv: &Canvas, r: RectF, rad: f32, c: Color) {
    cv.draw_rrect(RRect::new_rect_xy(rect(r), rad, rad), &paint(c));
}

pub fn circle(cv: &Canvas, cx: f32, cy: f32, r: f32, c: Color) {
    cv.draw_circle((cx, cy), r, &paint(c));
}

/// Draw `s` left-aligned at `x`, vertically centred on `cy`, cut to `max`. Returns the drawn width.
pub fn text(cv: &Canvas, s: &str, x: f32, cy: f32, f: &Font, c: Color, max: f32) -> f32 {
    let s = fit(s, f, max);
    let (_, m) = f.metrics();
    let base = cy - (m.ascent + m.descent) / 2.0;
    let p = paint(c);
    let mut cx = x;
    for (t, f) in runs(&s, f) {
        cv.draw_str(&t, (cx, base), &f, &p);
        cx += f.measure_str(&t, None).0;
    }
    cx - x
}

pub fn text_center(cv: &Canvas, s: &str, r: RectF, f: &Font, c: Color) {
    let w = width(s, f).min(r.w);
    text(cv, s, r.x + (r.w - w) / 2.0, r.y + r.h / 2.0, f, c, r.w);
}

pub fn text_right(cv: &Canvas, s: &str, right: f32, cy: f32, f: &Font, c: Color) -> f32 {
    let w = width(s, f);
    text(cv, s, right - w, cy, f, c, w + 1.0);
    w
}

pub fn inset(r: RectF, dx: f32, dy: f32) -> RectF { RectF { x: r.x + dx, y: r.y + dy, w: (r.w - 2.0 * dx).max(0.0), h: (r.h - 2.0 * dy).max(0.0) } }
pub fn contains(r: RectF, x: f32, y: f32) -> bool { x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h }
