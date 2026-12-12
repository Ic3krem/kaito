//! The artifact's state machine (index.html set/detach/aim/land/release, pointer + idle handlers), no Win32.
use kaito_notch::ink::{Edge, State};
use kaito_notch::notch::{Event, Key, Notch, Screen};

const SCREEN: Screen = Screen { w: 1920.0, h: 1080.0, taskbar: 40.0 };

fn settle(n: &mut Notch, now: &mut u64) {
    for _ in 0..400 {
        *now += 16;
        if !n.tick(*now, 0.016) { break; }
    }
}
fn click(n: &mut Notch, x: f32, y: f32, now: &mut u64) {
    n.pointer_down(x, y, false, *now);
    *now += 50;
    n.pointer_up(*now);
}
fn centre(n: &Notch) -> (f32, f32) {
    let g = n.island_geo();
    (g.x + g.w / 2.0, g.y + g.h / 2.0)
}
fn fresh() -> (Notch, u64) {
    let mut now = 1_000;
    let mut n = Notch::new(SCREEN, now);
    settle(&mut n, &mut now);
    (n, now)
}
fn drag(n: &mut Notch, from: (f32, f32), to: (f32, f32), now: &mut u64) {
    n.pointer_down(from.0, from.1, false, *now);
    for i in 1..=20 {
        *now += 16;
        let t = i as f32 / 20.0;
        n.pointer_move(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, *now);
        n.tick(*now, 0.016);
    }
}

#[test]
fn starts_as_pill_top_centre() {
    let (n, _) = fresh();
    assert_eq!(n.state(), State::Pill);
    assert_eq!(n.edge(), Edge::Top);
    let g = n.island_geo();
    assert!((g.x + g.w / 2.0 - 960.0).abs() < 0.5 && g.y == 0.0 && (g.h - 36.0).abs() < 0.5, "{g:?}");
}

#[test]
fn click_cycle_rest_bump_pill_open() {
    let (mut n, mut now) = fresh();
    n.key(Key::Esc, now);
    settle(&mut n, &mut now);
    now += 10_001;
    n.timer(now);
    assert_eq!(n.state(), State::Rest);
    let c = centre(&n);
    click(&mut n, c.0, c.1, &mut now);
    assert_eq!(n.state(), State::Bump);
    click(&mut n, c.0, c.1, &mut now);
    assert_eq!(n.state(), State::Pill);
    click(&mut n, c.0, c.1, &mut now);
    assert_eq!(n.state(), State::Open);
}

#[test]
fn side_edge_has_no_pill() {
    let (mut n, mut now) = fresh();
    n.move_to(Edge::Left, now);
    settle(&mut n, &mut now);
    assert_eq!(n.state(), State::Bump);
    let c = centre(&n);
    click(&mut n, c.0, c.1, &mut now);
    assert_eq!(n.state(), State::Open);
}

#[test]
fn outside_press_open_goes_pill() {
    let (mut n, mut now) = fresh();
    n.key(Key::Enter, now);
    assert_eq!(n.state(), State::Open);
    n.outside_press(now);
    assert_eq!(n.state(), State::Pill);
}

#[test]
fn double_click_open_goes_bump() {
    let (mut n, now) = fresh();
    n.key(Key::Enter, now);
    n.double_click(false, now);
    assert_eq!(n.state(), State::Bump);
}

#[test]
fn double_click_on_control_ignored() {
    let (mut n, now) = fresh();
    n.key(Key::Enter, now);
    n.double_click(true, now);
    assert_eq!(n.state(), State::Open);
}

#[test]
fn idle_pill_bump_rest_timings() {
    let (mut n, mut now) = fresh();
    let t0 = n.last_use();
    n.timer(t0 + 4_999);
    assert_eq!(n.state(), State::Pill);
    n.timer(t0 + 5_001);
    assert_eq!(n.state(), State::Bump);
    now = t0 + 5_001;
    settle(&mut n, &mut now);
    n.timer(n.last_use() + 9_999);
    assert_eq!(n.state(), State::Bump);
    n.timer(n.last_use() + 10_001);
    assert_eq!(n.state(), State::Rest);
}

#[test]
fn open_idle_15s() {
    let (mut n, now) = fresh();
    n.key(Key::Enter, now);
    n.timer(now + 14_999);
    assert_eq!(n.state(), State::Open);
    n.timer(now + 15_001);
    assert_eq!(n.state(), State::Bump);
}

#[test]
fn hover_pauses_idle() {
    let (mut n, mut now) = fresh();
    n.hover(true, now);
    now += 200;
    n.timer(now);
    n.timer(now + 60_000);
    assert_eq!(n.state(), State::Pill);
}

