//! The native ink must reproduce the artifact's numbers (fixtures from tools/golden/notch-ink.mjs).
use kaito_notch::ink::{self, Cmd, Ctx, Edge, Motion, Spring, State, LiquidKind};
use serde_json::Value;

fn fixtures() -> Value {
    serde_json::from_str(include_str!("fixtures/ink.json")).unwrap()
}

fn edge(s: &str) -> Edge {
    match s { "top" => Edge::Top, "bottom" => Edge::Bottom, "left" => Edge::Left, _ => Edge::Right }
}
fn state(s: &str) -> State {
    match s { "bump" => State::Bump, "pill" => State::Pill, "open" => State::Open, "pull" => State::Pull, "rest" => State::Rest, _ => State::Float }
}
fn ctx(s: &Value) -> Ctx {
    Ctx {
        edge: edge(s["edge"].as_str().unwrap()),
        state: state(s["state"].as_str().unwrap()),
        hover: s["hover"].as_bool().unwrap(),
        mic: s["mic"].as_bool().unwrap(),
        cam: s["cam"].as_bool().unwrap(),
        pill_w: s["pillW"].as_f64().unwrap() as f32,
        open_h: s["openH"].as_f64().unwrap() as f32,
        pull: s["pull"].as_f64().unwrap() as f32,
        reach: s["reach"].as_f64().unwrap() as f32,
        u: s["u"].as_f64().unwrap() as f32,
    }
}
fn f(v: &Value) -> f32 { v.as_f64().unwrap() as f32 }
fn close(a: f32, b: f32, tol: f32, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: native {a} vs artifact {b}");
}

/// SVG `d` (M/L/Q/C/Z, absolute, space separated, as the artifact writes it) -> commands.
fn parse_d(d: &str) -> Vec<Cmd> {
    let mut out = Vec::new();
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in d.chars() {
        if "MLQCZ".contains(ch) {
            if !cur.trim().is_empty() { toks.push(cur.trim().to_string()); }
            toks.push(ch.to_string());
            cur.clear();
        } else if ch == ' ' {
            if !cur.trim().is_empty() { toks.push(cur.trim().to_string()); }
            cur.clear();
        } else { cur.push(ch); }
    }
    if !cur.trim().is_empty() { toks.push(cur.trim().to_string()); }
    let mut i = 0;
    let mut last = 'M';
    let num = |i: &mut usize, t: &Vec<String>| { let v: f32 = t[*i].parse().unwrap(); *i += 1; v };
    while i < toks.len() {
        let c = toks[i].chars().next().unwrap();
        if "MLQCZ".contains(c) && toks[i].len() == 1 { last = c; i += 1; if c == 'Z' { out.push(Cmd::Z); } continue; }
        out.push(match last {
            'M' => { let (x, y) = (num(&mut i, &toks), num(&mut i, &toks)); last = 'L'; Cmd::M(x, y) }
            'L' => Cmd::L(num(&mut i, &toks), num(&mut i, &toks)),
            'Q' => Cmd::Q(num(&mut i, &toks), num(&mut i, &toks), num(&mut i, &toks), num(&mut i, &toks)),
            'C' => Cmd::C(num(&mut i, &toks), num(&mut i, &toks), num(&mut i, &toks), num(&mut i, &toks), num(&mut i, &toks), num(&mut i, &toks)),
            _ => unreachable!(),
        });
    }
    out
}
fn nums(c: &Cmd) -> (char, Vec<f32>) {
    match *c {
        Cmd::M(a, b) => ('M', vec![a, b]),
        Cmd::L(a, b) => ('L', vec![a, b]),
        Cmd::Q(a, b, c, d) => ('Q', vec![a, b, c, d]),
        Cmd::C(a, b, c, d, e, f) => ('C', vec![a, b, c, d, e, f]),
        Cmd::Z => ('Z', vec![]),
    }
}
fn same_path(native: &[Cmd], d: &str, tol: f32, what: &str) {
    let art = parse_d(d);
    assert_eq!(native.len(), art.len(), "{what}: command count");
    for (n, a) in native.iter().zip(&art) {
        let ((nc, nv), (ac, av)) = (nums(n), nums(a));
        assert_eq!(nc, ac, "{what}: command kind");
        for (x, y) in nv.iter().zip(&av) { close(*x, *y, tol, what); }
    }
}
fn motion(name: &str) -> &'static Motion {
    if name == "glide" { &ink::GLIDE } else { &ink::SYRUP }
}

