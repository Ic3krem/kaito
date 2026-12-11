//! Live probe: what the signals thread reports on this PC. `cargo test --test signals_live -- --ignored --nocapture`
use std::{sync::mpsc, time::Duration};

#[test]
#[ignore]
fn reports_media_volume_outputs() {
    let (tx, rx) = mpsc::channel();
    let _h = kiro_notch::signals::start(move |s| { let _ = tx.send(s); });
    let mut got = Vec::new();
    while let Ok(s) = rx.recv_timeout(Duration::from_secs(3)) { println!("{s:?}"); got.push(s); }
    use kiro_notch::signals::Signal::*;
    assert!(got.iter().any(|s| matches!(s, Media(_))), "media");
    assert!(got.iter().any(|s| matches!(s, Volume { .. })), "volume");
    assert!(got.iter().any(|s| matches!(s, Outputs(o) if !o.is_empty())), "outputs");
    println!("battery: {:?}", kiro_notch::signals::battery::read());
}

/// Render the Music tab from this PC's live signals to spike-out/shots/live-music.png.
#[test]
#[ignore]
fn renders_live_music_tab() {
    use kiro_notch::ink::State;
    use kiro_notch::notch::{Notch, Screen};
    use kiro_notch::ui::{eyes::EyePose, island::{Island, Show, Tab}};
    let (tx, rx) = mpsc::channel();
    let _h = kiro_notch::signals::start(move |s| { let _ = tx.send(s); });
    let mut isl = Island::sample();
    isl.clock = "2:23 PM".into();
    while let Ok(s) = rx.recv_timeout(Duration::from_secs(2)) { isl.apply_signal(s, 0); }
    isl.apply_signal(kiro_notch::signals::Signal::Battery(kiro_notch::signals::battery::read()), 0);
    let mut now = 1_000;
    let mut n = Notch::new(Screen { w: 1280.0, h: 800.0, taskbar: 40.0 }, now);
    n.set(State::Open, now);
    isl.on_open();
    isl.tab = Tab::Music;
    let (w, h) = isl.measure(n.edge());
    n.set_content_size(w, h);
    for _ in 0..600 { now += 16; if !n.tick(now, 0.016) { break; } }
    let (pill, open, bump) = n.show();
    isl.animate(Show { pill, open, bump }, 1.0, true);
    let mut s = skia_safe::surfaces::raster_n32_premul((1280, 300)).unwrap();
    s.canvas().clear(skia_safe::Color::from_rgb(0x2a, 0x23, 0x66));
    n.paint_ink(s.canvas(), 0.0);
    isl.paint(s.canvas(), n.island_geo(), n.edge(), n.open_h(), n.pill_w(), EyePose::default(), now);
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../spike-out/shots/live-music.png");
    std::fs::write(&out, s.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap().as_bytes()).unwrap();
}
