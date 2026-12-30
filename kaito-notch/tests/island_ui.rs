//! Island content rules from the artifact (top(), measure(), applyAI(), look()) and the text field.
use kaito_notch::ink::Edge;
use kaito_notch::ui::eyes::{look, EyePose};
use kaito_notch::ui::island::{Island, Tab, TopKind};
use kaito_notch::ui::sample::{Meet, Toast};
use kaito_notch::ui::text_input::TextInput;

fn island() -> Island { Island::sample() }

#[test]
fn top_line_priority_matches_artifact() {
    let mut i = island();
    // sample: one approval waiting
    assert_eq!(i.top_line(0).text, "Builder needs you");
    i.s.apps.clear();
    i.s.mus.play = false;
    assert_eq!(i.top_line(0).text, "3 agents working");
    i.s.mus.play = true;
    assert_eq!(i.top_line(0).text, "Late Night Drive");
    assert!(i.top_line(0).music);
    i.s.pomo.run = true;
    assert_eq!(i.top_line(0).text, "Focus 25:00");
    i.s.toast = Some(Toast { kind: TopKind::Done, text: "Writer finished".into(), act: Some("Open".into()), until: 10_000 });
    assert_eq!(i.top_line(0).act.as_deref(), Some("Open"));
    i.s.meet = Some(Meet { title: "Standup".into(), left_s: 299, join: None, id: None });
    let t = i.top_line(0);
    assert_eq!((t.text.as_str(), t.act.as_deref()), ("Standup in 4:59", Some("Join")));
    i.s.apps.push(kaito_notch::ui::sample::App { who: "Builder".into(), cmd: "rm -rf build/".into(), ..Default::default() });
    assert_eq!(i.top_line(0).text, "Builder needs you");
    i.s.toast = Some(Toast { kind: TopKind::Vol, text: "70%".into(), act: None, until: 10_000 });
    assert_eq!(i.top_line(0).kind, TopKind::Vol);
    i.s.game = Some(kaito_notch::notch::GameMode::Stats);
    assert_eq!(i.top_line(0).text, if cfg!(target_os = "macos") { "CPU 34% · RAM 9.8 GB" } else { "CPU 34% · GPU 71% · RAM 9.8 GB" });
}

#[test]
fn pill_width_capped() {
    let mut i = island();
    i.s.apps.clear();
    i.s.toast = Some(Toast { kind: TopKind::Done, text: "x".repeat(300), act: None, until: 10_000 });
    let (w, _) = i.measure(Edge::Top);
    assert!(w <= 560.0, "{w}");
}

#[test]
fn open_height_follows_tab() {
    let mut i = island();
    let (_, top) = i.measure(Edge::Top);
    assert!((top - 195.0).abs() < 0.5, "top open height {top}");
    i.s.shelf.push("Q4-report.pdf".into());
    let (_, with_shelf) = i.measure(Edge::Top);
    assert!(with_shelf > top, "shelf row adds height");
    i.s.shelf.clear();
    i.tab = Tab::Today;
    let (_, today_side) = i.measure(Edge::Left);
    i.tab = Tab::Music;
    let (_, music_side) = i.measure(Edge::Left);
    assert_ne!(today_side, music_side, "side panes stack: height follows the tab");
}

#[test]
fn ai_off_hides_agent_tabs() {
    let mut i = island();
    i.tab = Tab::Agents;
    i.set_ai(false);
    assert_eq!(i.tabs(), vec![Tab::Today, Tab::Music]);
    assert_eq!(i.tab, Tab::Today);
}

#[test]
fn tell_kaito_with_ai_quick_add_without() {
    let mut i = island();
    // AI on: the box is the chat, with Chat (approvals too) and Agents tabs
    let keys = if cfg!(target_os = "macos") { "Ctrl+Option+K" } else { "Ctrl+Alt+K" };
    assert_eq!(i.ask_placeholder(), format!("Ask Kaito…   {keys}"));
    assert_eq!(i.tabs(), vec![Tab::Today, Tab::Chat, Tab::Agents, Tab::Music]);
    i.set_ai(false);
    assert_eq!(i.ask_placeholder(), "Quick add: task, reminder or event…");
}

#[test]
fn eyes_follow_cursor_max_3px() {
    let p: EyePose = look(Some((1000.0, 400.0)), (960.0, 10.0), false, 1_000, 900, false);
    assert!(p.dx.hypot(p.dy / 0.8) <= 3.0 + 1e-3, "{p:?}");
    assert!(p.dy > 0.0 && !p.sleepy);
    let side = look(Some((300.0, 500.0)), (10.0, 500.0), true, 1_000, 900, false);
    assert!(side.dx <= 2.0 + 1e-3);
    let far = look(Some((1900.0, 1000.0)), (960.0, 10.0), false, 1_000, 900, false);
    assert_eq!((far.dx, far.dy), (0.0, 0.0), "beyond 500 px the eyes rest");
}

#[test]
fn eyes_sleepy_after_20s() {
    assert!(!look(None, (0.0, 0.0), false, 20_000, 0, false).sleepy);
    assert!(look(None, (0.0, 0.0), false, 20_001, 0, false).sleepy);
    assert!(!look(None, (0.0, 0.0), false, 20_001, 0, true).sleepy, "hover keeps them awake");
}

#[test]
fn text_input_edit_ops() {
    let mut t = TextInput::new(500);
    t.insert("hello");
    t.backspace();
    assert_eq!(t.text(), "hell");
    t.home();
    t.backspace();
    assert_eq!(t.text(), "hell", "backspace at 0 does nothing");
    t.select_all();
    t.insert("new");
    assert_eq!(t.text(), "new");
    t.paste("a\r\nb");
    assert_eq!(t.text(), "newa b", "newlines become spaces");
    t.select_all();
    t.insert(&"x".repeat(600));
    assert_eq!(t.text().chars().count(), 500, "capped");
    t.select_all();
    assert_eq!(t.cut(), "x".repeat(500));
    assert_eq!(t.text(), "");
    t.insert("ab");
    t.left(false);
    t.insert("é");
    assert_eq!(t.text(), "aéb");
    t.undo();
    assert_eq!(t.text(), "ab");
}

#[test]
fn task_title_shown_literally() {
    let mut i = island();
    i.s.tasks.insert(0, kaito_notch::ui::sample::Task { t: "<b>x</b>".into(), ..Default::default() });
    assert!(i.visible_task_titles().contains(&"<b>x</b>".to_string()));
}

// ---- live tasks (kaito-core) ----
use kaito_notch::ui::island::{Hit, InputId};
use serde_json::json;

