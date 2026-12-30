//! Kaito around a camera notch: nothing may be drawn or clicked behind the camera, and without one nothing changes.
use kaito_notch::ink::Edge;
use kaito_notch::notch::RectF;
use kaito_notch::ui::eyes::EyePose;
use kaito_notch::ui::island::{Island, Show, Tab};

const TABS: [Tab; 6] = [Tab::Today, Tab::Calendar, Tab::Chat, Tab::Agents, Tab::Github, Tab::Music];
const OPEN: Show = Show { pill: true, open: true, bump: false };
const PILL: Show = Show { pill: true, open: false, bump: false };
const BUMP: Show = Show { pill: false, open: false, bump: true };

/// The island's content alone (no black shape) on a clear 900 × 420 picture, as BGRA bytes.
fn draw(i: &mut Island, geo: RectF, edge: Edge, show: Show) -> Vec<u8> {
    use skia_safe::{surfaces, AlphaType, Color, ColorType, ImageInfo};
    i.animate(show, 1.0, true);
    let (w, h) = i.measure(edge);
    let info = ImageInfo::new((900, 420), ColorType::BGRA8888, AlphaType::Premul, None);
    let mut s = surfaces::raster(&info, None, None).unwrap();
    s.canvas().clear(Color::TRANSPARENT);
    i.paint(s.canvas(), geo, edge, h, w, EyePose::default(), 1000);
    s.peek_pixels().unwrap().bytes().unwrap().to_vec()
}

/// Every look without a camera, one line each. Run before and after a layout change and compare the files:
/// KAITO_LOOKS=before.txt cargo test --test camera_ui looks_without_a_camera
#[test]
fn looks_without_a_camera() {
    let Ok(path) = std::env::var("KAITO_LOOKS") else { return };
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut out = String::new();
    for ai in [true, false] {
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            for tab in TABS {
                for (name, show) in [("open", OPEN), ("pill", PILL), ("bump", BUMP)] {
                    let mut i = Island::sample();
                    i.set_ai(ai);
                    i.tab = tab;
                    let (w, h) = i.measure(edge);
                    let geo = match name { "open" => RectF { x: 100.0, y: 0.0, w: if edge.is_side() { 290.0 } else { 560.0 }, h }, "pill" => RectF { x: 100.0, y: 0.0, w, h: 36.0 }, _ => RectF { x: 100.0, y: 0.0, w: 56.0, h: 20.0 } };
                    let mut hash = DefaultHasher::new();
                    draw(&mut i, geo, edge, show).hash(&mut hash);
                    out += &format!("{ai} {edge:?} {tab:?} {name} {w} {h} {:x}\n", hash.finish());
                }
            }
        }
    }
    std::fs::write(path, out).unwrap();
}

const SIZES: [(f32, f32); 3] = [(185.0, 32.0), (200.0, 38.0), (160.0, 28.0)];

/// Painted pixels (x, y) inside the camera, or outside the shape `geo`.
fn hidden(px: &[u8], cam: RectF, geo: RectF) -> Vec<(usize, usize)> {
    let inside = |r: RectF, x: f32, y: f32| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    (0..420 * 900).filter(|k| px[k * 4 + 3] > 0).map(|k| (k % 900, k / 900))
        .filter(|(x, y)| { let (x, y) = (*x as f32, *y as f32); inside(cam, x, y) || !inside(geo, x, y) }).collect()
}

/// Everything that can be in the strip: (name, change to a quiet island).
fn strips() -> Vec<(&'static str, fn(&mut Island))> {
    use kaito_notch::ui::island::TopKind;
    use kaito_notch::ui::sample::{App, Meet, Toast};
    fn toast(i: &mut Island, kind: TopKind, text: &str, act: Option<&str>) { i.s.toast = Some(Toast { kind, text: text.into(), act: act.map(str::to_string), until: 99_999 }); }
    vec![
        ("idle", |_| {}),
        ("song", |i| i.s.mus.play = true),
        ("timer", |i| i.s.pomo.run = true),
        ("meeting", |i| i.s.meet = Some(Meet { title: "Design review with a rather long name".into(), left_s: 299, join: None, id: None })),
        ("volume", |i| toast(i, TopKind::Vol, "70%", None)),
        ("charging", |i| toast(i, TopKind::Chg, "Charging 64%", None)),
        ("done", |i| toast(i, TopKind::Done, "Writer finished", Some("Open"))),
        ("long", |i| toast(i, TopKind::Low, &"x".repeat(300), Some("Open"))),
        ("mic, camera and approvals", |i| { i.s.mic = true; i.s.cam = true; for _ in 0..12 { i.s.apps.push(App { who: "Builder".into(), cmd: "rm -rf build/".into(), ..Default::default() }); } }),
        ("game", |i| i.s.game = Some(kaito_notch::notch::GameMode::Stats)),
    ]
}

