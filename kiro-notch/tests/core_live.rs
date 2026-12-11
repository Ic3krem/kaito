//! Live round-trip against the published kiro-core (spike-out/core-pub/Kiro.Core.exe) in an isolated APPDATA.
//! Run: cargo test --manifest-path kiro-notch/Cargo.toml --test core_live -- --ignored --nocapture
use kiro_notch::core_client::{start, CoreMsg};
use serde_json::json;
use std::{process::{Child, Command}, sync::mpsc, time::{Duration, Instant}};

fn spawn_core(appdata: &std::path::Path) -> Child {
    let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../spike-out/core-pub/Kiro.Core.exe");
    Command::new(exe).env("APPDATA", appdata).stdout(std::process::Stdio::null()).spawn().expect("publish kiro-core first")
}

/// Kills the core even when an assert fails (a live child keeps the test pipe open).
struct Guard(Option<Child>);
impl Drop for Guard { fn drop(&mut self) { if let Some(c) = self.0.as_mut() { let _ = c.kill(); let _ = c.wait(); } } }

fn wait(rx: &mpsc::Receiver<CoreMsg>, within: Duration, f: impl Fn(&CoreMsg) -> bool) -> CoreMsg {
    let end = Instant::now() + within;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(m) if f(&m) => return m,
            Ok(m) => println!("skip {m:?}"),
            Err(_) => panic!("timed out after {within:?}"),
        }
    }
}

#[test]
#[ignore]
fn live_round_trip_and_reconnect() {
    let appdata = std::env::temp_dir().join(format!("kiro-live-{}", std::process::id()));
    std::fs::create_dir_all(&appdata).unwrap();
    let core = spawn_core(&appdata);
    let mut guard = Guard(Some(core));
    let (tx, rx) = mpsc::channel();
    let h = start(appdata.join("Kiro").join("core.json"), move |m| { let _ = tx.send(m); });

    wait(&rx, Duration::from_secs(10), |m| *m == CoreMsg::Online(true));
    let hello = wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Reply { id, .. } if id == "h0"));
    let CoreMsg::Reply { ok: true, body, .. } = hello else { panic!("{hello:?}") };
    assert_eq!(body["ai"], false, "fresh core starts with AI off");
    h.on_msg(&CoreMsg::Reply { id: "h0".into(), ok: true, body });

    // the core broadcasts tasks.changed before it replies
    let id = h.request("tasks.add", json!({"title": "<b>live</b> task"}));
    wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Event { name, .. } if name == "tasks.changed"));
    let CoreMsg::Reply { ok: true, body, .. } = wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Reply { id: i, .. } if *i == id)) else { panic!() };
    let task_id = body["item"]["id"].as_i64().unwrap();

    let id = h.request("tasks.move", json!({"id": task_id, "column": "done"}));
    let CoreMsg::Reply { body, .. } = wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Reply { id: i, .. } if *i == id)) else { panic!() };
    assert_eq!(body["item"]["column"], "done");

    let id = h.request("tasks.list", json!({}));
    let CoreMsg::Reply { body, .. } = wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Reply { id: i, .. } if *i == id)) else { panic!() };
    assert!(body["items"].as_array().unwrap().iter().any(|t| t["title"] == "<b>live</b> task" && t["column"] == "done"));

    guard.0.take().unwrap().kill().unwrap();
    let t = Instant::now();
    wait(&rx, Duration::from_secs(2), |m| *m == CoreMsg::Online(false));
    println!("offline after {:?}", t.elapsed());

    guard.0 = Some(spawn_core(&appdata));
    let t = Instant::now();
    wait(&rx, Duration::from_secs(10), |m| *m == CoreMsg::Online(true));
    println!("online again after {:?}", t.elapsed());
    let id = h.request("tasks.list", json!({}));
    let CoreMsg::Reply { body, .. } = wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Reply { id: i, .. } if *i == id)) else { panic!() };
    assert_eq!(body["items"].as_array().unwrap().len(), 1, "tasks persisted across restart");
    drop(guard);
    let _ = std::fs::remove_dir_all(&appdata);
}