fn live() -> Island {
    let mut i = island();
    i.set_tasks_from_core(&json!([
        {"id": 7, "title": "Ship notch", "column": "todo", "due": null, "tag": ""},
        {"id": 8, "title": "Old one", "column": "done", "due": null, "tag": ""},
        {"id": 9, "title": "Doing it", "column": "doing", "due": null, "tag": ""}
    ]));
    i
}

#[test]
fn core_list_replaces_tasks() {
    let i = live();
    assert_eq!(i.live, Some(true));
    assert_eq!(i.s.tasks.iter().map(|t| (t.id, t.d)).collect::<Vec<_>>(), vec![(Some(7), false), (Some(8), true), (Some(9), false)]);
}

#[test]
fn live_tick_sends_move() {
    let mut i = live();
    i.click(Hit::Task(0), 0.0, 0);
    assert!(i.s.tasks[0].d, "ticks at once");
    assert_eq!(i.core_out, vec![("tasks.move".to_string(), json!({"id": 7, "column": "done"}))]);
    i.core_out.clear();
    i.click(Hit::Task(1), 0.0, 0);
    assert_eq!(i.core_out, vec![("tasks.move".to_string(), json!({"id": 8, "column": "todo"}))]);
}

#[test]
fn live_add_and_quick_add_send_add() {
    let mut i = live();
    i.add.insert("Buy milk");
    i.submit(InputId::AddTask, 0);
    i.set_ai(false);
    i.ask.insert("Call Rafa");
    i.submit(InputId::Ask, 0);
    assert_eq!(i.core_out, vec![
        ("tasks.add".to_string(), json!({"title": "Buy milk"})),
        ("tasks.add".to_string(), json!({"title": "Call Rafa"})),
    ]);
    assert_eq!(i.s.tasks.len(), 3, "the list waits for tasks.changed");
}

#[test]
fn offline_sends_nothing() {
    let mut i = live();
    i.live = Some(false);
    i.add.insert("Lost?");
    i.submit(InputId::AddTask, 0);
    i.click(Hit::Task(0), 0.0, 0);
    assert!(i.core_out.is_empty());
    assert_eq!(i.add.text(), "Lost?", "typed text kept while offline");
}

#[test]
fn sample_mode_stays_local() {
    let mut i = island();
    i.add.insert("Local");
    i.submit(InputId::AddTask, 0);
    assert!(i.core_out.is_empty());
    assert_eq!(i.s.tasks[0].t, "Local");
}

// ---- live Windows signals ----
use kaito_notch::signals::{MediaCmd, NowPlaying, Power, Signal};
use std::time::Instant;

fn power(percent: u8, on_ac: bool) -> Signal { Signal::Battery(Some(Power { percent, charging: on_ac, on_ac })) }

#[test]
fn volume_toast_only_for_user_changes() {
    let mut i = island();
    assert!(!i.apply_signal(Signal::Volume { level: 40, muted: false, user_change: false }, 0));
    assert_eq!(i.s.vol, 40);
    assert!(i.s.toast.is_none(), "our own slider / first read: no toast");
    assert!(i.apply_signal(Signal::Volume { level: 50, muted: false, user_change: true }, 0));
    assert_eq!(i.s.toast.as_ref().map(|t| (t.kind, t.text.as_str())), Some((TopKind::Vol, "50%")));
    i.apply_signal(Signal::Volume { level: 50, muted: true, user_change: true }, 0);
    assert_eq!(i.s.toast.as_ref().unwrap().text, "Muted");
}

#[test]
fn battery_low_toast_below_20_not_charging() {
    let mut i = island();
    assert!(!i.apply_signal(power(25, false), 0), "first reading never toasts");
    assert!(i.apply_signal(power(19, false), 0));
    assert_eq!(i.s.toast.as_ref().map(|t| (t.kind, t.text.as_str())), Some((TopKind::Low, "Battery low · 19%")));
    i.s.toast = None;
    assert!(!i.apply_signal(power(18, false), 0), "once per drop below 20");
    assert!(i.apply_signal(power(18, true), 0), "plugged in");
    assert_eq!(i.s.toast.as_ref().map(|t| (t.kind, t.text.as_str())), Some((TopKind::Chg, "Charging · 18%")));
    i.s.toast = None;
    assert!(!i.apply_signal(power(15, true), 0), "charging: no low toast");
}

#[test]
fn desktop_has_no_battery_icon() {
    let mut i = island();
    i.apply_signal(Signal::Battery(None), 0);
    assert!(i.s.bat.is_none());
}

#[test]
fn media_none_falls_back_to_agents_line() {
    let mut i = island();
    i.s.apps.clear();
    let np = NowPlaying { app_id: "Spotify.exe".into(), app_name: "Spotify".into(), title: "Real Song".into(), artist: "Real Artist".into(), album: String::new(),
        duration_ms: 200_000, position_ms: 30_000, position_at: Instant::now(), rate: 1.0, playing: true, cover: None };
    i.apply_signal(Signal::Media(Some(np)), 0);
    let t = i.top_line(0);
    assert_eq!((t.text.as_str(), t.music), ("Real Song", true));
    i.apply_signal(Signal::Media(None), 0);
    assert_eq!(i.top_line(0).text, "3 agents working");
}

#[test]
fn live_media_buttons_send_commands() {
    let mut i = island();
    i.apply_signal(Signal::Media(None), 0);
    i.click(Hit::MPlay, 0.0, 0);
    i.click(Hit::MNext, 0.0, 0);
    i.click(Hit::MPrev, 0.0, 0);
    assert_eq!(i.media_out, vec![MediaCmd::PlayPause, MediaCmd::Next, MediaCmd::Previous]);
}

// ---- lyrics ----
use kaito_notch::lyrics::Lyrics;

fn playing(title: &str, at_ms: u64) -> NowPlaying {
    NowPlaying { app_id: "Spotify.exe".into(), app_name: "Spotify".into(), title: title.into(), artist: "Artist".into(), album: "Album".into(),
        duration_ms: 200_000, position_ms: at_ms, position_at: Instant::now(), rate: 1.0, playing: true, cover: None }
}
fn synced() -> Lyrics {
    Lyrics { synced: vec![(10_000, "First line".into()), (20_000, "A much longer second line of the song".into())], plain: None, instrumental: false }
}

#[test]
fn lookup_off_sends_nothing() {
    let mut i = island();
    i.apply_signal(Signal::Media(Some(playing("Song", 0))), 0);
    assert!(i.lyrics_out.is_empty(), "not asked yet: nothing leaves the PC");
    i.lyrics_pref = Some(false);
    i.apply_signal(Signal::Media(Some(playing("Other", 0))), 0);
    assert!(i.lyrics_out.is_empty(), "off: nothing leaves the PC");
    i.lyrics_pref = Some(true);
    i.apply_signal(Signal::Media(Some(playing("Third", 0))), 0);
    i.apply_signal(Signal::Media(Some(playing("Third", 5_000))), 0);
    assert_eq!(i.lyrics_out.len(), 1, "one lookup per song");
}

