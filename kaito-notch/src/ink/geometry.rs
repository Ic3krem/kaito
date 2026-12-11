use super::*;

/// `sizes(st)`: (along, depth) for the current state; bump grows for mic/camera icons.
pub fn sizes(s: &Ctx) -> (f32, f32) {
    let side = s.edge.is_side();
    let open_w = if side { OPEN_SIDE } else { OPEN_WIDE };
    match s.state {
        State::Bump => {
            let b = match (s.hover, side) { (false, false) => BUMP_TOP, (false, true) => BUMP_SIDE, (true, false) => BUMP_HOVER_TOP, (true, true) => BUMP_HOVER_SIDE };
            let n = s.mic as i32 + s.cam as i32;
            if n == 0 { b } else { (b.0 + (if side { 14.0 } else { 15.0 }) * n as f32 + if side { 2.0 } else { 3.0 }, b.1) }
        }
        State::Rest => if side { REST_SIDE } else if s.edge == Edge::Bottom { REST_BOTTOM } else { REST_TOP },
        State::Float => (34.0, s.reach),
        State::Pill => (s.pill_w, 36.0),
        State::Open => (open_w, s.open_h),
        State::Pull => {
            let b = if side { BUMP_SIDE } else { BUMP_TOP };
            let q = (s.pull / 150.0).min(1.0);
            (b.0 + (open_w - b.0) * q, b.1 + (s.open_h - b.1).min(s.pull))
        }
    }
}

/// `target()`: spring targets (A along, O depth, U centre along the edge), clamped to the edge and RESERVE.
/// `stage_w/stage_h` = monitor size, `taskbar` = height kept for the taskbar (bottom docks above it).
pub fn targets(s: &Ctx, stage_w: f32, stage_h: f32, taskbar: f32) -> (f32, f32, f32) {
    let side = s.edge.is_side();
    let (w, h) = sizes(s);
    let hh = stage_h - if side { taskbar } else { 0.0 };
    let (mut a, mut o) = if matches!(s.state, State::Bump | State::Rest | State::Float) || !side { (w, h) } else { (h, w) };
    let len = if side { hh } else { stage_w };
    let (r0, r1) = reserve(s.edge);
    let inset = if s.edge == Edge::Bottom { taskbar } else { 0.0 };
    a = a.min(len - r0 - r1 - 8.0);
    o = o.min((if side { stage_w } else { hh - inset }) - 16.0);
    let u = (r0 + a / 2.0 + 4.0).max((len - r1 - a / 2.0 - 4.0).min(s.u));
    (a, o, u)
}

/// draw()'s flare `f` and corner `r` for along `a`, depth `oo` and depth velocity `ov`.
pub fn flare_radius(a: f32, oo: f32, ov: f32, m: &Motion) -> (f32, f32) {
    let sp = (ov.abs() / 900.0).min(1.0);
    let mut f = (oo * 0.45).min(14.0) * (1.0 + m.flare_grow * sp);
    let r = (if oo > 50.0 { R_OPEN } else { 18.0 }).min(a / 2.0).min((oo - f).max(0.0));
    if oo - r < f { f = (oo - r).max(0.0); }
    (f, r)
}

/// draw()'s outline (not resting, not floating), local top-edge coordinates. Takes the raw spring values.
pub fn outline(ap: f32, op: f32, ov: f32, m: &Motion) -> Vec<Cmd> {
    let a = ap.max(10.0);
    let oo = op.max(0.0);
    let (f, r) = flare_radius(a, oo, ov, m);
    let b = (ov * m.belly).clamp(-14.0, 14.0);
    vec![
        Cmd::M(-f, -1.0), Cmd::L(-f, 0.0), Cmd::Q(0.0, 0.0, 0.0, f), Cmd::L(0.0, oo - r), Cmd::Q(0.0, oo, r, oo),
        Cmd::C(a * 0.35, oo + b, a * 0.65, oo + b, a - r, oo), Cmd::Q(a, oo, a, oo - r), Cmd::L(a, f),
        Cmd::Q(a, 0.0, a + f, 0.0), Cmd::L(a + f, -1.0), Cmd::Z,
    ]
}

/// draw()'s `transform` map: local top-edge path -> screen, for edge, centre `u`, along `a`, stage `w`×`h`, taskbar inset.
pub fn edge_transform(e: Edge, u: f32, a: f32, w: f32, h: f32, inset: f32) -> skia_safe::Matrix {
    use skia_safe::Matrix;
    match e {
        Edge::Top => Matrix::translate((u - a / 2.0, 0.0)),
        Edge::Bottom => { let mut m = Matrix::translate((u + a / 2.0, h - inset)); m.pre_rotate(180.0, None); m }
        Edge::Left => { let mut m = Matrix::translate((0.0, u + a / 2.0)); m.pre_rotate(-90.0, None); m }
        Edge::Right => { let mut m = Matrix::translate((w, u - a / 2.0)); m.pre_rotate(90.0, None); m }
    }
}