fn around(cam: (f32, f32), ai: bool, change: fn(&mut Island)) -> Island {
    let mut i = Island::sample();
    i.set_ai(ai);
    i.s.apps.clear(); i.s.mus.play = false; i.s.agents.clear(); i.s.toast = None; i.s.meet = None;
    i.clock = "10:18 AM".into();
    i.camera = Some(cam);
    change(&mut i);
    i
}

#[test]
fn nothing_is_drawn_or_clicked_behind_the_camera() {
    use kaito_notch::camera::{sizes, WING};
    use kaito_notch::ink::State;
    let mut wrong = Vec::new();
    for (cw, ch) in SIZES {
        let cam = RectF { x: 450.0 - cw / 2.0, y: 0.0, w: cw, h: ch };
        for ai in [true, false] {
            for (name, change) in strips() {
                for (st, show) in [(State::Bump, BUMP), (State::Pill, PILL), (State::Open, OPEN)] {
                    for tab in if st == State::Open { &TABS[..] } else { &TABS[..1] } {
                        let mut i = around((cw, ch), ai, change);
                        i.tab = *tab;
                        let (pill_w, open_h) = i.measure(Edge::Top);
                        let (w, h) = sizes(cam, st, pill_w, i.wide(), open_h, 0.0);
                        assert!(w >= cw + 2.0 * WING && w <= 760.0, "{name} {st:?}: width {w}");
                        let geo = RectF { x: 450.0 - w / 2.0, y: 0.0, w, h };
                        let px = draw(&mut i, geo, Edge::Top, show);
                        let at = format!("camera {cw}x{ch}, ai {ai}, {name}, {st:?}, {tab:?}");
                        if let Some(p) = hidden(&px, cam, geo).first() { wrong.push(format!("{at}: drawn at {p:?}")); }
                        if px.iter().all(|b| *b == 0) { wrong.push(format!("{at}: nothing drawn")); }
                        for x in (cam.x as i32..(cam.x + cam.w) as i32).step_by(3) {
                            if let Some(h) = i.hit(x as f32 + 0.5, ch / 2.0) { wrong.push(format!("{at}: {h:?} at x {x}")); break; }
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn every_tab_and_the_gear_can_be_clicked_beside_the_camera() {
    use kaito_notch::ui::island::Hit;
    for (cw, ch) in SIZES {
        let mut i = around((cw, ch), true, |_| {});
        let (_, h) = i.measure(Edge::Top);
        let w = i.wide();
        draw(&mut i, RectF { x: 450.0 - w / 2.0, y: 0.0, w, h }, Edge::Top, OPEN);
        let row: Vec<Hit> = (0..900).filter_map(|x| i.hit(x as f32 + 0.5, 18.0)).collect();
        for t in i.tabs() { assert!(row.iter().filter(|h| **h == Hit::Tab(t)).count() >= 28, "{t:?} at {cw}x{ch}"); }
        assert!(row.iter().filter(|h| **h == Hit::Gear).count() >= 28);
    }
}

mod behaviour {
    use kaito_notch::camera;
    use kaito_notch::ink::{Edge, State};
    use kaito_notch::notch::{Key, Notch, RectF, Screen};

    const SCREEN: Screen = Screen { w: 1512.0, h: 982.0, taskbar: 0.0 };
    const CAM: RectF = RectF { x: 663.5, y: 0.0, w: 185.0, h: 32.0 };

    fn notch(idle: bool) -> Notch {
        let mut n = Notch::new(SCREEN, 0);
        n.reduced = true;
        n.set_camera(Some(CAM), 0);
        n.set_content_size(300.0, 200.0);
        n.set_around(640.0, idle, 0);
        n.tick(1, 0.016);
        n
    }
    fn run(n: &mut Notch, from: u64, to: u64) { for t in (from..to).step_by(100) { n.timer(t); n.tick(t, 0.016); } }

    #[test]
    fn rest_is_exactly_the_camera_and_costs_no_frames() {
        let mut n = notch(true);
        assert_eq!(n.state(), State::Bump, "nothing to tell: no strip");
        run(&mut n, 0, 3_000);
        assert_eq!((n.state(), n.island_geo()), (State::Rest, CAM));
        n.reduced = false;
        for t in 0..200 { n.tick(3_000 + t * 16, 0.016); }
        assert!(!n.tick(9_000, 0.016), "still");
        assert_eq!(n.show(), (false, false, false));
    }

    #[test]
    fn eyes_stay_out_but_hide_for_a_full_screen_app() {
        let mut n = notch(true);
        n.eyes = true;
        run(&mut n, 0, 60_000);
        assert_eq!((n.state(), n.next_deadline()), (State::Bump, None), "nothing left to wake up for");
        assert_eq!(n.show(), (false, false, true));
        // as the host does when a full-screen app comes to the front
        n.calm = true;
        n.set(State::Rest, 60_000);
        run(&mut n, 60_000, 70_000);
        assert_eq!((n.state(), n.island_geo()), (State::Rest, CAM));
        n.hover(true, 70_000);
        run(&mut n, 70_000, 71_000);
        assert_eq!(n.state(), State::Bump);
        n.hover(false, 71_000);
        run(&mut n, 71_000, 75_000);
        assert_eq!(n.state(), State::Rest, "behind the camera again");
        n.calm = false;
        run(&mut n, 75_000, 75_500);
        assert_eq!(n.state(), State::Bump, "back after full screen");
        n.eyes = false;
        run(&mut n, 75_500, 80_000);
        assert_eq!(n.state(), State::Rest, "switched off");
    }

    #[test]
    fn a_new_song_shows_for_a_moment() {
        let mut n = notch(true);
        n.eyes = true;
        run(&mut n, 0, 3_000);
        n.set_around(640.0, false, 3_000);
        assert_eq!(n.state(), State::Pill);
        run(&mut n, 3_000, 60_000);
        assert_eq!(n.state(), State::Bump, "still playing, eyes only");
        n.set_around(640.0, false, 60_000);
        assert_eq!(n.state(), State::Bump, "not again for the same thing");
        n.set_around(640.0, true, 61_000);
        n.calm = true;
        n.set(State::Rest, 62_000);
        n.set_around(640.0, false, 63_000);
        assert_eq!(n.state(), State::Rest, "not over a full-screen app");
    }

    #[test]
    fn hover_shows_wings_and_one_click_opens() {
        let mut n = notch(true);
        run(&mut n, 0, 3_000);
        n.hover(true, 3_000);
        run(&mut n, 3_000, 3_400);
        assert_eq!((n.state(), n.island_geo()), (State::Bump, RectF { x: CAM.x - 40.0, y: 0.0, w: 265.0, h: 32.0 }));
        n.pointer_down(760.0, 10.0, false, 3_400);
        n.pointer_up(3_450);
        n.tick(3_460, 0.016);
        assert_eq!((n.state(), n.island_geo().w), (State::Open, 640.0));
        n.outside_press(3_500);
        assert_eq!(n.state(), State::Bump);
    }

    #[test]
    fn a_message_drops_a_strip_and_leaves_when_it_ends() {
        let mut n = notch(true);
        run(&mut n, 0, 3_000);
        n.set_around(640.0, false, 3_000);
        n.wake(3_000);
        n.tick(3_010, 0.016);
        assert_eq!((n.state(), n.island_geo()), (State::Pill, RectF { x: 606.0, y: 0.0, w: 300.0, h: 32.0 + camera::ROW }));
        n.set_around(640.0, true, 3_100);
        assert_eq!(n.state(), State::Bump);
    }

    #[test]
    fn over_a_full_screen_app_only_what_needs_an_answer_wakes_it() {
        let mut n = notch(false);
        n.set(State::Rest, 0);
        n.calm = true;
        n.wake(10);
        n.set_lyrics(Some("song".into()), 10);
        assert_eq!(n.state(), State::Rest);
        n.call(20);
        assert_eq!(n.state(), State::Pill);
        n.set(State::Rest, 30);
        n.key(Key::CtrlAltK, 40);
        assert_eq!(n.state(), State::Open);
    }

    #[test]
    fn other_edges_and_other_screens_use_its_own_notch() {
        let mut n = notch(false);
        n.move_to(Edge::Left, 100);
        for t in 0..200 { n.tick(100 + t * 16, 0.016); }
        assert_eq!((n.edge(), n.cam()), (Edge::Left, None));
        n.move_to(Edge::Top, 5_000);
        for t in 0..200 { n.tick(5_000 + t * 16, 0.016); }
        assert_eq!((n.edge(), n.cam()), (Edge::Top, Some(CAM)));
        assert_eq!(n.island_geo().x + n.island_geo().w / 2.0, 756.0, "snaps to the camera");
        // the lid closes: a monitor without a camera
        n.set_camera(None, 9_000);
        n.set_screen(Screen { w: 1920.0, h: 1080.0, taskbar: 0.0 }, 9_000);
        n.set(State::Rest, 9_000);
        n.tick(9_010, 0.016);
        assert_eq!((n.island_geo().w, n.island_geo().h), (60.0, 15.0));
    }
}

/// Pictures of every look around a camera, the camera marked: KAITO_CAMERA_PNG=folder cargo test --test camera_ui pictures
#[test]
fn pictures() {
    let Ok(dir) = std::env::var("KAITO_CAMERA_PNG") else { return };
    use kaito_notch::camera::{outline, sizes};
    use kaito_notch::ink::{to_skia, State};
    use skia_safe::{surfaces, Color, EncodedImageFormat, Paint, Rect};
    std::fs::create_dir_all(&dir).unwrap();
    for (cw, ch) in SIZES {
        let mut shots: Vec<(State, Show, Tab, fn(&mut Island))> = vec![(State::Rest, Show { pill: false, open: false, bump: false }, Tab::Today, |_| {})];
        for (name, f) in strips() { if name != "idle" { shots.push((State::Pill, PILL, Tab::Today, f)); } }
        shots.push((State::Bump, BUMP, Tab::Today, |_| {}));
        shots.push((State::Bump, BUMP, Tab::Today, |i| { i.s.mic = true; i.s.cam = true; }));
        for t in TABS { shots.push((State::Open, OPEN, t, |i| i.s = kaito_notch::ui::sample::State::sample())); }
        let small = shots.iter().filter(|s| s.0 != State::Open).count();
        let (cols, top) = (2, small.div_ceil(2) as f32 * 90.0);
        let mut s = surfaces::raster_n32_premul((1480, top as i32 + 3 * 350)).unwrap();
        s.canvas().clear(Color::from_rgb(0x7d, 0x95, 0xb8));
        let (mut a, mut b) = (0, 0);
        for (st, show, tab, f) in shots {
            let open = st == State::Open;
            let (k, h) = if open { b += 1; (b - 1, 350.0) } else { a += 1; (a - 1, 90.0) };
            let c = s.canvas();
            c.save();
            c.translate(((k % cols) as f32 * 740.0 - 80.0, (k / cols) as f32 * h + if open { top } else { 0.0 }));
            c.draw_rect(Rect::from_xywh(80.0, 0.0, 740.0, ch - 3.0), Paint::default().set_color(Color::from_argb(150, 240, 240, 245)));
            let mut i = around((cw, ch), true, f);
            i.camera = Some((cw, ch));
            i.tab = tab;
            i.animate(show, 1.0, true);
            let (pw, oh) = i.measure(Edge::Top);
            let cam = RectF { x: 450.0 - cw / 2.0, y: 0.0, w: cw, h: ch };
            let (w, h) = sizes(cam, st, pw, i.wide(), oh, 0.0);
            let mut p = Paint::default();
            p.set_anti_alias(true);
            c.save();
            c.translate((450.0 - w / 2.0, 0.0));
            c.draw_path(&to_skia(&outline(cam, w, h)), &p);
            c.restore();
            i.paint(c, RectF { x: 450.0 - w / 2.0, y: 0.0, w, h }, Edge::Top, oh, pw, EyePose::default(), 1000);
            kaito_notch::camera::paint_marked(c, cam);
            c.restore();
        }
        let png = s.image_snapshot().encode(None, EncodedImageFormat::PNG, None).unwrap();
        std::fs::write(format!("{dir}/camera-{cw}x{ch}.png"), png.as_bytes()).unwrap();
    }
}