#[test]
fn pill_shows_current_lyric_line() {
    let mut i = island();
    i.s.apps.clear();
    i.lyrics_pref = Some(true);
    let np = playing("Song", 15_000);
    let key = kaito_notch::lyrics::Query::of(&np).key();
    i.apply_signal(Signal::Media(Some(np)), 0);
    i.apply_signal(Signal::Lyrics(key.clone(), Some(synced())), 0);
    assert_eq!(i.top_line(0).text, "First line");
    i.apply_signal(Signal::Media(Some(playing("Song", 5_000))), 0);
    assert_eq!(i.top_line(0).text, "Song", "before the first line: the title");
    assert_eq!(i.next_lyric_in(), Some(5_000));
    i.apply_signal(Signal::Lyrics("someone else".into(), Some(synced())), 0);
    assert_eq!(i.top_line(0).text, "Song");
}

#[test]
fn pill_width_fixed_per_song() {
    let mut i = island();
    i.s.apps.clear();
    i.lyrics_pref = Some(true);
    let np = playing("Song", 15_000);
    let key = kaito_notch::lyrics::Query::of(&np).key();
    i.apply_signal(Signal::Media(Some(np)), 0);
    i.apply_signal(Signal::Lyrics(key, Some(synced())), 0);
    let w1 = i.measure(Edge::Top).0;
    i.apply_signal(Signal::Media(Some(playing("Song", 25_000))), 0);
    assert_eq!(i.top_line(0).text, "A much longer second line of the song");
    assert_eq!(i.measure(Edge::Top).0, w1);
}

#[test]
fn lyrics_consent_strip_answers_once() {
    let mut i = island();
    i.apply_signal(Signal::Media(Some(playing("Song", 0))), 0);
    i.tab = Tab::Music;
    let asked_h = i.measure(Edge::Top).1;
    i.click(Hit::LyricsYes, 0.0, 0);
    assert_eq!(i.lyrics_pref, Some(true));
    assert_eq!(i.pref_out, Some(true));
    assert_eq!(i.lyrics_out.len(), 1, "looks up the song now playing");
    assert!(i.measure(Edge::Top).1 < asked_h, "strip gone");
}

// ---- meetings (Task 10)
use kaito_notch::calendar::iso_ms;
use kaito_notch::ui::island::Action;

fn standup(join: Option<&str>) -> serde_json::Value {
    serde_json::json!([{"id":"m1","title":"Standup","start":"2026-12-14T09:00:00Z","end":"2026-12-14T09:15:00Z",
        "allDay":false,"joinUrl":join,"provider":"local"}])
}

fn quiet() -> Island { let mut i = island(); i.s.apps.clear(); i.s.mus.play = false; i }

#[test]
fn live_meeting_countdown_now_and_join() {
    let start = iso_ms("2026-12-14T09:00:00Z").unwrap();
    let mut i = quiet();
    i.set_events(&standup(Some("https://zoom.us/j/1")), start - 16 * 60_000);
    assert!(i.s.meet.is_none(), "not yet: 16 min before");
    i.refresh_meeting(start - 90_000);
    let t = i.top_line(0);
    assert_eq!((t.text.as_str(), t.kind, t.act.as_deref()), ("Standup in 1:30", TopKind::Meet, Some("Join")));
    i.refresh_meeting(start + 60_000);
    assert_eq!(i.top_line(0).text, "Standup now");
    assert_eq!(i.click(Hit::Pact, 0.0, 0), Action::OpenUrl("https://zoom.us/j/1".into()));
    i.refresh_meeting(start + 61_000);
    assert!(i.s.meet.is_none(), "Join dismisses it");
    i.second(10_000); // the sample countdown no longer runs once the calendar is live
    i.refresh_meeting(start + 5 * 60_000);
    assert!(i.s.meet.is_none(), "gone 5 min after the start");
}

#[test]
fn no_join_button_without_link() {
    let start = iso_ms("2026-12-14T09:00:00Z").unwrap();
    let mut i = quiet();
    i.set_events(&standup(None), start - 60_000);
    assert_eq!(i.top_line(0).act, None);
    assert_eq!(i.click(Hit::Pact, 0.0, 0), Action::Relayout);
}

#[test]
fn meeting_outranks_music_but_not_approval() {
    let start = iso_ms("2026-12-14T09:00:00Z").unwrap();
    let mut i = island(); // sample: an approval waiting and music playing
    i.set_events(&standup(None), start - 60_000);
    assert_eq!(i.top_line(0).text, "Builder needs you");
    i.s.apps.clear();
    assert_eq!(i.top_line(0).text, "Standup in 1:00");
}

#[test]
fn calendar_wake_and_requests() {
    let start = iso_ms("2026-12-14T09:00:00Z").unwrap();
    let mut i = quiet();
    assert_eq!(i.next_meeting_in(start), None, "sample mode: no calendar timer");
    i.set_events(&standup(None), start - 20 * 60_000);
    assert_eq!(i.next_meeting_in(start - 20 * 60_000), Some(5 * 60_000));
    i.click(Hit::CalDay(start.div_euclid(86_400_000)), 0.0, 0); // that December, whatever today is
    i.live = Some(true);
    i.request_calendar(start);
    let kinds: Vec<_> = i.core_out.iter().map(|(k, d)| (k.as_str(), d.clone())).collect();
    assert_eq!(kinds[0].0, "calendar.range");
    // 8 days each way for the menu's week, widened to the notch's month grid (Sun Nov 29 .. Sat Jan 9)
    let (from, to) = (kinds[0].1["from"].as_str().unwrap().to_string(), kinds[0].1["to"].as_str().unwrap().to_string());
    assert!(from.as_str() <= "2026-11-29T12:00:00Z" && from.as_str() >= "2026-11-28T00:00:00Z", "{from}");
    assert!(to.as_str() >= "2027-01-09T12:00:00Z" && to.as_str() <= "2027-01-11T00:00:00Z", "{to}");
    assert_eq!(kinds[1].0, "calendar.accounts");
}

#[test]
fn calendar_error_flag_from_accounts() {
    let mut i = quiet();
    i.set_accounts(&serde_json::json!([{"provider":"ics","account":"a","status":"ok"},{"provider":"ics","account":"b","status":"error"}]));
    assert!(i.cal_err);
    i.set_accounts(&serde_json::json!([]));
    assert!(!i.cal_err);
}

// ---------- Task 12: drop files on the island ----------
use kaito_notch::ui::island::{Show, Zone};

