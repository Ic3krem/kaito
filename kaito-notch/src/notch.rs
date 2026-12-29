//! The island's behaviour, ported from the original HTML prototype: set/detach/aim/land/release/moveTo,
//! the pointer handlers, hover intent, long press and the idle interval. Pure: times in ms, no Win32.
use crate::camera;
use crate::ink::{self, Ctx, Edge, LiquidKind, Motion, Spring, State, GLIDE, LAND, REACH, DETACH, SYRUP};

/// The monitor in DIP. `taskbar` = space kept at the bottom (the bottom edge docks above it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen { pub w: f32, pub h: f32, pub taskbar: f32 }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RectF { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key { Esc, Enter, ShiftF10, MenuKey, CtrlAltK }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event { OpenMenu, FocusTellKaito }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionMode { Hybrid, Glide, Syrup }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameMode { Hide, Stats }

const HOVER_INTENT_MS: u64 = 180;
const LONG_PRESS_MS: u64 = 500;
const DRAG_PX: f32 = 8.0;

#[derive(Clone, Copy)]
struct Drag { x: f32, y: f32, moved: bool, from: From }

#[derive(Clone, Copy, PartialEq)]
enum From { State(State), Slide }

#[derive(Default)]
struct Blob { on: bool, vis: bool, fly: bool, merge: bool, r: f32, st: Option<State> }

pub struct Notch {
    c: Ctx,
    screen: Screen,
    a: Spring,
    o: Spring,
    u: Spring,
    bx: Spring,
    by: Spring,
    b: Blob,
    mo: &'static Motion,
    pub mode: MotionMode,
    pub game: Option<GameMode>,
    pub reduced: bool,
    /// An input inside the island has focus: idle timers pause (artifact `focused`).
    pub input_focused: bool,
    rk: f32,
    drag: Option<Drag>,
    last: u64,
    hover_at: Option<u64>,
    press_at: Option<u64>,
    /// Hold time that opens the menu; None = long press off (Settings).
    pub long_press: Option<u64>,
    geo: RectF,
    events: Vec<Event>,
    /// Song (lyrics cache key) playing with synced lyrics right now, and the one a double tap bumped away.
    lyric_song: Option<String>,
    lyric_hidden: Option<String>,
    /// A real camera notch on this screen; Kaito lives in it while on the top edge.
    camera: Option<RectF>,
    /// Width of the open island around the camera (`Island::measure`).
    open_w: f32,
    /// Nothing to tell but the time: around a camera that is not worth a strip.
    idle: bool,
    /// A full-screen app is in front and Kaito rests in the camera: only `call` and the user wake it.
    pub calm: bool,
    /// Around a camera, rest with the eyes beside it instead of hiding behind it.
    pub eyes: bool,
}

impl Notch {
    /// As the artifact starts: centre of the top edge, growing into the pill.
    pub fn new(screen: Screen, now: u64) -> Self {
        let mut n = Notch {
            c: Ctx { edge: Edge::Top, state: State::Pill, hover: false, mic: false, cam: false, pill_w: 200.0, open_h: 300.0, pull: 0.0, reach: 0.0, u: screen.w / 2.0 },
            screen,
            a: Spring::new(56.0),
            o: Spring::new(0.0),
            u: Spring::new(screen.w / 2.0),
            bx: Spring::default(),
            by: Spring::default(),
            b: Blob::default(),
            mo: &GLIDE,
            mode: MotionMode::Hybrid,
            game: None,
            reduced: false,
            input_focused: false,
            rk: 0.0,
            drag: None,
            last: now,
            hover_at: None,
            press_at: None,
            long_press: Some(LONG_PRESS_MS),
            geo: RectF::default(),
            events: Vec::new(),
            lyric_song: None,
            lyric_hidden: None,
            camera: None,
            open_w: ink::OPEN_WIDE,
            idle: false,
            calm: false,
            eyes: false,
        };
        n.set(State::Pill, now);
        n.update_geo();
        n
    }

    pub fn state(&self) -> State { self.c.state }
    pub fn edge(&self) -> Edge { self.c.edge }
    pub fn hovering(&self) -> bool { self.c.hover }
    pub fn last_use(&self) -> u64 { self.last }
    pub fn island_geo(&self) -> RectF { self.geo }
    pub fn pill_w(&self) -> f32 { self.c.pill_w }
    pub fn open_h(&self) -> f32 { self.c.open_h }

