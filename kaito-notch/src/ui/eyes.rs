//! look(): Kaito's bump eyes follow the cursor, sleep after 20 s without mouse movement, smile on hover.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EyePose { pub dx: f32, pub dy: f32, pub sleepy: bool, pub happy: bool }

/// `cursor` and `centre` in stage DIP; times in ms.
pub fn look(cursor: Option<(f32, f32)>, centre: (f32, f32), side: bool, now: u64, last_move: u64, hover: bool) -> EyePose {
    let mut p = EyePose { sleepy: now.saturating_sub(last_move) > 20_000 && !hover, happy: hover, ..Default::default() };
    if let Some((mx, my)) = cursor {
        let (vx, vy) = (mx - centre.0, my - centre.1);
        let d = vx.hypot(vy);
        if d < 500.0 && d > 1.0 {
            let lim = if side { 2.0 } else { 3.0 };
            let k = (d / 120.0).min(1.0) * lim;
            p.dx = vx / d * k;
            p.dy = vy / d * k * 0.8;
        }
    }
    p
}
