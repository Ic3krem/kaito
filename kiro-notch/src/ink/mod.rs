//! The island's ink, ported line by line from design/kiro-complete/index.html (sizes, target, tick, draw,
//! liquid, blob). Parity with the artifact is pinned by tests/ink_parity.rs.
mod blob;
mod geometry;
mod liquid;
mod spring;

pub use blob::blob;
pub use geometry::{edge_transform, flare_radius, outline, sizes, targets};
pub use liquid::{liquid, LiquidKind};
pub use spring::Spring;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge { Top, Bottom, Left, Right }

impl Edge {
    pub fn is_side(self) -> bool { matches!(self, Edge::Left | Edge::Right) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Bump, Pill, Open, Pull, Rest, Float }

pub struct Motion { pub k: f32, pub c: f32, pub m: f32, pub ka: f32, pub ca: f32, pub belly: f32, pub flare_grow: f32 }

pub const GLIDE: Motion = Motion { k: 300.0, c: 35.0, m: 1.0, ka: 300.0, ca: 35.0, belly: 0.0, flare_grow: 0.0 };
pub const SYRUP: Motion = Motion { k: 150.0, c: 21.0, m: 1.0, ka: 95.0, ca: 18.0, belly: 0.012, flare_grow: 0.9 };

pub const OPEN_WIDE: f32 = 560.0;
pub const OPEN_SIDE: f32 = 290.0;
pub const R_OPEN: f32 = 22.0;
pub const BUMP_TOP: (f32, f32) = (56.0, 20.0);
pub const BUMP_SIDE: (f32, f32) = (44.0, 26.0);
pub const BUMP_HOVER_TOP: (f32, f32) = (64.0, 24.0);
pub const BUMP_HOVER_SIDE: (f32, f32) = (48.0, 30.0);
pub const REST_TOP: (f32, f32) = (60.0, 15.0);
pub const REST_BOTTOM: (f32, f32) = (90.0, 9.0);
pub const REST_SIDE: (f32, f32) = (72.0, 12.0);
pub const PILL_IDLE_MS: u64 = 5_000;
pub const REST_IDLE_MS: u64 = 10_000;
pub const OPEN_IDLE_MS: u64 = 15_000;
pub const LAND: f32 = 48.0;
pub const REACH: f32 = 150.0;
pub const DETACH: f32 = 90.0;

/// RESERVE[edge] = (start, end) along the edge kept free for the system.
pub fn reserve(e: Edge) -> (f32, f32) {
    match e { Edge::Top => (16.0, 150.0), Edge::Bottom => (16.0, 16.0), Edge::Left => (16.0, 16.0), Edge::Right => (44.0, 16.0) }
}

/// What `sizes()`/`target()` read from the artifact's `S`.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub edge: Edge,
    pub state: State,
    pub hover: bool,
    pub mic: bool,
    pub cam: bool,
    pub pill_w: f32,
    pub open_h: f32,
    pub pull: f32,
    pub reach: f32,
    pub u: f32,
}

/// An SVG-style path command in the island's local top-edge coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd { M(f32, f32), L(f32, f32), Q(f32, f32, f32, f32), C(f32, f32, f32, f32, f32, f32), Z }

pub fn to_skia(cmds: &[Cmd]) -> skia_safe::Path {
    let mut p = skia_safe::PathBuilder::new();
    for c in cmds {
        match *c {
            Cmd::M(x, y) => { p.move_to((x, y)); }
            Cmd::L(x, y) => { p.line_to((x, y)); }
            Cmd::Q(a, b, x, y) => { p.quad_to((a, b), (x, y)); }
            Cmd::C(a, b, c2, d, x, y) => { p.cubic_to((a, b), (c2, d), (x, y)); }
            Cmd::Z => { p.close(); }
        }
    }
    p.detach()
}