    /// The artifact's showPill / showOpen / showBump: content appears once the shape has nearly reached it.
    pub fn show(&self) -> (bool, bool, bool) {
        let (a, oo, st) = (self.a.p, self.o.p, self.c.state);
        if self.cam().is_some() {
            let there = a >= self.a.t * 0.9 && oo >= self.o.t * 0.9;
            // shrinking: gone at once, or it would hang under the camera
            let fits = a <= self.a.t * 1.1 && oo <= self.o.t * 1.1;
            return (st == State::Pill && there, st == State::Open && there, st == State::Bump && there && fits);
        }
        (
            st != State::Bump && oo >= 32.0 && a >= self.c.pill_w * 0.9,
            st == State::Open && a >= self.a.t * 0.9 && oo >= self.o.t * 0.9,
            st == State::Bump && oo <= 32.0,
        )
    }
    pub fn motion(&self) -> &'static Motion { self.mo }
    /// How much of the resting drop's liquid outline is still mixed into the shape (0 = the round outline).
    pub fn rest_mix(&self) -> f32 { self.rk }
    pub fn take_events(&mut self) -> Vec<Event> { std::mem::take(&mut self.events) }

    /// Content sizes from the island's layout (artifact `measure()`).
    pub fn set_content_size(&mut self, pill_w: f32, open_h: f32) {
        if (pill_w, open_h) != (self.c.pill_w, self.c.open_h) {
            self.c.pill_w = pill_w;
            self.c.open_h = open_h;
            self.retarget();
        }
    }
    /// The screen's camera notch, or None (`camera::from_screen`).
    pub fn set_camera(&mut self, c: Option<RectF>, now: u64) {
        if c == self.camera { return; }
        self.camera = c;
        if self.cam().is_some() { self.set(self.c.state, now); } else { self.retarget(); }
    }

    /// The camera Kaito is wrapped around right now.
    pub fn cam(&self) -> Option<RectF> { self.camera.filter(|_| self.c.edge == Edge::Top && self.c.state != State::Float) }

    /// Around a camera: how wide the open island is, and whether there is nothing to tell.
    pub fn set_around(&mut self, open_w: f32, idle: bool, now: u64) {
        let (ended, began) = (idle && !self.idle, !idle && self.idle);
        self.idle = idle;
        if open_w != self.open_w { self.open_w = open_w; self.retarget(); }
        if self.cam().is_none() || self.drag.is_some() { return; }
        if ended && self.c.state == State::Pill { self.set(State::Bump, now); }
        // a song started: its title drops for a moment, then the eyes are back
        if began { self.wake(now); }
    }

    pub fn set_mic_cam(&mut self, mic: bool, cam: bool) {
        if (mic, cam) != (self.c.mic, self.c.cam) {
            self.c.mic = mic;
            self.c.cam = cam;
            self.retarget();
        }
    }
    pub fn set_screen(&mut self, s: Screen, now: u64) {
        let _ = now;
        if s != self.screen {
            self.screen = s;
            self.retarget();
        }
    }
    pub fn set_mode(&mut self, m: MotionMode) {
        self.mode = m;
        self.mo = match m { MotionMode::Syrup => &SYRUP, _ => &GLIDE };
    }

    fn side(&self) -> bool { self.c.edge.is_side() }

    /// `set(st)`
    pub fn set(&mut self, st: State, now: u64) {
        let bare = self.side() || self.camera.is_some() && self.c.edge == Edge::Top && self.idle;
        let st = if self.game == Some(GameMode::Stats) { State::Pill } else if bare && st == State::Pill { State::Bump } else { st };
        if self.mode == MotionMode::Hybrid {
            let into = matches!(st, State::Bump | State::Rest);
            let from = matches!(self.c.state, State::Bump | State::Rest | State::Pull);
            self.mo = if into || from { &SYRUP } else { &GLIDE };
        }
        self.c.state = st;
        self.last = now;
        self.retarget();
    }

    /// The menu opened (artifact openMenu): an open island sinks to the bump so it does not sit under the menu.
    pub fn sink_for_menu(&mut self, now: u64) {
        if self.c.state == State::Open { self.set(State::Bump, now); }
    }

