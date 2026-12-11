//! Real LRCLIB call (title + artist only). `cargo test --test lyrics_live -- --ignored --nocapture`
use kiro_notch::lyrics::{lookup_with, LyricsError, Query};

#[test]
#[ignore]
fn finds_synced_lyrics_for_a_well_known_song() {
    let dir = std::env::temp_dir().join(format!("kiro-lyr-live-{}", std::process::id()));
    let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(5)).user_agent("Kiro Utility/test").build();
    let mut get = |url: &str, q: &[(&str, String)]| -> Result<Option<String>, LyricsError> {
        match agent.get(url).query_pairs(q.iter().map(|(k, v)| (*k, v.as_str()))).call() {
            Ok(r) => Ok(Some(r.into_string().unwrap())),
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(LyricsError::Http(e.to_string())),
        }
    };
    let q = Query { title: "Bohemian Rhapsody".into(), artist: "Queen".into(), album: "A Night at the Opera".into(), duration_s: 355 };
    let l = lookup_with(&q, &dir, &mut get).expect("http").expect("found");
    println!("{} synced lines, first {:?}", l.synced.len(), l.synced.first());
    assert!(l.synced.len() > 20);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pill + Music tab Lyrics view with real LRCLIB lines → spike-out/shots/lyrics-{pill,open,ask}.png
#[test]
#[ignore]
fn renders_lyrics() {
    use kiro_notch::ink::State;
    use kiro_notch::notch::{Notch, Screen};
    use kiro_notch::signals::{NowPlaying, Signal};
    use kiro_notch::ui::{eyes::EyePose, island::{Hit, Island, Show, Tab}};
    let agent = ureq::AgentBuilder::new().user_agent("Kiro Utility/test").build();
    let mut get = |url: &str, q: &[(&str, String)]| -> Result<Option<String>, LyricsError> {
        Ok(agent.get(url).query_pairs(q.iter().map(|(k, v)| (*k, v.as_str()))).call().ok().map(|r| r.into_string().unwrap()))
    };
    let q = Query { title: "Bohemian Rhapsody".into(), artist: "Queen".into(), album: "A Night at the Opera".into(), duration_s: 355 };
    let l = lookup_with(&q, &std::env::temp_dir().join("kiro-lyr-render"), &mut get).unwrap().unwrap();
    let np = NowPlaying { app_id: "Spotify.exe".into(), app_name: "Spotify".into(), title: q.title.clone(), artist: q.artist.clone(), album: q.album.clone(),
        duration_ms: 355_000, position_ms: 30_000, position_at: std::time::Instant::now(), rate: 1.0, playing: true, cover: None };
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../spike-out/shots");
    for (name, open, pref) in [("lyrics-ask", true, None), ("lyrics-pill", false, Some(true)), ("lyrics-open", true, Some(true))] {
        let mut isl = Island::sample();
        isl.s.apps.clear();
        isl.clock = "2:23 PM".into();
        isl.lyrics_pref = pref;
        isl.apply_signal(Signal::Media(Some(np.clone())), 0);
        isl.apply_signal(Signal::Lyrics(q.key(), Some(l.clone())), 0);
        isl.tab = Tab::Music;
        if open && pref.is_some() { isl.click(Hit::LyricsView, 0.0, 0); }
        let mut now = 1_000;
        let mut n = Notch::new(Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, now);
        n.set(if open { State::Open } else { State::Pill }, now);
        if open { isl.on_open(); isl.tab = Tab::Music; }
        let (w, h) = isl.measure(n.edge());
        n.set_content_size(w, h);
        for _ in 0..600 { now += 16; if !n.tick(now, 0.016) { break; } }
        let (pill, o, bump) = n.show();
        isl.animate(Show { pill, open: o, bump }, 1.0, true);
        let mut s = skia_safe::surfaces::raster_n32_premul((1280, 260)).unwrap();
        s.canvas().clear(skia_safe::Color::from_rgb(0x2a, 0x23, 0x66));
        n.paint_ink(s.canvas(), 0.0);
        isl.paint(s.canvas(), n.island_geo(), n.edge(), n.open_h(), n.pill_w(), EyePose::default(), now);
        std::fs::write(out.join(format!("{name}.png")), s.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap().as_bytes()).unwrap();
    }
}