/// Local events from the live core drive the pill countdown and the Next card; renders
/// spike-out/shots/live-meeting-pill.png and live-meeting-today.png.
#[test]
#[ignore]
fn live_meeting_in_island() {
    use kiro_notch::calendar::{ms_iso, wall_ms};
    use kiro_notch::ink::State;
    use kiro_notch::notch::{Notch, Screen};
    use kiro_notch::ui::{eyes::EyePose, island::{Island, Show, Tab}};
    let appdata = std::env::temp_dir().join(format!("kiro-live-cal-{}", std::process::id()));
    std::fs::create_dir_all(&appdata).unwrap();
    let _guard = Guard(Some(spawn_core(&appdata)));
    let (tx, rx) = mpsc::channel();
    let h = start(appdata.join("Kiro").join("core.json"), move |m| { let _ = tx.send(m); });
    wait(&rx, Duration::from_secs(10), |m| *m == CoreMsg::Online(true));

    let now = wall_ms();
    for (title, from_min, len, join) in [("Standup", 3, 15, Some("https://zoom.us/j/1")), ("Design review", 60, 30, None)] {
        let id = h.request("calendar.add", json!({"title": title, "start": ms_iso(now + from_min * 60_000), "end": ms_iso(now + (from_min + len) * 60_000), "joinUrl": join}));
        let CoreMsg::Reply { ok, body, .. } = wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Reply { id: i, .. } if *i == id)) else { panic!() };
        assert!(ok, "{body}");
    }

    let mut isl = Island::sample();
    isl.s.apps.clear();
    isl.s.mus.play = false;
    isl.live = Some(true);
    isl.clock = "9:00 AM".into();
    isl.request_calendar(wall_ms());
    let (kind, data) = isl.core_out.remove(0);
    let id = h.request(&kind, data);
    let CoreMsg::Reply { body, .. } = wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Reply { id: i, .. } if *i == id)) else { panic!() };
    assert!(isl.set_events(&body["events"], wall_ms()), "countdown appears");
    let line = isl.top_line(0);
    println!("pill: {}", line.text);
    assert!(line.text.starts_with("Standup in 2:") || line.text == "Standup in 3:00", "{}", line.text);
    assert_eq!(line.act.as_deref(), Some("Join"));

    let shot = |isl: &mut Island, open: bool, name: &str| {
        let mut t = 1_000;
        let mut n = Notch::new(Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, t);
        n.set(if open { State::Open } else { State::Pill }, t);
        if open { isl.on_open(); isl.tab = Tab::Today; }
        let (w, hh) = isl.measure(n.edge());
        n.set_content_size(w, hh);
        for _ in 0..600 { t += 16; if !n.tick(t, 0.016) { break; } }
        let (pill, open, bump) = n.show();
        isl.animate(Show { pill, open, bump }, 1.0, true);
        let mut s = skia_safe::surfaces::raster_n32_premul((1280, 300)).unwrap();
        s.canvas().clear(skia_safe::Color::from_rgb(0x2a, 0x23, 0x66));
        n.paint_ink(s.canvas(), 0.0);
        isl.paint(s.canvas(), n.island_geo(), n.edge(), n.open_h(), n.pill_w(), EyePose::default(), t);
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../spike-out/shots/{name}.png"));
        std::fs::write(&out, s.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap().as_bytes()).unwrap();
    };
    shot(&mut isl, false, "live-meeting-pill");
    shot(&mut isl, true, "live-meeting-today");
    drop(_guard);
    let _ = std::fs::remove_dir_all(&appdata);
}

/// The menu's Add event → kiro-core → week grid, then Remove.
#[test]
#[ignore]
fn live_menu_add_and_remove_event() {
    use kiro_notch::calendar::{local_ms, utc_ms, wall_ms};
    use kiro_notch::menu::{event_span, View};
    use kiro_notch::ui::island::Island;
    let appdata = std::env::temp_dir().join(format!("kiro-live-menu-{}", std::process::id()));
    std::fs::create_dir_all(&appdata).unwrap();
    let _guard = Guard(Some(spawn_core(&appdata)));
    let (tx, rx) = mpsc::channel();
    let h = start(appdata.join("Kiro").join("core.json"), move |m| { let _ = tx.send(m); });
    wait(&rx, Duration::from_secs(10), |m| *m == CoreMsg::Online(true));
    let mut isl = Island::sample();
    isl.live = Some(true);
    // send everything the island queued, feed each reply back
    let pump = |isl: &mut Island| for (kind, data) in std::mem::take(&mut isl.core_out) {
        let id = h.request(&kind, data);
        let CoreMsg::Reply { ok, body, .. } = wait(&rx, Duration::from_secs(3), |m| matches!(m, CoreMsg::Reply { id: i, .. } if *i == id)) else { panic!() };
        assert!(ok, "{kind}: {body}");
        if let Some(ev) = body.get("events") { isl.set_events(ev, wall_ms()); }
    };

    let today = View::of(&isl).week;
    let (s, e, all) = event_span(today.monday, today.today, "14:30", 1).unwrap();
    assert!(isl.add_event("Dentist", utc_ms(s), utc_ms(e), all, "").is_ok());
    assert!(isl.add_event("Bad link", utc_ms(s), utc_ms(e), all, "http://x").is_err());
    pump(&mut isl);
    isl.request_calendar(wall_ms());
    pump(&mut isl);
    let w = View::of(&isl).week;
    let ev = w.events.iter().find(|e| e.title == "Dentist").expect("in the week grid").clone();
    println!("{ev:?}");
    assert_eq!((ev.day, ev.time.as_str(), ev.local, ev.len), (today.today, "14:30", true, 0.5));
    assert_eq!(local_ms(utc_ms(s)), s);

    isl.remove_event(&ev.id);
    pump(&mut isl);
    isl.request_calendar(wall_ms());
    pump(&mut isl);
    assert!(View::of(&isl).week.events.iter().all(|e| e.title != "Dentist"), "removed");
    drop(_guard);
    let _ = std::fs::remove_dir_all(&appdata);
}