    /// `target()`
    fn retarget(&mut self) {
        if let Some(cam) = self.cam() {
            let (a, o) = camera::sizes(cam, self.c.state, self.c.pill_w, self.open_w, self.c.open_h, self.c.pull);
            self.c.u = cam.x + cam.w / 2.0;
            (self.a.t, self.o.t, self.u.t) = (a.min(self.screen.w - 16.0), o.min(self.screen.h - 16.0), self.c.u);
            return;
        }
        let (a, o, u) = ink::targets(&self.c, self.screen.w, self.screen.h, self.screen.taskbar);
        self.c.u = u;
        self.a.t = a;
        self.o.t = o;
        self.u.t = u;
    }

    fn nearest(&self, x: f32, y: f32) -> (Edge, f32, f32) {
        let (w, h) = (self.screen.w, self.screen.h - self.screen.taskbar);
        let d = [(Edge::Top, y), (Edge::Bottom, h - y), (Edge::Left, x), (Edge::Right, w - x)];
        // reduce((p,q)=>d[p]<d[q]?p:q): ties go to the later edge
        let mut best = d[0];
        for q in &d[1..] {
            if !(best.1 < q.1) { best = *q; }
        }
        let u = if best.0.is_side() { y } else { x };
        (best.0, best.1, u)
    }

    fn contact(&self, e: Edge, u: f32) -> (f32, f32) {
        match e {
            Edge::Top => (u, 0.0),
            Edge::Bottom => (u, self.screen.h - self.screen.taskbar),
            Edge::Left => (0.0, u),
            Edge::Right => (self.screen.w, u),
        }
    }

    fn set_edge(&mut self, e: Edge, u: f32) {
        if e != self.c.edge {
            self.c.edge = e;
            self.o.p = 0.0;
            self.o.v = 0.0;
            self.a.p = 24.0;
            self.a.v = 0.0;
            self.u.p = u;
            self.u.v = 0.0;
        }
        self.c.u = u;
    }

    fn detach(&mut self) {
        let g = self.geo;
        self.bx = Spring::new(g.x + g.w / 2.0);
        self.by = Spring::new(g.y + g.h / 2.0);
        self.b.r = ((g.w * g.h).sqrt() / 2.4).clamp(16.0, 24.0);
        self.b.st = Some(if self.c.state == State::Open { State::Open } else { State::Pill });
        self.b.on = true;
        self.b.vis = true;
        self.b.fly = false;
        self.b.merge = false;
        self.c.pull = 0.0;
        self.c.reach = 0.0;
        self.c.state = State::Float;
        self.mo = &SYRUP;
        self.retarget();
    }

    fn aim(&mut self, x: f32, y: f32) -> f32 {
        let (e, d, u) = self.nearest(x, y);
        self.set_edge(e, u);
        self.c.reach = ((REACH - d) / REACH).max(0.0) * 16.0;
        self.retarget();
        d
    }

    fn land(&mut self, now: u64) {
        self.b.on = false;
        self.b.fly = false;
        self.b.merge = true;
        (self.bx.t, self.by.t) = self.contact(self.c.edge, self.c.u);
        self.set(self.b.st.unwrap_or(State::Pill), now);
    }

    fn release(&mut self) {
        self.b.on = false;
        self.b.fly = true;
        self.aim(self.bx.t, self.by.t);
        (self.bx.t, self.by.t) = self.contact(self.c.edge, self.c.u);
    }

    /// toast(): a new toast wakes rest (or a top/bottom bump) to the pill, unless a game runs.
    pub fn wake(&mut self, now: u64) { if !self.calm { self.call(now); } }

    /// `wake`, also over a full-screen app: something needs an answer.
    pub fn call(&mut self, now: u64) {
        let asleep = self.c.state == State::Rest || self.c.state == State::Bump && !self.side();
        if asleep && self.game.is_none() { self.set(State::Pill, now); }
    }

    /// `moveTo(edge)`: the toolbar/setting edge change, flown as a blob.
    pub fn move_to(&mut self, e: Edge, now: u64) {
        let _ = now;
        if e == self.c.edge || self.c.state == State::Float { return; }
        self.detach();
        let mid = if e.is_side() { self.screen.h - self.screen.taskbar } else { self.screen.w } / 2.0;
        self.set_edge(e, mid);
        self.retarget();
        self.b.on = false;
        self.b.fly = true;
        (self.bx.t, self.by.t) = self.contact(self.c.edge, self.c.u);
    }

