/// One spring of `tick()`: `p` position, `v` velocity, `t` target.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spring { pub p: f32, pub v: f32, pub t: f32 }

impl Spring {
    pub fn new(v: f32) -> Self { Spring { p: v, v: 0.0, t: v } }

    /// tick()'s `step`: 4 semi-implicit sub-steps; snaps when settled. Returns true while still moving.
    pub fn step(&mut self, k: f32, c: f32, m: f32, dt: f32, reduced: bool) -> bool {
        if reduced {
            self.p = self.t;
            self.v = 0.0;
            return false;
        }
        let h = dt / 4.0;
        for _ in 0..4 {
            self.v += ((-k * (self.p - self.t) - c * self.v) / m) * h;
            self.p += self.v * h;
        }
        if (self.p - self.t).abs() > 0.15 || self.v.abs() > 1.5 {
            true
        } else {
            self.p = self.t;
            self.v = 0.0;
            false
        }
    }
}