/// Open the island on the top edge and paint it once, so its zones register for hit-testing.
fn painted_open(i: &mut Island) -> kaito_notch::notch::RectF {
    use kaito_notch::ink::State;
    use kaito_notch::notch::{Notch, Screen};
    let mut t = 1_000;
    let mut n = Notch::new(Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, t);
    n.set(State::Open, t);
    let (w, h) = i.measure(n.edge());
    n.set_content_size(w, h);
    for _ in 0..600 { t += 16; if !n.tick(t, 0.016) { break; } }
    i.animate(Show { pill: false, open: true, bump: false }, 1.0, true);
    let mut s = skia_safe::surfaces::raster_n32_premul((1280, 400)).unwrap();
    let g = n.island_geo();
    i.paint(s.canvas(), g, n.edge(), n.open_h(), n.pill_w(), EyePose::default(), t);
    g
}

fn zone_center(i: &mut Island, z: Zone) -> (f32, f32) {
    let g = painted_open(i);
    // scan the island for the zone's hit area
    for y in (g.y as i32..(g.y + g.h) as i32).step_by(4) {
        for x in (g.x as i32..(g.x + g.w) as i32).step_by(4) {
            if i.drag_over(x as f32, y as f32) == Some(z) { return (x as f32 + 20.0, y as f32 + 20.0); }
        }
    }
    panic!("zone {z:?} not painted");
}

#[test]
fn drag_enter_opens_with_zones() {
    let mut i = island();
    assert!(i.drag_enter(), "asks the host to open the island");
    assert!(i.s.dropping);
    // no agents yet: the whole pane is the shelf zone
    let p = zone_center(&mut i, Zone::Park);
    assert_eq!(i.drag_over(p.0, p.1), Some(Zone::Park));
    assert_eq!(i.hot, Some(Zone::Park), "zone under the cursor lights up");
}

#[test]
fn park_adds_chips_keeps_paths() {
    let mut i = island();
    i.drag_enter();
    let files = vec![std::path::PathBuf::from(r"C:\Users\me\Docs\Q4 report.pdf"), std::path::PathBuf::from(r"D:\x\notes.txt")];
    i.drop_files(Zone::Park, files.clone(), 0);
    assert!(!i.s.dropping);
    assert_eq!(i.s.shelf, files.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(), "full paths kept; files never move");
    assert!(files.iter().all(|p| p.to_string_lossy().contains(":\\")));
    assert_eq!(i.tab, Tab::Today);
}

#[test]
fn give_with_ai_off_shows_notice() {
    let mut i = island();
    i.set_ai(false);
    i.drag_enter();
    i.drop_files(Zone::Kaito, vec![std::path::PathBuf::from(r"C:\a.pdf")], 0);
    assert!(i.s.shelf.is_empty(), "keeps nothing");
    i.s.shelf.push(r"C:\b.pdf".into());
    i.click(kaito_notch::ui::island::Hit::Give(0), 0.0, 0);
    assert_eq!(i.s.shelf.len(), 1, "a parked file stays parked while AI is off");
    assert_eq!(i.s.toast.as_ref().map(|t| t.text.as_str()), Some("Turn on AI agents to give files to Kaito"));
    i.s.apps.clear(); // a waiting approval outranks toasts, as the artifact's top()
    assert_eq!(i.top_line(0).text, "Turn on AI agents to give files to Kaito");
}

#[test]
fn drag_leave_restores() {
    let mut i = island();
    i.drag_enter();
    i.drag_leave();
    assert!(!i.s.dropping);
    assert_eq!(i.hot, None);
    assert!(i.s.shelf.is_empty());
}

/// Look check: out/shots/drop-{zones,shelf}.png
#[test]
#[ignore]
fn drop_shots() {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/shots");
    let mut i = island();
    i.s.apps.clear();
    i.drag_enter();
    let (x, y) = zone_center(&mut i, Zone::Park);
    i.drag_over(x, y);
    for (name, drop) in [("drop-zones", false), ("drop-shelf", true)] {
        if drop { i.drop_files(Zone::Park, vec![r"C:\Users\me\Documents\Q4 vendor recap.xlsx".into(), r"C:\tmp\notch-spacing.png".into()], 0); }
        use kaito_notch::ink::State;
        use kaito_notch::notch::{Notch, Screen};
        let mut t = 1_000;
        let mut n = Notch::new(Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, t);
        n.set(State::Open, t);
        let (w, h) = i.measure(n.edge());
        n.set_content_size(w, h);
        for _ in 0..600 { t += 16; if !n.tick(t, 0.016) { break; } }
        i.animate(Show { pill: false, open: true, bump: false }, 1.0, true);
        let mut s = skia_safe::surfaces::raster_n32_premul((1280, 300)).unwrap();
        s.canvas().clear(skia_safe::Color::from_rgb(0x2a, 0x23, 0x66));
        n.paint_ink(s.canvas(), 0.0);
        i.paint(s.canvas(), n.island_geo(), n.edge(), n.open_h(), n.pill_w(), EyePose::default(), t);
        std::fs::write(out.join(format!("{name}.png")), s.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap().as_bytes()).unwrap();
    }
}

// ---- v2: real approvals and run status from kaito-agents (relayed by kaito-core) ----

fn live_ai() -> Island {
    let mut i = island();
    i.live = Some(true);
    i.set_ai(true);
    i.s.apps.clear();
    i.s.agents.clear();
    i.s.mus.play = false;
    i.core_out.clear();
    i
}

#[test]
fn approval_request_shows_needs_you_with_agent_name() {
    let mut i = live_ai();
    assert!(i.apply_approval(&json!({"id":"a1","chatId":"c1","agent":"Coder","cls":"install","detail":"npm install left-pad"})));
    assert_eq!(i.top_line(0).text, "Coder needs you");
    assert_eq!(i.s.apps[0].what(), "install npm install left-pad");
    i.on_open();
    assert_eq!(i.tab, Tab::Chat);
}

#[test]
fn allow_returns_answer_action_and_removes_on_cleared() {
    use kaito_notch::ui::island::Hit;
    let mut i = live_ai();
    i.apply_approval(&json!({"id":"a1","agent":"Coder","cls":"command","detail":"npm test"}));
    i.apply_approval(&json!({"id":"a2","agent":"Coder","cls":"git","detail":"git push"}));
    i.click(Hit::Allow, 0.0, 0);
    assert_eq!(i.core_out, vec![("approval.answer".to_string(), json!({"id":"a1","allow":true}))]);
    assert_eq!(i.s.apps.len(), 1);
    i.clear_approval("a1"); // the echo of our own answer changes nothing
    i.clear_approval("a2"); // answered elsewhere (chat window)
    assert!(i.s.apps.is_empty());
    i.apply_approval(&json!({"id":"a3","agent":"Coder","cls":"edit","detail":"x.js"}));
    i.click(Hit::Deny, 0.0, 0);
    assert_eq!(i.core_out[1], ("approval.answer".to_string(), json!({"id":"a3","allow":false})));
}

