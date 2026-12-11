use super::Cmd;
use std::f32::consts::PI;

/// blob(): the round drop that carries the island between edges, stretched along its velocity. `t` = seconds.
pub fn blob(px: f32, py: f32, vx: f32, vy: f32, r: f32, t: f32) -> Vec<Cmd> {
    const N: usize = 48;
    let sp = ((vx * vx + vy * vy).sqrt() / 1400.0).min(1.0);
    let e = 1.0 + 0.35 * sp;
    let ph = vy.atan2(vx);
    let (c, s) = (ph.cos(), ph.sin());
    let mut out = Vec::with_capacity(N + 1);
    for i in 0..N {
        let th = i as f32 / N as f32 * PI * 2.0;
        let w = r * (1.0 + 0.035 * (3.0 * th + t * 3.5).sin() + 0.02 * (5.0 * th - t * 2.3).sin());
        let (lx, ly) = (th.cos() * w * e, th.sin() * w / e);
        let (x, y) = (px + lx * c - ly * s, py + lx * s + ly * c);
        out.push(if i == 0 { Cmd::M(x, y) } else { Cmd::L(x, y) });
    }
    out.push(Cmd::Z);
    out
}