#[test]
fn hover_intent_180ms() {
    let (mut n, mut now) = fresh();
    n.key(Key::Esc, now);
    settle(&mut n, &mut now);
    n.hover(true, now);
    n.timer(now + 179);
    assert!(!n.hovering());
    n.timer(now + 180);
    assert!(n.hovering());
    n.tick(now + 196, 0.016);
    let mut t = now + 196;
    settle(&mut n, &mut t);
    let g = n.island_geo();
    assert!((g.w - 64.0).abs() < 0.5 && (g.h - 24.0).abs() < 0.5, "hover bump {g:?}");
}

#[test]
fn drag_under_8px_is_click() {
    let (mut n, mut now) = fresh();
    let c = centre(&n);
    n.pointer_down(c.0, c.1, false, now);
    n.pointer_move(c.0 + 5.0, c.1 + 5.0, now + 10);
    now += 20;
    n.pointer_up(now);
    assert_eq!(n.state(), State::Open);
}

#[test]
fn pull_release_over_60_opens() {
    let (mut n, mut now) = fresh();
    n.key(Key::Esc, now);
    settle(&mut n, &mut now);
    let c = centre(&n);
    drag(&mut n, c, (c.0, 80.0), &mut now);
    assert_eq!(n.state(), State::Pull);
    n.pointer_up(now);
    assert_eq!(n.state(), State::Open);
}

#[test]
fn drag_91px_off_edge_detaches_blob() {
    let (mut n, mut now) = fresh();
    let c = centre(&n);
    drag(&mut n, c, (c.0, c.1 + 95.0), &mut now);
    assert_eq!(n.state(), State::Float);
    assert!(n.blob_geo().is_some());
}

#[test]
fn blob_lands_within_48px_of_left_edge() {
    let (mut n, mut now) = fresh();
    let c = centre(&n);
    drag(&mut n, c, (500.0, 500.0), &mut now);
    drag_more(&mut n, (500.0, 500.0), (40.0, 500.0), &mut now);
    assert_eq!(n.edge(), Edge::Left);
    assert_ne!(n.state(), State::Float);
}
fn drag_more(n: &mut Notch, from: (f32, f32), to: (f32, f32), now: &mut u64) {
    for i in 1..=20 {
        *now += 16;
        let t = i as f32 / 20.0;
        n.pointer_move(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, *now);
        n.tick(*now, 0.016);
    }
}

#[test]
fn release_mid_screen_flies_to_nearest_edge() {
    let (mut n, mut now) = fresh();
    let c = centre(&n);
    drag(&mut n, c, (1800.0, 540.0), &mut now);
    n.pointer_up(now);
    settle(&mut n, &mut now);
    assert_eq!(n.edge(), Edge::Right);
    assert!(n.blob_geo().is_none());
    assert_ne!(n.state(), State::Float);
}

#[test]
fn capture_lost_releases_blob() {
    let (mut n, mut now) = fresh();
    let c = centre(&n);
    drag(&mut n, c, (900.0, 600.0), &mut now);
    n.capture_lost(now);
    settle(&mut n, &mut now);
    assert_eq!(n.edge(), Edge::Bottom);
    assert_ne!(n.state(), State::Float);
}

#[test]
fn long_press_500ms_still() {
    let (mut n, now) = fresh();
    let c = centre(&n);
    n.pointer_down(c.0, c.1, false, now);
    n.timer(now + 499);
    assert!(n.take_events().is_empty());
    n.timer(now + 500);
    assert_eq!(n.take_events(), vec![Event::OpenMenu]);
    n.pointer_up(now + 600);
    assert_eq!(n.state(), State::Pill, "a long press is not also a click");
}

#[test]
fn long_press_cancelled_by_drag() {
    let (mut n, now) = fresh();
    let c = centre(&n);
    n.pointer_down(c.0, c.1, false, now);
    n.pointer_move(c.0 + 20.0, c.1, now + 100);
    n.timer(now + 600);
    assert!(n.take_events().is_empty());
}

#[test]
fn bottom_edge_uses_work_area() {
    let (mut n, mut now) = fresh();
    n.move_to(Edge::Bottom, now);
    settle(&mut n, &mut now);
    let g = n.island_geo();
    assert!((g.y + g.h - 1040.0).abs() < 0.5, "{g:?}");
}

#[test]
fn display_change_reclamps() {
    let (mut n, mut now) = fresh();
    n.move_to(Edge::Right, now);
    settle(&mut n, &mut now);
    n.set_screen(Screen { w: 1280.0, h: 720.0, taskbar: 48.0 }, now);
    settle(&mut n, &mut now);
    let g = n.island_geo();
    assert!(g.x + g.w <= 1280.0 + 0.5 && g.y + g.h <= 720.0 - 48.0 - 16.0 + 0.5, "{g:?}");
}

