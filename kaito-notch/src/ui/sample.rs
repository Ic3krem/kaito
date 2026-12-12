//! The artifact's state `S` (index.html line 283): sample data until the live sources (Tasks 6-10) replace it.
use super::island::TopKind;
use crate::notch::GameMode;

#[derive(Clone, Debug, Default)]
/// An approval waiting for the user. `id` = kaito-agents approval id (None = sample); `cls` = edit|command|install|git|outside|network.
pub struct App { pub who: String, pub cmd: String, pub id: Option<String>, pub cls: String }

impl App {
    /// The verb for the request ("install npm i x", "edit src/a.js"); sample requests are commands.
    pub fn verb(&self) -> &'static str {
        match self.cls.as_str() { "edit" => "edit", "install" => "install", "git" => "run git", "outside" => "work outside the project", "network" => "go online", _ => "run" }
    }
    pub fn what(&self) -> String {
        match self.cls.as_str() { "git" => self.cmd.clone(), "outside" | "network" => format!("{}: {}", self.verb(), self.cmd), _ => format!("{} {}", self.verb(), self.cmd) }
    }
}
#[derive(Clone, Debug, Default)]
/// `id` is the kaito-core task id; None for sample/local tasks. `d` = done, `doing` = in progress (menu column),
/// `due` = "yyyy-mm-dd".
pub struct Task { pub t: String, pub d: bool, pub id: Option<i64>, pub doing: bool, pub tag: String, pub due: Option<String> }
#[derive(Clone, Debug)]
pub struct Agent { pub n: String, pub c: u32, pub t: String, pub m: String, pub busy: bool }
#[derive(Clone, Debug)]
pub struct Track { pub t: String, pub a: String, pub len: u32, pub app: String }
#[derive(Clone, Debug)]
/// `left_s` ≤ 0 = started. `id` = the calendar event (None for the sample meeting).
pub struct Meet { pub title: String, pub left_s: i64, pub join: Option<String>, pub id: Option<String> }
#[derive(Clone, Debug)]
pub struct Toast { pub kind: TopKind, pub text: String, pub act: Option<String>, pub until: u64 }
#[derive(Clone, Debug)]
pub struct Pomo { pub len: u32, pub left: u32, pub run: bool, pub focus: bool }
#[derive(Clone, Debug)]
pub struct Music { pub i: usize, pub pos: u32, pub play: bool }
#[derive(Clone, Copy, Debug)]
pub struct Battery { pub pct: u8, pub chg: bool }

#[derive(Clone, Debug)]
pub struct State {
    pub meet: Option<Meet>,
    pub held: Vec<String>,
    pub shelf: Vec<String>,
    pub dropping: bool,
    /// None = desktop (no battery)
    pub bat: Option<Battery>,
    pub vol: u8,
    pub dev: usize,
    pub devs: Vec<String>,
    pub mic: bool,
    pub cam: bool,
    pub toast: Option<Toast>,
    pub game: Option<GameMode>,
    pub stats: (u8, u8, f32),
    pub tracks: Vec<Track>,
    pub mus: Music,
    pub apps: Vec<App>,
    pub tasks: Vec<Task>,
    pub pomo: Pomo,
    pub agents: Vec<Agent>,
}

impl State {
    pub fn sample() -> Self {
        let agent = |n: &str, c: u32, t: &str, m: &str, busy: bool| Agent { n: n.into(), c, t: t.into(), m: m.into(), busy };
        State {
            meet: None,
            held: vec![],
            shelf: vec![],
            dropping: false,
            bat: Some(Battery { pct: 64, chg: false }),
            vol: 62,
            dev: 0,
            devs: vec!["Speakers".into(), "Headphones".into(), "Monitor".into()],
            mic: false,
            cam: false,
            toast: None,
            game: None,
            stats: (34, 71, 9.8),
            tracks: vec![
                Track { t: "Late Night Drive".into(), a: "Lo-fi Collective".into(), len: 234, app: "Spotify".into() },
                Track { t: "Paper Lanterns".into(), a: "Mira Sol".into(), len: 198, app: "Spotify".into() },
                Track { t: "Slow Tide".into(), a: "Harbor Lights".into(), len: 261, app: "Spotify".into() },
            ],
            mus: Music { i: 0, pos: 72, play: true },
            apps: vec![App { who: "Builder".into(), cmd: "npm test -- --watch=false".into(), ..Default::default() }],
            tasks: vec![
                Task { t: "Review notch spec".into(), d: true, tag: "Kaito".into(), ..Default::default() },
                Task { t: "Pick a theme".into(), doing: true, tag: "Kaito".into(), ..Default::default() },
                Task { t: "Answer Writer about the report".into(), tag: "Work".into(), ..Default::default() },
            ],
            pomo: Pomo { len: 25 * 60, left: 25 * 60, run: false, focus: true },
            agents: vec![
                agent("Kaito", 0xc9a6ff, "planning today", "Claude", true),
                agent("Builder", 0xffb020, "waiting on you", "Claude", true),
                agent("Writer", 0x3ee08f, "drafting report", "ChatGPT", true),
                agent("Scout", 0x6fb5ff, "idle", "Gemini", false),
            ],
        }
    }
}

/// fmt(): mm:ss
pub fn mmss(s: i64) -> String { format!("{:02}:{:02}", s.max(0) / 60, s.max(0) % 60) }