#[test]
fn the_menu_answers_the_request_it_shows() {
    let mut i = live_ai();
    i.apply_approval(&json!({"id":"a1","agent":"Coder","cls":"command","detail":"npm test"}));
    i.apply_approval(&json!({"id":"a2","agent":"Coder","cls":"git","detail":"git push"}));
    i.answer("a2", true);
    assert_eq!(i.core_out, vec![("approval.answer".to_string(), json!({"id":"a2","allow":true}))]);
    assert_eq!(i.s.apps[0].id.as_deref(), Some("a1"));
    i.answer("a2", true); // gone already: nobody else gets that yes
    i.answer("", true);
    assert_eq!((i.core_out.len(), i.s.apps.len()), (1, 1));
}

#[test]
fn approval_list_replaces_live_queue() {
    let mut i = live_ai();
    i.apply_approval(&json!({"id":"old","agent":"A","cls":"git","detail":"x"}));
    i.set_approvals(&json!([{"id":"b1","agent":"Planner","cls":"network","detail":"https://x"}]));
    assert_eq!(i.s.apps.iter().map(|a| a.id.clone().unwrap()).collect::<Vec<_>>(), ["b1"]);
}

#[test]
fn running_step_text_in_pill() {
    let mut i = live_ai();
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s1","agent":"Coder","model":"codex","status":"running","task":"add a sum function"}));
    assert_eq!(i.top_line(0).text, "Coder: add a sum function");
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s1","agent":"Coder","status":"running","delta":"thinking"}));
    assert_eq!(i.top_line(0).text, "Coder: add a sum function"); // deltas don't flicker the pill
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s1","agent":"Coder","status":"running","tool":"shell"}));
    assert_eq!(i.top_line(0).text, "Coder: using shell");
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s2","agent":"Reviewer","status":"running","task":"review"}));
    assert_eq!(i.top_line(0).text, "2 agents working");
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s1","agent":"Coder","status":"done","text":"ok","files":[]}));
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s2","agent":"Reviewer","status":"done"}));
    assert_eq!(i.s.agents.iter().find(|a| a.n == "Coder").unwrap().t, "says done");
    assert!(i.s.agents.iter().all(|a| !a.busy));
    assert_eq!(i.running_chats(), 1, "the chat runs until chat.done");
}

fn ses(id: &str, state: &str, took: i64) -> serde_json::Value { json!({"id":id,"tool":"Claude","name":format!("Job {id}"),"state":state,"text":"t","since":0,"took":took}) }

#[test]
fn sessions_alert_once_with_open() {
    use kaito_notch::sound::Sound;
    let mut i = live_ai();
    assert!(!i.apply_sessions(&json!([ses("a", "working", 0), ses("b", "waiting", 0)]), 0), "the first list is silent");
    assert_eq!(i.sound_out, None);
    assert!(i.apply_sessions(&json!([ses("a", "quiet", 0), ses("b", "waiting", 0)]), 1));
    assert_eq!((i.top_line(1).text.as_str(), i.sound_out.take()), ("Job a has gone quiet", Some(Sound::Ask)));
    assert!(!i.apply_sessions(&json!([ses("a", "quiet", 0), ses("b", "waiting", 0)]), 2), "said once");
    assert!(i.apply_sessions(&json!([ses("a", "done", 60_000), ses("b", "waiting", 0)]), 3));
    assert_eq!((i.top_line(3).text.as_str(), i.sound_out.take()), ("Job a says it is done", Some(Sound::Done)));
    assert_eq!(i.click(Hit::Pact, 0.0, 3), Action::OpenMenuPage("sessions"));
    i.apply_sessions(&json!([ses("a", "working", 0)]), 4);
    assert!(!i.apply_sessions(&json!([ses("a", "done", 5_000)]), 5), "a short turn is not announced");
    assert!(!i.apply_sessions(&json!([]), 6));
}

#[test]
fn sessions_are_silent_in_focus_time_and_with_ai_off() {
    let mut i = live_ai();
    i.apply_sessions(&json!([ses("a", "working", 0)]), 0);
    i.s.pomo.run = true;
    i.s.pomo.focus = true;
    assert!(!i.apply_sessions(&json!([ses("a", "done", 60_000)]), 1));
    assert!(i.apply_sessions(&json!([ses("a", "waiting", 0)]), 2), "shown, without a sound");
    assert_eq!(i.sound_out, None);
    i.set_ai(false);
    assert!(i.ai_sessions.is_none());
    assert!(!i.apply_sessions(&json!([ses("a", "done", 60_000)]), 3));
}

#[test]
fn done_shows_toast() {
    let mut i = live_ai();
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s1","agent":"Coder","status":"running","task":"x"}));
    assert!(i.apply_done(&json!({"chatId":"c1","runId":"r1","ok":true}), 1000));
    assert_eq!(i.top_line(1000).text, "Kaito finished");
    assert_eq!(i.running_chats(), 0);
    assert!(i.apply_done(&json!({"chatId":"c2","runId":"r2","ok":false,"error":"needs_key"}), 2000));
    assert_eq!(i.top_line(2000).text, "Kaito stopped: needs a key");
    assert!(!i.apply_done(&json!({"chatId":"c3","runId":"r3","ok":false,"error":"cancelled"}), 3000), "your own Stop needs no toast");
}

#[test]
fn ai_off_clears_approvals() {
    let mut i = live_ai();
    i.apply_approval(&json!({"id":"a1","agent":"Coder","cls":"command","detail":"npm test"}));
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s1","agent":"Coder","status":"running","task":"x"}));
    i.set_ai(false);
    assert!(i.s.apps.is_empty());
    assert!(i.s.agents.iter().all(|a| !a.busy));
    assert_eq!(i.running_chats(), 0);
}

#[test]
fn ai_off_with_runs_needs_confirm() {
    let mut i = live_ai();
    i.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s1","agent":"Coder","status":"running","task":"x"}));
    i.request_ai_at(false, 1000);
    assert!(i.core_out.is_empty(), "first switch-off only asks");
    assert_eq!(i.top_line(1000).text, "Stop 1 running chat? Switch AI off again");
    i.request_ai_at(false, 5000);
    assert_eq!(i.core_out, vec![("settings.setAi".to_string(), json!({"on": false}))]);
    // an old ask expires
    let mut j = live_ai();
    j.apply_step(&json!({"chatId":"c1","runId":"r1","stepId":"s1","agent":"Coder","status":"running","task":"x"}));
    j.request_ai_at(false, 1000);
    j.request_ai_at(false, 20_000);
    assert!(j.core_out.is_empty());
}

fn ask(i: &mut Island, t: &str) { i.ask.insert(t); i.submit(InputId::Ask, 0); }