    // ---------- pointer ----------
    pub fn pointer_down(&mut self, x: f32, y: f32, on_control: bool, now: u64) {
        if on_control { return; }
        self.drag = Some(Drag { x, y, moved: false, from: From::State(self.c.state) });
        self.last = now;
        self.press_at = self.long_press.map(|ms| now + ms);
    }

    pub fn pointer_move(&mut self, x: f32, y: f32, now: u64) {
        self.last = now;
        let Some(mut d) = self.drag else { return };
        if !d.moved && (x - d.x).hypot(y - d.y) > DRAG_PX {
            d.moved = true;
            self.press_at = None;
        }
        self.drag = Some(d);
        if !d.moved || self.game.is_some() { return; }
        if self.b.on {
            self.bx.t = x;
            self.by.t = y;
            if self.aim(x, y) < LAND {
                self.land(now);
                self.drag = Some(Drag { x, y, moved: true, from: From::Slide });
            }
            return;
        }
        let (w, h) = (self.screen.w, self.screen.h - self.screen.taskbar);
        let dist = match self.c.edge { Edge::Top => y, Edge::Bottom => h - y, Edge::Left => x, Edge::Right => w - x };
        let (near, _, _) = self.nearest(x, y);
        let pulling = matches!(d.from, From::State(State::Bump | State::Rest));
        let perp = if self.side() { (x - d.x).abs() } else { (y - d.y).abs() };
        if self.c.state != State::Float && (near != self.c.edge || !pulling && self.c.state != State::Open && perp > DETACH) {
            self.detach();
            self.bx.t = x;
            self.by.t = y;
            self.aim(x, y);
            return;
        }
        if pulling {
            self.c.pull = (dist - 4.0).max(0.0);
            self.c.state = State::Pull;
            self.retarget();
            return;
        }
        self.c.u = if self.side() { y } else { x };
        self.retarget();
    }

    pub fn pointer_up(&mut self, now: u64) {
        self.press_at = None;
        let Some(d) = self.drag.take() else { return };
        if self.b.on { self.release(); return; }
        if self.game.is_some() { return; }
        if !d.moved {
            match self.c.state {
                State::Rest => self.set(State::Bump, now),
                State::Bump => self.set(if self.side() || self.cam().is_some() { State::Open } else { State::Pill }, now),
                State::Pill => self.set(State::Open, now),
                _ => {}
            }
            return;
        }
        if self.c.state == State::Pull {
            let far = self.c.pull > 60.0;
            self.c.pull = 0.0;
            self.set(if far { State::Open } else { State::Bump }, now);
        }
    }

    /// Capture taken away mid-drag (Alt+Tab, UAC): a moved drag ends like a release; a press is cancelled.
    pub fn capture_lost(&mut self, now: u64) {
        match self.drag {
            Some(d) if d.moved => self.pointer_up(now),
            _ => { self.drag = None; self.press_at = None; }
        }
    }

    pub fn double_click(&mut self, on_control: bool, now: u64) {
        if self.c.state == State::Open && !on_control {
            // a double tap during lyrics means "not now": stay a bump until the next song
            if self.lyrics_up() { self.lyric_hidden = self.lyric_song.clone(); }
            self.set(State::Bump, now);
        }
    }

    /// The song now playing with synced lyrics (None: no music, paused, or no synced lyrics).
    /// While set, the pill stays up to show them line by line; a song starting brings a bump/rest back to the pill.
    pub fn set_lyrics(&mut self, song: Option<String>, now: u64) {
        if song == self.lyric_song { return; }
        let was = self.lyrics_up();
        self.lyric_song = song;
        let calm = self.drag.is_none() && self.game.is_none() && !self.side() && !self.calm;
        if self.lyrics_up() && !was && calm && matches!(self.c.state, State::Bump | State::Rest) { self.set(State::Pill, now); }
    }

    fn lyrics_up(&self) -> bool { self.lyric_song.is_some() && self.lyric_song != self.lyric_hidden }

    pub fn outside_press(&mut self, now: u64) {
        if self.c.state == State::Open { self.set(State::Pill, now); }
    }

