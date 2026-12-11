//! The artifact's control bar (index.html 564-577, 586-590) as actions on `Notch` + `Island`.
//! Only the `--dev` panel calls this; the ids are the artifact's button ids / data values.
use crate::ink::{Edge, State};
use crate::notch::{GameMode, Key, MotionMode, Notch};
use crate::ui::island::{Island, TopKind};
use crate::ui::sample::{App, Battery, Meet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DevAction {
    Motion(MotionMode), State(State), Edge(Edge),
    VolDown, VolUp, Mic, Cam, Download, Plug, Low,
    /// true = laptop
    Device(bool),
    Meet, Finish, Drop, CtrlAltK, GameMode(GameMode), Game, Approval, Menu,
}

impl DevAction {
    pub fn from_id(id: &str) -> Option<Self> {
        use DevAction as A;
        Some(match id {
            "mo:hybrid" => A::Motion(MotionMode::Hybrid), "mo:glide" => A::Motion(MotionMode::Glide), "mo:syrup" => A::Motion(MotionMode::Syrup),
            "st:bump" => A::State(State::Bump), "st:pill" => A::State(State::Pill), "st:open" => A::State(State::Open), "st:rest" => A::State(State::Rest),
            "ed:top" => A::Edge(Edge::Top), "ed:right" => A::Edge(Edge::Right), "ed:bottom" => A::Edge(Edge::Bottom), "ed:left" => A::Edge(Edge::Left),
            "vdn" => A::VolDown, "vup" => A::VolUp, "bmic" => A::Mic, "bcam" => A::Cam, "bdl" => A::Download,
            "bplug" => A::Plug, "blow" => A::Low, "dv:laptop" => A::Device(true), "dv:desktop" => A::Device(false),
            "bmeet" => A::Meet, "bfin" => A::Finish, "bdrop" => A::Drop, "bkey" => A::CtrlAltK,
            "gm:hide" => A::GameMode(GameMode::Hide), "gm:stats" => A::GameMode(GameMode::Stats), "bgame" => A::Game, "ap" => A::Approval, "bmenu" => A::Menu,
            _ => return None,
        })
    }
}

const FILES: [&str; 3] = ["Q4-report.pdf", "kaito-assets.zip", "invoice-2291.pdf"];
const CMDS: [&str; 3] = ["git push origin feature/notch", "npm install three", "rm -rf build/"];

/// Panel-side state the artifact keeps in `S` but the notch does not need.
#[derive(Debug)]
pub struct Dev { gmode: GameMode, fi: usize, ci: usize, bat: Battery }

impl Default for Dev {
    fn default() -> Self { Dev { gmode: GameMode::Hide, fi: 0, ci: 0, bat: Battery { pct: 64, chg: false } } }
}

fn asleep(n: &Notch) -> bool { n.state() == State::Rest || n.state() == State::Bump && !n.edge().is_side() }

impl Dev {
    /// One line for the panel: what the toggles are set to.
    pub fn status(&self, n: &Notch, i: &Island) -> String {
        let on = |b: bool| if b { "on" } else { "off" };
        format!("{:?} · {:?} · vol {}% · mic {} · cam {} · {} · game {} ({:?})",
            n.state(), n.edge(), i.s.vol, on(i.s.mic), on(i.s.cam),
            match i.s.bat { Some(b) => format!("laptop {}%{}", b.pct, if b.chg { " charging" } else { "" }), None => "desktop".into() },
            on(n.game.is_some()), self.gmode)
    }

    /// toast(): show it, then wake rest (or a top/bottom bump) to the pill unless a game runs.
    fn toast(&self, n: &mut Notch, i: &mut Island, kind: TopKind, text: &str, ms: u64, act: Option<&str>, now: u64) {
        if i.toast(kind, text, ms, act, now) { n.wake(now); }
    }

    pub fn apply(&mut self, a: DevAction, n: &mut Notch, i: &mut Island, now: u64) {
        use DevAction as A;
        match a {
            A::Motion(m) => n.set_mode(m),
            A::State(st) => { n.set(st, now); if n.state() == State::Open { i.on_open(); } }
            A::Edge(e) => n.move_to(e, now),
            A::VolUp | A::VolDown => {
                i.s.vol = if a == A::VolUp { (i.s.vol + 10).min(100) } else { i.s.vol.saturating_sub(10) };
                let t = format!("{}%", i.s.vol);
                self.toast(n, i, TopKind::Vol, &t, 1800, None, now);
            }
            A::Mic | A::Cam => {
                if a == A::Mic { i.s.mic = !i.s.mic } else { i.s.cam = !i.s.cam }
                n.set_mic_cam(i.s.mic, i.s.cam);
            }
            A::Download => {
                let t = format!("{} downloaded", FILES[self.fi % FILES.len()]);
                self.fi += 1;
                self.toast(n, i, TopKind::Dl, &t, 3500, None, now);
            }
            A::Device(laptop) => {
                if laptop {
                    i.s.bat.get_or_insert(self.bat);
                } else if let Some(b) = i.s.bat.take() {
                    self.bat = Battery { chg: false, ..b };
                    if i.s.toast.as_ref().is_some_and(|t| matches!(t.kind, TopKind::Chg | TopKind::Low)) { i.s.toast = None; }
                }
            }
            A::Plug => if let Some(b) = i.s.bat.as_mut() {
                b.chg = !b.chg;
                let (chg, pct) = (b.chg, b.pct);
                if chg { self.toast(n, i, TopKind::Chg, &format!("Charging · {pct}%"), 2500, None, now); }
            },
            A::Low => if let Some(b) = i.s.bat.as_mut() {
                *b = Battery { pct: 15, chg: false };
                self.toast(n, i, TopKind::Low, "Battery low · 15%", 4000, None, now);
            },
            A::Meet => {
                i.s.meet = Some(Meet { title: "Standup".into(), left_s: 300, join: None, id: None });
                if asleep(n) { n.set(State::Pill, now); }
            }
            A::Finish => {
                if let Some(w) = i.s.agents.get_mut(2) { w.busy = false; w.t = "finished".into(); }
                self.toast(n, i, TopKind::Done, "Writer finished · report ready", 6000, Some("Open"), now);
            }
            A::Drop => {
                i.s.dropping = true;
                if n.state() != State::Open { n.set(State::Open, now); i.on_open(); }
            }
            A::CtrlAltK => { n.key(Key::CtrlAltK, now); if n.state() == State::Open { i.on_open(); } }
            A::GameMode(g) => {
                self.gmode = g;
                if n.game.is_some() { n.game = Some(g); i.s.game = Some(g); n.set(State::Pill, now); }
            }
            A::Game => {
                let on = n.game.is_none();
                n.game = on.then_some(self.gmode);
                i.s.game = n.game;
                n.set(if on { State::Pill } else { State::Bump }, now);
            }
            A::Menu => n.key(crate::notch::Key::MenuKey, now),
            A::Approval => {
                i.s.apps.push(App { who: "Builder".into(), cmd: CMDS[self.ci % CMDS.len()].into(), ..Default::default() });
                self.ci += 1;
                if let Some(b) = i.s.agents.get_mut(1) { b.t = "waiting on you".into(); }
                if matches!(n.state(), State::Bump | State::Rest) { n.set(State::Pill, now); }
            }
        }
    }
}