#[test]
fn message_is_sent_and_answered_in_the_notch() {
    let mut i = live_ai();
    i.on_open();
    ask(&mut i, "add a sum function");
    assert_eq!(i.core_out, [("chat.ask".to_string(), json!({"text": "add a sum function", "fresh": false}))]);
    assert_eq!((i.tab, i.chat_out.clone(), i.ask.is_empty()), (Tab::Chat, None, true), "no window opens");
    assert_eq!(i.top_line(0).text, "Kaito is thinking…");
    ask(&mut i, "and then");
    assert_eq!((i.core_out.len(), i.ask.text()), (1, "and then".into()), "kept while Kaito works");
    i.chat_event("chat.user", &json!({"chatId":"c1","runId":"r1","text":"add a sum function"}));
    assert_eq!(i.click(Hit::Send, 0.0, 0), Action::Focus(InputId::Ask));
    assert_eq!(i.core_out[1], ("chat.cancel".to_string(), json!({"chatId":"c1"})), "the button is Stop while it works");
    assert_eq!(i.ask.text(), "and then");
}

#[test]
fn chat_pane_grows_with_the_text_then_scrolls() {
    let mut i = live_ai();
    i.tell();
    let h = |i: &Island| i.measure(Edge::Top).1;
    let empty = h(&i);
    ask(&mut i, "q");
    i.chat_event("chat.user", &json!({"chatId":"c1","runId":"r1","text":"q"}));
    let mut last = h(&i);
    assert_eq!(last, empty, "a short question needs no more room");
    for _ in 0..30 {
        i.chat_event("chat.delta", &json!({"chatId":"c1","runId":"r1","text":"line\n"}));
        let now = h(&i);
        assert!(now >= last);
        last = now;
    }
    assert_eq!(last - empty, 236.0 - 104.0);
}

#[test]
fn answer_reaches_the_pill_only_when_you_are_not_looking() {
    let mut i = live_ai();
    let d = json!({"chatId":"c1","runId":"r1","text":"q","ok":true});
    let turn = |i: &mut Island| {
        ask(i, "q");
        i.chat_event("chat.user", &d);
        i.chat_event("chat.assistant", &json!({"chatId":"c1","runId":"r1","text":"**Yes**, it is.\nMore."}));
        i.chat_event("chat.done", &d);
        i.apply_done(&d, 0)
    };
    i.on_open();
    assert!(!turn(&mut i));
    i.on_close();
    assert!(turn(&mut i));
    assert_eq!(i.top_line(0).text, "Kaito: Yes, it is.");
    i.tab = Tab::Today;
    i.on_open();
    assert_eq!(i.tab, Tab::Chat, "opens on the unread answer");
    i.on_close();
    i.tab = Tab::Today;
    i.on_open();
    assert_eq!(i.tab, Tab::Today, "once");
}

#[test]
fn offline_keeps_the_message() {
    let mut i = live_ai();
    i.live = Some(false);
    ask(&mut i, "hello");
    assert_eq!((i.ask.text(), i.core_out.len()), ("hello".into(), 0));
    i.live = Some(true);
    i.submit(InputId::Ask, 0);
    i.chat_reply("chat.ask", false, &json!("ai_off"));
    assert_eq!(i.ask.text(), "hello", "refused: back in the box");
}

#[test]
fn new_chat_and_full_chat() {
    let mut i = live_ai();
    i.chat_reply("chat.latest", true, &json!({"chatId":"c1","project":"App","runId":null,"events":[{"kind":"user","text":"hi"}]}));
    i.click(Hit::FullChat, 0.0, 0);
    assert_eq!(i.chat_out.take().unwrap().chat.as_deref(), Some("c1"));
    i.click(Hit::NewChat, 0.0, 0);
    assert!(i.thread.msgs.is_empty());
    ask(&mut i, "fresh start");
    assert_eq!(i.core_out[0].1, json!({"text":"fresh start","fresh":true,"chatId":"c1"}));
}

/// Replays a recording of real kaito-agents traffic (KAITO_CHAT_LOG: [{request|reply|event, …}]) through the notch.
#[test]
#[ignore]
fn recorded_agents_traffic_replays() {
    let log: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("KAITO_CHAT_LOG").unwrap()).unwrap()).unwrap();
    let mut i = live_ai();
    i.on_open();
    for m in log.as_array().unwrap() {
        if m["request"] == "chat.ask" {
            assert!(!i.thread.running, "the turn before ended");
            if m["data"]["fresh"] == true { i.click(Hit::NewChat, 0.0, 0); }
            ask(&mut i, m["data"]["text"].as_str().unwrap());
        } else if m["request"] == "chat.cancel" {
            i.click(Hit::Send, 0.0, 0);
            assert_eq!(i.core_out.last().unwrap().0, "chat.cancel");
        } else if let Some(kind) = m["reply"].as_str() {
            if kind.starts_with("chat.") { i.chat_reply(kind, m["ok"] == true, &m["body"]); }
        } else if let Some(name) = m["event"].as_str() {
            match name {
                "approval.request" => { i.apply_approval(&m["data"]); }
                "approval.cleared" => i.clear_approval(m["data"]["id"].as_str().unwrap()),
                "chat.step" => { i.apply_step(&m["data"]); i.chat_event(name, &m["data"]); }
                _ => i.chat_event(name, &m["data"]),
            }
            if name == "chat.done" { for m in &i.thread.msgs { println!("{:?}: {}", m.who, m.text); } println!("--"); }
        }
    }
    assert!(!i.thread.running);
    println!("project {:?}", i.thread.project);
}