#[test]
fn sizes_match_artifact() {
    for c in fixtures()["sizes"].as_array().unwrap() {
        let (w, h) = ink::sizes(&ctx(&c["S"]));
        close(w, f(&c["w_h"][0]), 1e-3, "w");
        close(h, f(&c["w_h"][1]), 1e-3, "h");
    }
}

#[test]
fn targets_match_artifact() {
    for c in fixtures()["targets"].as_array().unwrap() {
        let (a, o, u) = ink::targets(&ctx(&c["S"]), f(&c["SR"]["width"]), f(&c["SR"]["height"]), 40.0);
        let e = &c["a_o_u"];
        close(a, f(&e[0]), 1e-3, "a");
        close(o, f(&e[1]), 1e-3, "o");
        close(u, f(&e[2]), 1e-3, "u");
    }
}

#[test]
fn outline_matches_artifact() {
    for c in fixtures()["outline"].as_array().unwrap() {
        let p = ink::outline(f(&c["a"]), f(&c["o"]), f(&c["ov"]), motion(c["motion"].as_str().unwrap()));
        same_path(&p, c["d"].as_str().unwrap(), 1e-3, "outline");
    }
}

#[test]
fn liquid_matches_artifact() {
    for c in fixtures()["liquid"].as_array().unwrap() {
        let kind = match c["kind"].as_str().unwrap() { "top" => LiquidKind::Top, "bottom" => LiquidKind::Bottom, "side" => LiquidKind::Side, _ => LiquidKind::Reach };
        let p = ink::liquid(f(&c["a"]), f(&c["oo"]), f(&c["k"]), f(&c["f"]), f(&c["r"]), kind, f(&c["t"]), c["down"].as_bool().unwrap());
        same_path(&p, c["d"].as_str().unwrap(), 0.06, "liquid"); // artifact rounds to 1-2 decimals
    }
}

#[test]
fn blob_matches_artifact() {
    for c in fixtures()["blob"].as_array().unwrap() {
        let p = ink::blob(f(&c["px"]), f(&c["py"]), f(&c["vx"]), f(&c["vy"]), f(&c["r"]), f(&c["t"]));
        same_path(&p, c["d"].as_str().unwrap(), 0.06, "blob");
    }
}

#[test]
fn spring_traces_match_artifact() {
    for c in fixtures()["springs"].as_array().unwrap() {
        let mut s = Spring { p: f(&c["p0"]), v: 0.0, t: f(&c["t"]) };
        for (n, fr) in c["frames"].as_array().unwrap().iter().enumerate() {
            let moving = s.step(f(&c["k"]), f(&c["c"]), f(&c["m"]), f(&c["dt"]), false);
            let what = format!("{} frame {n}", c["name"]);
            close(s.p, f(&fr[0]), 1e-3 * s.t.abs().max(1.0), &what);
            close(s.v, f(&fr[1]), 1e-2 * 100.0, &what);
            assert_eq!(moving, fr[2].as_bool().unwrap(), "{what}: moving");
        }
    }
}

#[test]
fn reduced_motion_jumps() {
    let mut s = Spring { p: 0.0, v: 5.0, t: 80.0 };
    assert!(!s.step(300.0, 35.0, 1.0, 0.016, true));
    assert_eq!((s.p, s.v), (80.0, 0.0));
}