    pub fn hover(&mut self, inside: bool, now: u64) {
        if inside {
            if !self.c.hover && self.hover_at.is_none() { self.hover_at = Some(now + HOVER_INTENT_MS); }
        } else {
            self.hover_at = None;
            if self.c.hover {
                self.c.hover = false;
                if self.c.state == State::Bump { self.retarget(); }
            }
            self.last = now;
        }
    }

    pub fn key(&mut self, k: Key, now: u64) {
        match k {
            Key::Esc => self.set(State::Bump, now),
            Key::Enter => if self.c.state != State::Open {
                self.set(if self.c.state == State::Bump && !self.side() && self.cam().is_none() { State::Pill } else { State::Open }, now)
            },
            Key::ShiftF10 | Key::MenuKey => self.events.push(Event::OpenMenu),
            Key::CtrlAltK => if self.game.is_none() {
                self.set(State::Open, now);
                self.events.push(Event::FocusTellKaito);
            },
        }
    }

    /// Long press fired: the press is consumed (the artifact drops the drag and opens the menu).
    fn long_press(&mut self) {
        if matches!(self.drag, Some(d) if !d.moved) {
            self.drag = None;
            self.events.push(Event::OpenMenu);
        }
    }

    // ---------- timers ----------
    fn idle_ms(&self) -> Option<u64> {
        let eyes = self.eyes && !self.calm && self.cam().is_some();
        match self.c.state {
            State::Bump if eyes => None,
            State::Rest if eyes => Some(0),
            State::Pill if self.lyrics_up() && !self.calm => None,
            State::Bump if self.cam().is_some() => Some(camera::BUMP_IDLE_MS),
            State::Pill => Some(ink::PILL_IDLE_MS),
            State::Bump if self.game.is_none() => Some(ink::REST_IDLE_MS),
            State::Open => Some(ink::OPEN_IDLE_MS),
            _ => None,
        }
    }

    /// The next time `timer()` has work: hover intent, long press, or the idle step.
    pub fn next_deadline(&self) -> Option<u64> {
        let idle = if self.drag.is_none() && !self.c.hover && !self.input_focused { self.idle_ms().map(|ms| self.last + ms) } else { None };
        [self.hover_at, self.press_at, idle].into_iter().flatten().min()
    }

    /// Run whatever is due at `now` (the artifact's hover timeout, long-press timeout and 300 ms idle interval).
    pub fn timer(&mut self, now: u64) {
        if matches!(self.hover_at, Some(t) if now >= t) {
            self.hover_at = None;
            self.c.hover = true;
            match self.c.state {
                State::Rest => self.set(State::Bump, now),
                State::Bump => self.retarget(),
                _ => {}
            }
        }
        if matches!(self.press_at, Some(t) if now >= t) {
            self.press_at = None;
            self.long_press();
        }
        let quiet = self.drag.is_none() && !self.c.hover && !self.input_focused
            && matches!(self.idle_ms(), Some(ms) if now > self.last + ms);
        if quiet {
            match self.c.state {
                State::Open if self.lyrics_up() && !self.side() => self.set(State::Pill, now),
                State::Pill | State::Open => self.set(State::Bump, now),
                State::Bump => self.set(State::Rest, now),
                State::Rest => self.set(State::Bump, now),
                _ => {}
            }
        }
    }