/// Paint every chat state at every edge: nothing panics, and Allow/Deny/Stop/New are where they are drawn.
/// With KAITO_SHOTS set, also writes out/shots/chat-*.png.
#[test]
fn chat_states_paint_with_their_buttons() {
    use kaito_notch::ink::State;
    use kaito_notch::notch::{Notch, Screen};
    let run = |i: &mut Island, name: &str, d: serde_json::Value| {
        let mut d = d;
        d["chatId"] = json!("c1");
        d["runId"] = json!("r1");
        i.chat_event(name, &d);
    };
    for (edge, en) in [(Edge::Top, "top"), (Edge::Left, "left"), (Edge::Bottom, "bottom"), (Edge::Right, "right")] {
        for state in ["empty", "waiting", "working", "approval", "answered", "error"] {
            let mut i = live_ai();
            i.clock = "10:42 AM".into();
            i.set_events(&json!([]), 0);
            i.git.repo = Some("o/kaito".into()); // the most tabs there can be
            i.tell();
            i.thread.project = "Kaito".into();
            if state != "empty" { ask(&mut i, "Does the notch close by itself while it writes, and can you add a test for it?"); run(&mut i, "chat.user", json!({"text":"Does the notch close by itself while it writes, and can you add a test for it?"})); }
            if ["working", "approval", "answered"].contains(&state) {
                run(&mut i, "chat.step", json!({"stepId":"s1","agent":"Planner","status":"done","files":[]}));
                run(&mut i, "chat.step", json!({"stepId":"s2","agent":"Coder","status":"running","task":"Add open_idle_waits_for_answer to notch_state.rs"}));
                run(&mut i, "chat.delta", json!({"text":"It stays open while the box has focus. I'm adding a test for "}));
            }
            if state == "approval" { i.apply_approval(&json!({"id":"a1","chatId":"c1","agent":"Coder","cls":"command","detail":"cargo test --manifest-path kaito-notch/Cargo.toml --test notch_state open_idle_waits_for_answer -- --nocapture"})); }
            if state == "answered" {
                run(&mut i, "chat.step", json!({"stepId":"s2","agent":"Coder","status":"done","files":["tests/notch_state.rs"]}));
                run(&mut i, "chat.assistant", json!({"text":"No. It stays open **while the box has focus**, and now there is a test:\n\n- `open_idle_waits_for_answer` keeps it open for a minute\n- it closes 15 s after you click away\n\nAll 31 tests in `notch_state.rs` pass. Want me to cover the side edges too? They use the same timer, so one more case would be enough."}));
                run(&mut i, "chat.done", json!({"ok":true}));
            }
            if state == "error" { run(&mut i, "chat.error", json!({"error":"needs_signin"})); run(&mut i, "chat.done", json!({"ok":false})); }
            let mut t = 1_000;
            let mut n = Notch::new(Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, t);
            if edge != Edge::Top { n.move_to(edge, t); for _ in 0..900 { t += 16; n.tick(t, 0.016); } }
            n.set(State::Open, t);
            let (w, h) = i.measure(n.edge());
            n.set_content_size(w, h);
            for _ in 0..900 { t += 16; if !n.tick(t, 0.016) { break; } }
            i.animate(Show { pill: false, open: true, bump: false }, 1.0, true);
            let g = n.island_geo();
            let mut s = skia_safe::surfaces::raster_n32_premul((1280, 800)).unwrap();
            s.canvas().clear(skia_safe::Color::from_rgb(0x2a, 0x23, 0x66));
            n.paint_ink(s.canvas(), 0.0);
            i.paint(s.canvas(), g, n.edge(), n.open_h(), n.pill_w(), EyePose::default(), t);
            let mut found = std::collections::HashSet::new();
            for y in (g.y as i32..(g.y + g.h) as i32).step_by(3) { for x in (g.x as i32..(g.x + g.w) as i32).step_by(3) {
                if let Some(h) = i.hit(x as f32, y as f32) { found.insert(format!("{h:?}")); }
            } }
            for (want, on) in [("Send", true), ("Thread", true), ("FullChat", true), ("NewChat", state != "empty"), ("Allow", state == "approval"), ("Deny", state == "approval"), ("Gear", true)] {
                assert_eq!(found.contains(want), on, "{want} in {state} on {en}: {found:?}");
            }
            if std::env::var_os("KAITO_SHOTS").is_some() {
                let img = s.image_snapshot_with_bounds(skia_safe::IRect::from_xywh((g.x as i32 - 24).max(0), (g.y as i32 - 24).max(0), g.w as i32 + 48, g.h as i32 + 48)).unwrap();
                let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/shots");
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(out.join(format!("chat-{en}-{state}.png")), img.encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap().as_bytes()).unwrap();
            }
        }
    }
}

fn github(news: &[&str]) -> kaito_notch::github::Update {
    let it = |id: &str, kind: &str, n: u32, state: &str, text: &str, at: &str| json!({"id":id,"kind":kind,"n":n,"state":state,"text":text,"who":"mika-dev","url":format!("https://github.com/o/kaito/{n}"),"at":at,"created":at});
    kaito_notch::github::Update { repo: Some("o/kaito".into()), error: None, news: news.iter().map(|s| s.to_string()).collect(), snap: Some(json!({
        "repo":"o/kaito","stars":12,"forks":1,"prs":1,"issues":1,"downloads":48,"latest":{"tag":"v2.0.0","at":"2026-12-17T16:48:58Z","downloads":31,"url":"https://github.com/o/kaito/releases/tag/v2.0.0"},
        "items":[it("i4","pr",4,"open","Chat inside the notch","2026-12-22T20:46:28Z"), it("c9","comment",5,"","Same on my laptop with two screens","2026-12-22T10:00:00Z"), it("i5","issue",5,"open","Notch is behind the taskbar on a second screen","2026-12-21T10:00:00Z"),
            it("i3","pr",3,"merged","Kaito 2.0: installer, brain, Agents page, Calendar tab, real limits","2026-12-18T10:00:00Z"), it("i2","issue",2,"closed","Typo","2026-12-12T10:00:00Z"), it("i1","issue",1,"closed","Sixth","2026-12-11T10:00:00Z")]})) }
}

#[test]
fn github_tab_tells_news_and_opens_links() {
    use kaito_notch::signals::Signal;
    let mut i = live_ai();
    assert!(!i.tabs().contains(&Tab::Github), "off until a repository is set");
    assert!(!i.apply_signal(Signal::Github(github(&[])), 0), "nothing new, no pill");
    assert!(i.tabs().contains(&Tab::Github));
    assert!(i.apply_signal(Signal::Github(github(&["New issue #5: Notch", "2 new downloads"])), 0));
    assert_eq!(i.top_line(0).text, "kaito: New issue #5: Notch · 1 more");
    i.on_open();
    assert_eq!(i.tab, Tab::Github, "opens on the news");
    assert_eq!(i.click(Hit::GitRelease, 0.0, 0), Action::OpenUrl("https://github.com/o/kaito/releases/tag/v2.0.0".into()));
    assert_eq!(i.click(Hit::GitItem(0), 0.0, 0), Action::OpenUrl("https://github.com/o/kaito/4".into()));
    assert_eq!(i.click(Hit::GitItem(99), 0.0, 0), Action::None);
    i.on_close();
    i.tab = Tab::Today;
    i.on_open();
    assert_eq!(i.tab, Tab::Today, "seen");
    i.tab = Tab::Github;
    i.apply_signal(Signal::Github(Default::default()), 0);
    assert_eq!(i.tab, Tab::Today, "turned off");
}

