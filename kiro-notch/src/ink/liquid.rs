use super::Cmd;
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiquidKind { Top, Bottom, Side, Reach }

/// liquid(): blend the bump outline (k=0) into a wobbling liquid profile (k=1). `t` = seconds, `down` = right edge.
pub fn liquid(a: f32, oo: f32, k: f32, f: f32, r: f32, kind: LiquidKind, t: f32, down: bool) -> Vec<Cmd> {
    const N: usize = 40;
    let mut out = vec![Cmd::M(-f, -1.0), Cmd::L(-f, 0.0)];
    let mut first = true;
    for i in 0..=N {
        let s = i as f32 / N as f32;
        let x = s * a;
        let e = x.min(a - x);
        let sn = (PI * s).sin().max(0.0); // f32 sin(PI) is a hair below 0: powf would give NaN
        let pb = if e >= r { oo } else { oo - r + (r * r - (r - e).powi(2)).max(0.0).sqrt() };
        let pl = match kind {
            LiquidKind::Reach => oo * sn.powf(1.8) * (1.0 + 0.03 * (t * 4.0 + s * 4.0).sin()),
            LiquidKind::Top => oo * 1.3 * sn.powf(1.15) * (1.0 + 0.04 * (t * 1.1 + s * 4.0).sin() + 0.025 * (t * 0.8).sin()),
            LiquidKind::Bottom => oo * 0.85 * sn.powf(0.35) * (1.0 + 0.035 * (t * 0.9 + s * 7.0).sin()),
            LiquidKind::Side => oo * sn.powf(0.75) * (0.5 + 0.75 * if down { s } else { 1.0 - s })
                * (1.0 + 0.045 * (t * 1.2 + s * 5.0).sin() + 0.025 * (t * 0.6 - s * 9.0).sin()),
        };
        let y = pb * (1.0 - k) + pl * k;
        // the artifact writes "Q0 0 x0 y0 L x1 y1 ...": the first point closes the quad from (0,0)
        out.push(if first { first = false; Cmd::Q(0.0, 0.0, x, y) } else { Cmd::L(x, y) });
    }
    out.extend([Cmd::Q(a, 0.0, a + f, 0.0), Cmd::L(a + f, -1.0), Cmd::Z]);
    out
}