#[test]
fn rapid_state_changes_end_in_last() {
    let (mut n, mut now) = fresh();
    let c = centre(&n);
    click(&mut n, c.0, c.1, &mut now); // open
    n.key(Key::Esc, now);
    n.tick(now + 16, 0.016);
    n.key(Key::Enter, now + 40); // bump -> pill
    n.key(Key::Enter, now + 60); // pill -> open
    n.key(Key::Esc, now + 80);
    now += 100;
    settle(&mut n, &mut now);
    assert_eq!(n.state(), State::Bump);
    let g = n.island_geo();
    assert!((g.w - 56.0).abs() < 0.5 && (g.h - 20.0).abs() < 0.5, "{g:?}");
}

#[test]
fn settled_means_no_deadline_but_idle() {
    let (mut n, mut now) = fresh();
    assert!(!n.tick(now + 16, 0.016));
    now += 16;
    assert_eq!(n.next_deadline(), Some(n.last_use() + 5_000));
    let _ = now;
}

#[test]
fn show_flags_follow_shape() {
    let (mut n, mut now) = fresh();
    assert_eq!(n.show(), (true, false, false), "settled pill shows its head");
    n.set(State::Open, now);
    n.tick(now, 0.016);
    assert!(!n.show().1, "open content waits until the shape is 90% grown");
    settle(&mut n, &mut now);
    assert_eq!(n.show(), (true, true, false));
    n.set(State::Bump, now);
    settle(&mut n, &mut now);
    assert_eq!(n.show(), (false, false, true));
}

#[test]
fn open_while_island_open_sinks_to_bump() {
    let mut n = kaito_notch::notch::Notch::new(kaito_notch::notch::Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, 0);
    n.set(kaito_notch::ink::State::Open, 0);
    n.sink_for_menu(10);
    assert_eq!(n.state(), kaito_notch::ink::State::Bump);
    n.set(kaito_notch::ink::State::Pill, 20);
    n.sink_for_menu(30);
    assert_eq!(n.state(), kaito_notch::ink::State::Pill, "only an open island sinks");
}

// ---------- lyrics keep the pill ----------
fn idle(n: &mut Notch, ms: u64, now: &mut u64) {
    *now += ms;
    n.timer(*now);
    settle(n, now);
}

#[test]
fn lyrics_keep_the_pill_up() {
    let (mut n, mut now) = fresh();
    n.set_lyrics(Some("song-a".into()), now);
    idle(&mut n, 60_000, &mut now);
    assert_eq!(n.state(), State::Pill, "no idle bump while lyrics play");
    n.set_lyrics(None, now);
    idle(&mut n, 6_000, &mut now);
    assert_eq!(n.state(), State::Bump, "song ended: normal idle again");
}

#[test]
fn lyrics_starting_bring_the_pill_back() {
    let (mut n, mut now) = fresh();
    idle(&mut n, 6_000, &mut now);
    idle(&mut n, 11_000, &mut now);
    assert_eq!(n.state(), State::Rest);
    n.set_lyrics(Some("song-a".into()), now);
    assert_eq!(n.state(), State::Pill);
}

#[test]
fn double_tap_bumps_lyrics_away_until_the_next_song() {
    let (mut n, mut now) = fresh();
    n.set_lyrics(Some("song-a".into()), now);
    let c = centre(&n);
    click(&mut n, c.0, c.1, &mut now); // first tap of the double tap opens
    n.double_click(false, now);
    settle(&mut n, &mut now);
    assert_eq!(n.state(), State::Bump);
    n.set_lyrics(Some("song-a".into()), now); // same song keeps reporting
    idle(&mut n, 3_000, &mut now);
    assert_eq!(n.state(), State::Bump, "dismissed for this song");
    n.set_lyrics(Some("song-b".into()), now);
    assert_eq!(n.state(), State::Pill, "next song shows lyrics again");
}

#[test]
fn open_with_lyrics_idles_back_to_the_pill() {
    let (mut n, mut now) = fresh();
    n.set_lyrics(Some("song-a".into()), now);
    let c = centre(&n);
    click(&mut n, c.0, c.1, &mut now);
    settle(&mut n, &mut now);
    assert_eq!(n.state(), State::Open);
    idle(&mut n, 60_000, &mut now);
    assert_eq!(n.state(), State::Pill);
}

#[test]
fn long_press_off_never_opens_menu() {
    let (mut n, mut now) = fresh();
    n.long_press = None;
    let (x, y) = centre(&n);
    n.pointer_down(x, y, false, now);
    now += 2_000;
    n.tick(now, 0.016);
    assert!(n.take_events().is_empty());
}


#[test]
fn opening_from_rest_hands_over_to_the_round_outline_quickly() {
    let (mut n, mut now) = fresh();
    n.set(State::Rest, now);
    settle(&mut n, &mut now);
    assert_eq!(n.rest_mix(), 1.0);
    n.set(State::Open, now);
    for _ in 0..15 { now += 16; n.tick(now, 0.016); } // 0.24 s
    assert_eq!(n.rest_mix(), 0.0, "the faceted liquid outline must be gone while the island is still growing");
}