/// Every edge, with KAITO_SHOTS also out/shots/github-*.png.
#[test]
fn github_pane_paints() {
    use kaito_notch::{ink::State, notch::{Notch, Screen}, signals::Signal};
    for (edge, name) in [(Edge::Top, "top"), (Edge::Left, "left")] {
        for state in ["full", "error", "loading"] {
            let mut i = live_ai();
            i.clock = "10:42 AM".into();
            i.set_events(&json!([]), 0);
            let mut u = github(&[]);
            if state != "full" { u.snap = None; }
            if state == "error" { u.error = Some("Not found, or not public".into()); }
            i.apply_signal(Signal::Github(u), 0);
            i.click(Hit::Tab(Tab::Github), 0.0, 0);
            let mut t = 1_000;
            let mut n = Notch::new(Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, t);
            if edge != Edge::Top { n.move_to(edge, t); for _ in 0..900 { t += 16; n.tick(t, 0.016); } }
            n.set(State::Open, t);
            let (w, h) = i.measure(n.edge());
            n.set_content_size(w, h);
            for _ in 0..900 { t += 16; if !n.tick(t, 0.016) { break; } }
            i.animate(Show { pill: false, open: true, bump: false }, 1.0, true);
            let g = n.island_geo();
            let mut s = skia_safe::surfaces::raster_n32_premul((1280, 800)).unwrap();
            n.paint_ink(s.canvas(), 0.0);
            i.paint(s.canvas(), g, n.edge(), n.open_h(), n.pill_w(), EyePose::default(), t);
            let mut found = std::collections::HashSet::new();
            for y in (g.y as i32..(g.y + g.h) as i32).step_by(3) { for x in (g.x as i32..(g.x + g.w) as i32).step_by(3) {
                if let Some(h) = i.hit(x as f32, y as f32) { found.insert(format!("{h:?}")); }
            } }
            for (want, on) in [("GitRepo", true), ("GitRelease", state == "full"), ("GitItem(4)", state == "full"), ("GitItem(5)", false), ("Gear", true), ("Send", true)] {
                assert_eq!(found.contains(want), on, "{want} {state} {name}: {found:?}");
            }
            if std::env::var_os("KAITO_SHOTS").is_some() {
                let img = s.image_snapshot_with_bounds(skia_safe::IRect::from_xywh(g.x as i32, g.y as i32, g.w as i32, g.h as i32)).unwrap();
                let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/shots");
                std::fs::create_dir_all(&out).unwrap();
                std::fs::write(out.join(format!("github-{name}-{state}.png")), img.encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap().as_bytes()).unwrap();
            }
        }
    }
}

#[test]
fn calendar_tab_shows_when_calendar_live() {
    let mut i = quiet();
    assert!(!i.tabs().contains(&Tab::Calendar), "no calendar data yet");
    i.set_events(&standup(None), iso_ms("2026-12-14T08:00:00Z").unwrap());
    assert_eq!(i.tabs()[..2], [Tab::Today, Tab::Calendar]);
    let h_today = i.measure(kaito_notch::ink::Edge::Top).1;
    assert_eq!(i.click(Hit::Tab(Tab::Calendar), 0.0, 0), Action::Relayout);
    assert!(i.measure(kaito_notch::ink::Edge::Top).1 > h_today + 60.0, "the month grid needs a taller pane");
    assert!(i.measure(kaito_notch::ink::Edge::Left).1 > h_today);
}

#[test]
fn next_month_requests_range() {
    let mut i = quiet();
    i.live = Some(true);
    i.set_events(&standup(None), iso_ms("2026-12-14T08:00:00Z").unwrap());
    i.tab = Tab::Calendar;
    let (y, m) = i.cal_month();
    assert_eq!(i.click(Hit::CalNext, 0.0, 0), Action::Relayout);
    let want = kaito_notch::calendar::shift_month(y, m, 1);
    assert_eq!(i.cal_month(), want);
    let first = kaito_notch::calendar::month_cells(want.0, want.1)[0];
    let r = i.core_out.iter().find(|(k, _)| k == "calendar.range").expect("asks for the new month").1.clone();
    let from = iso_ms(r["from"].as_str().unwrap()).unwrap();
    assert!(from <= first * 86_400_000 + 14 * 3_600_000, "covers the grid's first day");
    i.click(Hit::CalPrev, 0.0, 0);
    i.click(Hit::CalPrev, 0.0, 0);
    assert_eq!(i.cal_month(), kaito_notch::calendar::shift_month(y, m, -1));
}

#[test]
fn calendar_day_view_and_add() {
    let mut i = quiet();
    i.set_events(&standup(None), iso_ms("2026-12-14T08:00:00Z").unwrap());
    i.tab = Tab::Calendar;
    let d = kaito_notch::calendar::month_cells(2026, 12)[20];
    assert_eq!(i.click(Hit::CalDay(d), 0.0, 0), Action::Relayout);
    assert_eq!(i.cal_day(), d);
    assert!(!i.cal_week());
    i.click(Hit::CalView, 0.0, 0);
    assert!(i.cal_week());
    assert_eq!(i.click(Hit::CalAdd, 0.0, 0), Action::OpenMenuPage("calendar"));
}

/// Look check: out/shots/calendar-tab.png (this month, events around today)
#[test]
#[ignore]
fn calendar_shot() {
    use kaito_notch::calendar::{ms_iso, wall_ms};
    use kaito_notch::ink::State;
    use kaito_notch::notch::{Notch, Screen};
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/shots");
    let now = wall_ms();
    let h = 3_600_000;
    let ev = |id: &str, t: &str, s: i64, len: i64, all: bool, join: Option<&str>| serde_json::json!({"id":id,"title":t,"start":ms_iso(s),"end":ms_iso(s + len),"allDay":all,"joinUrl":join,"provider":"local"});
    let evs = serde_json::json!([
        ev("a", "Standup", now - 2 * h, h / 4, false, None),
        ev("b", "Design review", now + h, h, false, Some("https://zoom.us/j/1")),
        ev("c", "1:1 with Sam", now + 3 * h, h / 2, false, None),
        ev("d", "Gym", now + 26 * h, h, false, None),
        ev("e", "Offsite", now + 5 * 24 * h, 3 * 24 * h, false, None),
    ]);
    let mut i = quiet();
    i.set_events(&evs, now);
    i.tab = Tab::Calendar;
    let mut t = 1_000;
    let mut n = Notch::new(Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, t);
    n.set(State::Open, t);
    let (w, hh) = i.measure(n.edge());
    n.set_content_size(w, hh);
    for _ in 0..600 { t += 16; if !n.tick(t, 0.016) { break; } }
    i.animate(Show { pill: false, open: true, bump: false }, 1.0, true);
    let mut s = skia_safe::surfaces::raster_n32_premul((1280, 360)).unwrap();
    s.canvas().clear(skia_safe::Color::from_rgb(0x2a, 0x23, 0x66));
    n.paint_ink(s.canvas(), 0.0);
    i.paint(s.canvas(), n.island_geo(), n.edge(), n.open_h(), n.pill_w(), EyePose::default(), t);
    std::fs::write(out.join("calendar-tab.png"), s.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap().as_bytes()).unwrap();
}
