//! Random pointer/key/timer sequences with painting, to catch panics (the release build aborts on any).
use kaito_notch::notch::{Key, Notch, Screen};

#[test]
fn random_interactions_never_panic() {
    let screen = Screen { w: 1920.0, h: 1080.0, taskbar: 40.0 };
    let mut surf = skia_safe::surfaces::raster_n32_premul((1920, 1080)).unwrap();
    for seed in 1..=60u64 {
        let mut r = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let mut rnd = move |m: u32| { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((r >> 33) as u32) % m };
        let mut now = 1_000u64;
        let mut n = Notch::new(screen, now);
        let (mut x, mut y) = (960.0f32, 10.0f32);
        let mut down = false;
        for _ in 0..3000 {
            match rnd(10) {
                0 => { let g = n.island_geo(); x = g.x + g.w / 2.0; y = g.y + g.h / 2.0; n.pointer_down(x, y, rnd(4) == 0, now); down = true; }
                1 | 2 | 3 if down => { x = (x + rnd(240) as f32 - 120.0).clamp(-50.0, 1970.0); y = (y + rnd(240) as f32 - 120.0).clamp(-50.0, 1130.0); n.pointer_move(x, y, now); }
                4 => { n.pointer_up(now); down = false; }
                5 => n.double_click(rnd(3) == 0, now),
                6 => n.outside_press(now),
                7 => n.hover(rnd(2) == 0, now),
                8 => n.key([Key::Esc, Key::Enter, Key::ShiftF10, Key::MenuKey, Key::CtrlAltK][rnd(5) as usize], now),
                _ => { now += rnd(12_000) as u64; n.timer(now); }
            }
            now += 16;
            if let Some(d) = n.next_deadline() { if d <= now { n.timer(now); } }
            n.tick(now, 0.016);
            let t = now as f32 / 1000.0;
            n.paint_ink(surf.canvas(), t);
            n.paint_blob(surf.canvas(), t);
            let _ = n.take_events();
        }
    }
}