    /// One frame of `tick()`. Returns true while another frame is needed.
    pub fn tick(&mut self, now: u64, dt: f32) -> bool {
        let dt = dt.min(0.032);
        let m = self.mo;
        let r = self.reduced;
        let mut mv = false;
        mv |= self.o.step(m.k, m.c, m.m, dt, r);
        mv |= self.a.step(m.ka, m.ca, m.m, dt, r);
        mv |= self.u.step(m.k, m.c + 8.0, m.m, dt, r);
        // in a camera notch rest is still: no drop, no frames
        let drop = self.c.state == State::Rest && self.cam().is_none();
        let rt = if drop { 1.0 } else { 0.0 };
        // Into rest the drop forms slowly; out of it the liquid outline (40 straight pieces) must hand over to the
        // round one as fast as the shape grows, or an opening island shows faceted, slanted corners for ~1.5 s.
        let rate = if rt > self.rk { 3.0 } else { 25.0 };
        self.rk = if r { rt } else { self.rk + (rt - self.rk) * (dt * rate).min(1.0) };
        if (self.rk - rt).abs() > 0.02 { mv = true; } else { self.rk = rt; }
        if drop && !r { mv = true; }
        if self.b.vis {
            let (k, c) = if self.b.on { (520.0, 34.0) } else { (140.0, 17.0) };
            self.bx.step(k, c, 1.0, dt, r);
            self.by.step(k, c, 1.0, dt, r);
            mv = true;
            if self.b.fly {
                let dd = (self.bx.p - self.bx.t).hypot(self.by.p - self.by.t);
                self.c.reach = ((REACH - dd) / REACH).max(0.0) * 16.0;
                self.retarget();
                if dd < self.b.r + 6.0 { self.land(now); }
            }
            if self.b.merge {
                self.b.r += (0.0 - self.b.r) * (dt * 12.0).min(1.0);
                if self.b.r < 1.2 || r { self.b.vis = false; self.b.merge = false; }
            }
        }
        self.update_geo();
        mv || self.drag.is_some()
    }

    /// draw()'s island rectangle in stage coordinates.
    fn update_geo(&mut self) {
        let a = self.a.p.max(10.0);
        let oo = self.o.p.max(0.0);
        let u = self.u.p;
        let (w, h) = (self.screen.w, self.screen.h);
        let ins = if self.c.edge == Edge::Bottom { self.screen.taskbar } else { 0.0 };
        self.geo = match self.c.edge {
            Edge::Top => RectF { x: u - a / 2.0, y: 0.0, w: a, h: oo },
            Edge::Bottom => RectF { x: u - a / 2.0, y: h - ins - oo, w: a, h: oo },
            Edge::Left => RectF { x: 0.0, y: u - a / 2.0, w: oo, h: a },
            Edge::Right => RectF { x: w - oo, y: u - a / 2.0, w: oo, h: a },
        };
    }

    /// Blob bounds while it is visible (the host gives it its own window).
    pub fn blob_geo(&self) -> Option<RectF> {
        if !self.b.vis { return None; }
        let r = self.b.r * 1.4 + 2.0;
        Some(RectF { x: self.bx.p - r, y: self.by.p - r, w: 2.0 * r, h: 2.0 * r })
    }

    /// Paint the island ink in stage coordinates (the host translates to its window). `t` = seconds, for the wobble.
    pub fn paint_ink(&self, canvas: &skia_safe::Canvas, t: f32) {
        let a = self.a.p.max(10.0);
        let oo = self.o.p.max(0.0);
        let (f, r) = ink::flare_radius(a, oo, self.o.v, self.mo);
        let cmds = if let Some(cam) = self.cam() {
            camera::outline(cam, a, oo)
        } else if self.c.state == State::Float {
            ink::liquid(a, oo, 1.0, f, r, LiquidKind::Reach, t, false)
        } else if self.rk > 0.0 {
            let kind = match self.c.edge { Edge::Top => LiquidKind::Top, Edge::Bottom => LiquidKind::Bottom, _ => LiquidKind::Side };
            ink::liquid(a, oo, self.rk, f, r, kind, t, self.c.edge == Edge::Right)
        } else {
            ink::outline(self.a.p, self.o.p, self.o.v, self.mo)
        };
        let ins = if self.c.edge == Edge::Bottom { self.screen.taskbar } else { 0.0 };
        let m = ink::edge_transform(self.c.edge, self.u.p, a, self.screen.w, self.screen.h, ins);
        let mut paint = skia_safe::Paint::default();
        paint.set_anti_alias(true);
        paint.set_color(skia_safe::Color::BLACK);
        canvas.save();
        canvas.concat(&m);
        canvas.draw_path(&ink::to_skia(&cmds), &paint);
        canvas.restore();
    }

    pub fn paint_blob(&self, canvas: &skia_safe::Canvas, t: f32) {
        if !self.b.vis { return; }
        let mut paint = skia_safe::Paint::default();
        paint.set_anti_alias(true);
        paint.set_color(skia_safe::Color::BLACK);
        canvas.draw_path(&ink::to_skia(&ink::blob(self.bx.p, self.by.p, self.bx.v, self.by.v, self.b.r, t)), &paint);
    }
}
