//! The island's content, ported from the artifact's build()/paint()/top()/measure() and its CSS.
//! Layout numbers come from the original HTML prototype (head 36, panes 104, foot 6+26+13+10, radii 12/22).
use super::eyes::EyePose;
use super::kit::{self, circle, font, inset, rect, rgba, rrect, text, text_center, text_right, white, width, W};
use super::sample::{mmss, Agent, App, Battery, Meet, Music, State, Toast, Track};
use crate::calendar::{self as cal, CalEvent};
use crate::lyrics::{self, Lyrics, Query};
use crate::signals::{MediaCmd, MediaSession, NowPlaying, Signal};
use super::text_input::TextInput;
use super::thread::Thread;
use crate::camera::{ROW, WING};
use crate::ink::{Edge, OPEN_SIDE, OPEN_WIDE};
use crate::notch::{GameMode, RectF};
use crate::sound::Sound;
use skia_safe::{Canvas, Paint, PaintStyle};
use std::{cell::RefCell, time::Instant};

/// Characters the chat box takes (dropped files put their paths in it).
const ASK_MAX: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopKind { None, Stats, Vol, Meet, Focus, Done, Dl, Chg, Low }

#[derive(Clone, Debug, PartialEq)]
pub struct TopLine { pub kind: TopKind, pub text: String, pub act: Option<String>, pub music: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab { Today, Calendar, Chat, Agents, Github, Music }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputId { Ask, AddTask }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit { Tab(Tab), Gear,
    /// Chat tab: the messages, a new chat, the chat window.
    Thread, NewChat, FullChat,
    /// GitHub tab: the repository, its latest release, an activity row (index into the items).
    GitRepo, GitRelease, GitItem(usize),
    LyricsYes, LyricsNo, LyricsView, Pact, PPlay, PReset, TAdd, Task(usize), Join, NewEvent, CalToday, MPrev, MPlay, MNext, Dev, Vol(RectF), Allow, Deny, Input(InputId), Send, Give(usize), Unpark(usize), Zone(Zone),
    /// Calendar tab: month arrows, a day (local day number), Day/Week, + Event, an event's Join (index into the events).
    CalPrev, CalNext, CalDay(i64), CalView, CalAdd, CalJoin(usize) }

/// The two drop zones shown while files are dragged over the island (artifact `.dropz`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone { Kaito, Park }

#[derive(Clone, Debug, PartialEq)]
pub enum Action { None, Relayout, OpenMenu, OpenMenuPage(&'static str), OpenUrl(String), Focus(InputId) }

/// What the shape currently shows (artifact showPill/showOpen/showBump).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Show { pub pill: bool, pub open: bool, pub bump: bool }

const HEAD: f32 = 36.0;
const PANE: f32 = 104.0;
/// Padding 6 + field 26 + padding 10, plus 13: the artifact has no doctype, so quirks mode gives its form a 1em margin.
const FOOT: f32 = 6.0 + 26.0 + 13.0 + 10.0;
/// GitHub tab: the latest release on top, then five rows of activity.
const GIT_PANE: f32 = 34.0 + 6.0 + 26.0 + 5.0 * 20.0 + 6.0;
/// The one-time "Show lyrics?" strip under the Music card.
const LYR_ASK: f32 = 30.0;
const SHELF_ROW: f32 = 22.0 + 6.0;
/// Calendar tab: the pane on the top/bottom edge (month grid | agenda), and the grid and agenda stacked on the sides.
const CAL_PANE: f32 = 196.0;
const CAL_GRID_W: f32 = 236.0;
const CAL_LIST_SIDE: f32 = 132.0;
/// Chat tab: it grows with the messages up to this height, then scrolls; a side edge is narrower, so taller.
const CHAT_PANE: f32 = 236.0;
const CHAT_SIDE: f32 = 320.0;
/// Approval strip width that is not text: two 54 px buttons and the gaps.
const APPROVAL_SIDE: f32 = 2.0 * 54.0 + 38.0;
const DAY_MS: i64 = 86_400_000;
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const WD: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const PLACE_AI: &str = if cfg!(target_os = "macos") { "Ask Kaito…   Ctrl+Option+K" } else { "Ask Kaito…   Ctrl+Alt+K" };
const PLACE_QUICK: &str = "Quick add: task, reminder or event…";

/// What the chat window opens with: text to send, or the chat to show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatOpen { pub ask: String, pub chat: Option<String> }

pub struct Island {
    pub s: State,
    /// (width, height) of the camera notch the island is wrapped around; the host sets it for the top edge only.
    pub camera: Option<(f32, f32)>,
    pub tab: Tab,
    ai: bool,
    pub ask: TextInput,
    pub add: TextInput,
    pub add_open: bool,
    pub focus: Option<InputId>,
    pub clock: String,
    /// kaito-core: None = sample tasks (no core), Some(online).
    pub live: Option<bool>,
    /// Requests for kaito-core (kind, data); the host sends and clears them.
    pub core_out: Vec<(String, serde_json::Value)>,
    /// Open the chat window, drained by the host.
    pub chat_out: Option<ChatOpen>,
    pub thread: Thread,
    /// The island is open; an answer that arrives while its tab is not on screen opens there next time.
    open: bool,
    unread: bool,
    /// The watched GitHub repository (menu, Settings), and whether it has news you have not looked at.
    pub git: crate::github::Update,
    git_new: bool,
    /// kaito-agents' agents and projects lists and kaito-core's `{provider: bool}` key status, as replied (menu pages).
    pub ai_agents: serde_json::Value,
    pub projects: serde_json::Value,
    /// Which team is used ({mode}), the starter skills and the agents' board (agents/team.mjs, skills.mjs, board.mjs).
    pub team: serde_json::Value,
    pub skills: serde_json::Value,
    pub board: serde_json::Value,
    pub keys: serde_json::Value,
    /// kaito-agents' workflow API: its keys (no secrets) and `{active, port}`.
    pub api_keys: serde_json::Value,
    pub api: serde_json::Value,
    /// AI plan limits relayed by kaito-core (empty until kaito-agents publishes).
    pub limits: Vec<crate::limits::AiLimit>,
    /// Claude Code and Codex sessions; None = no list yet, so the first one raises nothing.
    pub ai_sessions: Option<Vec<crate::sessions::Session>>,
    /// A sound to play, drained by the host.
    pub sound_out: Option<Sound>,
    /// Music/volume/battery come from Windows (signals) instead of the sample.
    pub media_live: bool,
    /// `Signal::NoMedia` came.
    pub media_off: bool,
    battery_live: bool,
    pub np: Option<NowPlaying>,
    /// Live media sessions for the menu's Media chips (empty = sample or none).
    pub sessions: Vec<MediaSession>,
    /// The drop zone under a dragged file.
    pub hot: Option<Zone>,
    cover: Option<skia_safe::Image>,
    /// Media and volume commands for the signals thread; the host sends and clears them.
    pub media_out: Vec<MediaCmd>,
    /// None = not asked yet. Nothing is looked up unless Some(true).
    pub lyrics_pref: Option<bool>,
    /// Lookups for the lyrics worker, and a changed preference to save; the host drains both.
    pub lyrics_out: Vec<Query>,
    pub pref_out: Option<bool>,
    lyrics: Option<(String, Lyrics)>,
    lyrics_asked: String,
    lyrics_view: bool,
    sent_until: u64,
    /// kaito-core meetings (None = sample card); a meeting dismissed with Join; any calendar failing to refresh.
    cal: Option<Vec<CalEvent>>,
    /// Calendar tab: the month shown (None = this month), the day picked (None = today), Week instead of Day.
    cal_view: Option<(i64, i64)>,
    cal_sel: Option<i64>,
    cal_week_on: bool,
    meet_skip: Option<String>,
    pub cal_err: bool,
    /// Chats with a run in kaito-agents (chat ids), and when the user last tried to switch AI off over them.
    runs: Vec<String>,
    ai_off_ask: Option<u64>,
    fade: [f32; 3],
    hits: RefCell<Vec<(RectF, Hit)>>,
}

impl Island {
    pub fn sample() -> Self {
        Island {
            s: State::sample(), camera: None, tab: Tab::Today, ai: true, ask: TextInput::new(ASK_MAX), add: TextInput::new(500), add_open: false,
            focus: None, clock: String::new(), live: None, core_out: Vec::new(), chat_out: None, thread: Thread::default(), open: false, unread: false, git: Default::default(), git_new: false, ai_agents: serde_json::Value::Null, projects: serde_json::Value::Null, team: serde_json::Value::Null, skills: serde_json::Value::Null, board: serde_json::Value::Null, keys: serde_json::Value::Null, api_keys: serde_json::Value::Null, api: serde_json::Value::Null, limits: Vec::new(), ai_sessions: None, sound_out: None, media_live: false, media_off: false, battery_live: false, np: None, sessions: Vec::new(), hot: None, cover: None, media_out: Vec::new(), lyrics_pref: None, lyrics_out: Vec::new(), pref_out: None, lyrics: None, lyrics_asked: String::new(), lyrics_view: false, sent_until: 0, cal: None, cal_view: None, cal_sel: None, cal_week_on: false, meet_skip: None, cal_err: false, runs: Vec::new(), ai_off_ask: None, fade: [0.0; 3], hits: RefCell::new(Vec::new()),
        }
    }

    pub fn ai(&self) -> bool { self.ai }

    /// applyAI()
    pub fn set_ai(&mut self, on: bool) {
        self.ai = on;
        if !on {
            // kaito-agents denies what was pending and stops its runs when AI goes off
            self.s.apps.retain(|a| a.id.is_none());
            for a in &mut self.s.agents { a.busy = false; }
            self.runs.clear();
            self.ai_sessions = None;
            self.ai_off_ask = None;
            self.thread = Thread::default();
            self.unread = false;
        }
        if !on && matches!(self.tab, Tab::Agents | Tab::Chat) { self.tab = Tab::Today; }
    }

    pub fn tabs(&self) -> Vec<Tab> {
        let mut v = if self.agents() { vec![Tab::Today, Tab::Chat, Tab::Agents, Tab::Music] } else { vec![Tab::Today, Tab::Music] };
        if self.cal.is_some() { v.insert(1, Tab::Calendar); }
        if self.git.repo.is_some() { v.insert(v.len() - 1, Tab::Github); }
        v
    }

    pub fn ask_placeholder(&self) -> &'static str {
        if !self.agents() { PLACE_QUICK } else if self.thread.running { "Kaito is working…" } else { PLACE_AI }
    }

    /// Agents exist only once the AI layer runs them; until then Tell Kaito is Quick add.
    fn agents(&self) -> bool { self.ai && crate::AGENTS_READY }

    fn warn(&self) -> bool { !self.s.apps.is_empty() }

    /// The island opened: something waiting for you, or an answer you have not seen, is on the Chat tab.
    pub fn on_open(&mut self) {
        self.open = true;
        if self.agents() && (self.warn() || self.unread) { self.show_chat(); }
        else if self.git_new { self.tab = Tab::Github; }
        if self.tab == Tab::Github { self.git_new = false; }
    }

    pub fn on_close(&mut self) {
        self.open = false;
        self.focus = None;
        self.add_open = false;
    }

    /// Ctrl+Alt+K: the box is ready, with the chat above it.
    pub fn tell(&mut self) {
        self.focus = Some(InputId::Ask);
        if self.agents() { self.show_chat(); }
    }

    fn show_chat(&mut self) { self.tab = Tab::Chat; self.unread = false; }

    fn chat_on_screen(&self) -> bool { self.open && self.tab == Tab::Chat }

    /// A reply to a chat.* request (the host matches them by id).
    pub fn chat_reply(&mut self, kind: &str, ok: bool, body: &serde_json::Value) {
        if let Some(t) = self.thread.reply(kind, ok, body) { if self.ask.is_empty() { self.ask.insert(&t); } }
    }

    /// A chat.* event from kaito-agents.
    pub fn chat_event(&mut self, name: &str, d: &serde_json::Value) {
        // a chat used in the window becomes the notch's chat, unless you are typing to the one shown
        if self.thread.event(name, d) && self.ask.is_empty() { self.core_out.push(("chat.latest".into(), serde_json::json!({}))); }
    }

    /// top(): the one line the pill shows, in the artifact's priority order.
    pub fn top_line(&self, _now: u64) -> TopLine {
        let s = &self.s;
        let line = |kind, text: String| TopLine { kind, text, act: None, music: false };
        if s.game == Some(GameMode::Stats) {
            if cfg!(target_os = "macos") { return line(TopKind::Stats, format!("CPU {:>2}% · RAM {:.1} GB", s.stats.0, s.stats.2)); }
            return line(TopKind::Stats, format!("CPU {:>2}% · GPU {:>2}% · RAM {:.1} GB", s.stats.0, s.stats.1, s.stats.2));
        }
        if let Some(t) = s.toast.as_ref().filter(|t| t.kind == TopKind::Vol) { return line(TopKind::Vol, t.text.clone()); }
        if let Some(a) = s.apps.first() { return line(TopKind::None, format!("{} needs you", a.who)); }
        if let Some(m) = &s.meet {
            let left = mmss(m.left_s);
            let left = left.strip_prefix('0').unwrap_or(&left);
            let text = if m.left_s > 0 { format!("{} in {}", m.title, left) } else { format!("{} now", m.title) };
            let act = (m.join.is_some() || m.id.is_none()).then(|| "Join".to_string()); // the sample meeting always offers Join
            return TopLine { kind: TopKind::Meet, text, act, music: false };
        }
        if let Some(t) = &s.toast { return TopLine { kind: t.kind, text: t.text.clone(), act: t.act.clone(), music: false }; }
        if s.pomo.run {
            let mode = if s.pomo.focus { "Focus" } else { "Break" };
            return line(if s.pomo.focus { TopKind::Focus } else { TopKind::None }, format!("{mode} {}", mmss(s.pomo.left as i64)));
        }
        if s.mus.play {
            let text = self.lyric_shown().unwrap_or_else(|| s.tracks[s.mus.i].t.clone());
            return TopLine { kind: TopKind::None, text, act: None, music: true };
        }
        match s.agents.iter().filter(|a| a.busy).count() {
            0 if self.thread.running => line(TopKind::None, "Kaito is thinking…".into()),
            0 => line(TopKind::None, self.clock.clone()),
            1 if self.live == Some(true) => {
                let a = s.agents.iter().find(|a| a.busy).unwrap();
                line(TopKind::None, format!("{}: {}", a.n, a.t))
            }
            n => line(TopKind::None, format!("{n} agents working")),
        }
    }

    /// The head items in pill mode with their widths (shared by measure and paint).
    fn pill_items(&self) -> Vec<(Item, f32)> {
        let t = self.top_line(0);
        let stats = t.kind == TopKind::Stats;
        let mut v = Vec::new();
        if !stats { v.push((Item::Eyes, 15.0)); }
        if t.music && !stats { v.push((Item::Eq, 10.0)); }
        if !matches!(t.kind, TopKind::None | TopKind::Stats) { v.push((Item::Ico, if t.kind == TopKind::Chg || self.camera.is_some() && t.kind == TopKind::Low { 24.0 } else { 14.0 })); }
        let f = font(W::Regular, 12.5);
        // With synced lyrics the width is fixed per song, so the pill does not resize on every line.
        let tw = if t.music && self.synced().is_some() { width(&self.s.tracks[self.s.mus.i].t, &f).max(320.0) } else { width(&t.text, &f) };
        v.push((Item::Text, tw.ceil()));
        if t.kind == TopKind::Vol { v.push((Item::VBar, 70.0)); }
        let n = self.s.mic as u8 + self.s.cam as u8;
        if n > 0 { v.push((Item::SDots, 6.0 * n as f32 + 4.0 * (n as f32 - 1.0))); }
        if let Some(a) = &t.act { v.push((Item::Pact, width(a, &font(W::Semibold, 11.0)).ceil() + 20.0)); }
        if self.warn() && !stats { v.push((Item::Ind, (width(&self.s.apps.len().to_string(), &font(W::Bold, 10.5)) + 10.0).max(18.0))); }
        v
    }

    /// measure(): (pill width, open height) for this edge. Pill width is capped at the open width.
    pub fn measure(&self, edge: Edge) -> (f32, f32) {
        let shelf = if self.s.shelf.is_empty() { 0.0 } else { SHELF_ROW };
        let open_h = self.head() + self.pane_h(edge.is_side()) + FOOT + shelf;
        if let Some((cw, _)) = self.camera { return (self.row_w().max(cw + 2.0 * self.wing()).min(self.wide()), open_h); }
        let items = self.pill_items();
        let w = 22.0 + items.iter().map(|i| i.1).sum::<f32>() + 10.0 * (items.len().saturating_sub(1)) as f32;
        (w.min(OPEN_WIDE), open_h)
    }

    /// Height of the row with the tabs: as tall as the camera when there is one.
    fn head(&self) -> f32 { self.camera.map_or(HEAD, |(_, h)| HEAD.max(h)) }

    /// Nothing to tell but the time.
    pub fn idle(&self) -> bool {
        let t = self.top_line(0);
        t.kind == TopKind::None && t.text == self.clock && !self.s.mic && !self.s.cam
    }

    /// Items beside the camera (left: eyes and sign; right: dots and count) and in the row under it.
    fn beside(i: Item) -> bool { !matches!(i, Item::Text | Item::VBar | Item::Pact) }

    /// Width of each wing: 40, or what the fuller side needs (padding 8, gap 6).
    fn wing(&self) -> f32 {
        let side = |left: bool| {
            let w: Vec<f32> = self.pill_items().iter().filter(|(i, _)| Self::beside(*i) && matches!(i, Item::Eyes | Item::Eq | Item::Ico) == left).map(|i| i.1).collect();
            16.0 + w.iter().sum::<f32>() + 6.0 * w.len().saturating_sub(1) as f32
        };
        WING.max(side(true)).max(side(false))
    }

    /// Width of the row under the camera (padding 14, gap 10).
    fn row_w(&self) -> f32 {
        let w: Vec<f32> = self.pill_items().iter().filter(|(i, _)| !Self::beside(*i)).map(|i| i.1).collect();
        28.0 + w.iter().sum::<f32>() + 10.0 * w.len().saturating_sub(1) as f32
    }

    /// Width of the open island on the top and bottom edges: 560, or more when the tabs need it beside the camera.
    pub fn wide(&self) -> f32 {
        let Some((cw, _)) = self.camera else { return OPEN_WIDE };
        let (_, l, r) = self.split_tabs();
        OPEN_WIDE.max(cw + 2.0 * l.max(r))
    }

    fn tab_w(&self, t: Tab, f: &skia_safe::Font) -> f32 { width(tab_label(t, false), f) + 16.0 + if t == Tab::Chat && self.warn() { 19.0 } else { 0.0 } }

    /// How many tabs go left of the camera, and the width each side needs with eyes left and gear right.
    // ponytail: the island widens until both fit; a second row is needed only on a screen under ~700 pt, and no notched Mac has one
    fn split_tabs(&self) -> (usize, f32, f32) {
        let f = font(W::Semibold, 11.0);
        let w: Vec<f32> = self.tabs().iter().map(|t| self.tab_w(*t, &f) + 2.0).collect();
        (0..=w.len()).map(|n| (n, 11.0 + 15.0 + 8.0 + w[..n].iter().sum::<f32>() + 6.0, 6.0 + w[n..].iter().sum::<f32>() + 29.0 + 11.0))
            .min_by(|a, b| a.1.max(a.2).total_cmp(&b.1.max(b.2))).unwrap()
    }

    fn pane_h(&self, side: bool) -> f32 {
        (if side { self.side_pane_h() } else {
            match self.tab { Tab::Calendar => CAL_PANE, Tab::Chat => self.chat_h(self.wide(), CHAT_PANE), Tab::Github => GIT_PANE, _ => PANE }
        }) + if self.lyrics_asking() { LYR_ASK } else { 0.0 }
    }

    /// The Music tab asks once, while a real song is there.
    fn lyrics_asking(&self) -> bool { self.tab == Tab::Music && self.lyrics_pref.is_none() && self.np.is_some() }

    /// Synced lines for the song now playing.
    fn synced(&self) -> Option<&[(u64, String)]> {
        let np = self.np.as_ref()?;
        let (key, l) = self.lyrics.as_ref()?;
        (*key == Query::of(np).key() && !l.synced.is_empty()).then_some(l.synced.as_slice())
    }

    fn lyric_pos(&self) -> u64 { self.np.as_ref().map_or(0, |np| np.position_now(Instant::now())) }

    /// The lyric line for the pill; None = show the track title.
    /// The playing song's key while it has synced lyrics (the notch keeps the pill up for them).
    pub fn lyric_song(&self) -> Option<String> {
        (self.s.mus.play && self.synced().is_some()).then(|| Query::of(self.np.as_ref()?).key().into()).flatten()
    }

    fn lyric_shown(&self) -> Option<String> { lyrics::shown_at(self.synced()?, self.lyric_pos()) }

    /// Ms until the next lyric line while a song with synced lyrics plays (host sets a one-shot timer).
    pub fn next_lyric_in(&self) -> Option<u64> {
        if !self.np.as_ref()?.playing { return None; }
        let pos = self.lyric_pos();
        lyrics::next_change_ms(self.synced()?, pos).map(|t| t - pos)
    }

    fn side_pane_h(&self) -> f32 {
        match self.tab {
            Tab::Today => 42.0 + 6.0 + 66.0 + 6.0 + 94.0,
            Tab::Calendar => CAL_PANE + 6.0 + CAL_LIST_SIDE,
            Tab::Agents => 94.0 + 6.0 + 94.0,
            Tab::Music => 8.0 + 74.5 + 10.0 + 74.8 + 8.0,
            Tab::Chat => self.chat_h(OPEN_SIDE, CHAT_SIDE),
            Tab::Github => GIT_PANE,
        }
    }

    /// Task titles as drawn on the Today card (undone first, three at most).
    pub fn visible_task_titles(&self) -> Vec<String> {
        let mut v: Vec<_> = self.s.tasks.iter().enumerate().collect();
        v.sort_by_key(|(_, t)| t.d);
        v.into_iter().take(3).map(|(_, t)| t.t.clone()).collect()
    }

    /// Fade content in over 0.22 s once the shape is big enough. Returns true while a fade runs.
    pub fn animate(&mut self, show: Show, dt: f32, reduced: bool) -> bool {
        let want = [show.pill, show.open, show.bump];
        let mut moving = false;
        for (f, w) in self.fade.iter_mut().zip(want) {
            let t = if w { 1.0 } else { 0.0 };
            *f = if reduced { t } else if t > *f { (*f + dt / 0.22).min(t) } else { (*f - dt / 0.22).max(t) };
            moving |= *f != t;
        }
        moving
    }

    /// Drop expired toasts; tick the clocks once a second. True when it raised a toast that should wake the pill.
    pub fn second(&mut self, now: u64) -> bool {
        if matches!(&self.s.toast, Some(t) if now >= t.until) { self.s.toast = None; }
        if self.media_live {
            if let Some(np) = &self.np { self.s.mus.pos = (np.position_now(Instant::now()) / 1000) as u32; }
        }
        let s = &mut self.s;
        if s.mus.play && !self.media_live {
            s.mus.pos += 1;
            if s.mus.pos >= s.tracks[s.mus.i].len { s.mus.i = (s.mus.i + 1) % s.tracks.len(); s.mus.pos = 0; }
        }
        if self.cal.is_none() { if let Some(m) = &mut s.meet { m.left_s -= 1; if m.left_s <= 0 { s.meet = None; } } }
        if s.pomo.run {
            s.pomo.left = s.pomo.left.saturating_sub(1);
            if s.pomo.left == 0 {
                // said while it is a break: focus time is silent and holds messages back
                let over = s.pomo.focus;
                s.pomo.focus = false;
                let text = match (over, std::mem::take(&mut s.held).len()) {
                    (false, _) => "Break is over: back to focus".into(),
                    (true, 0) => "Focus is over: take a break".into(),
                    (true, n) => format!("Focus is over · {n} update{} waited", if n > 1 { "s" } else { "" }),
                };
                self.chime(Sound::Done);
                let woke = self.toast(TopKind::Done, &text, 6000, None, now);
                let p = &mut self.s.pomo;
                p.focus = !over;
                p.len = if p.focus { 25 * 60 } else { 5 * 60 };
                p.left = p.len;
                return woke;
            }
        }
        false
    }

    /// Shows a toast; false when focus mode held it back (then nothing should wake).
    pub fn toast(&mut self, kind: TopKind, text: &str, ms: u64, act: Option<&str>, now: u64) -> bool {
        let focus_hold = self.s.pomo.run && self.s.pomo.focus && matches!(kind, TopKind::Dl | TopKind::Done | TopKind::Chg);
        if focus_hold { self.s.held.push(text.to_string()); return false; }
        self.s.toast = Some(Toast { kind, text: text.into(), act: act.map(Into::into), until: now + ms });
        true
    }

    fn release_held(&mut self, now: u64) {
        let n = self.s.held.len();
        if n == 0 { return; }
        self.s.held.clear();
        self.toast(TopKind::Done, &format!("{n} update{} while you focused", if n > 1 { "s" } else { "" }), 3500, None, now);
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.borrow().iter().rev().find(|(r, _)| kit::contains(*r, x, y)).map(|(_, h)| *h)
    }

    /// The artifact's click handlers.
    pub fn click(&mut self, h: Hit, x: f32, now: u64) -> Action {
        let s = &mut self.s;
        match h {
            Hit::Tab(Tab::Chat) => { self.show_chat(); self.focus = Some(InputId::Ask); Action::Focus(InputId::Ask) }
            Hit::Tab(t) => { self.tab = t; if t == Tab::Github { self.git_new = false; } Action::Relayout }
            Hit::GitRepo => self.git.repo.as_ref().map_or(Action::None, |r| Action::OpenUrl(format!("https://github.com/{r}"))),
            Hit::GitRelease => self.git_url(&["latest", "url"]),
            Hit::GitItem(i) => self.git_url(&["items", &i.to_string(), "url"]),
            Hit::Thread => { self.focus = Some(InputId::Ask); Action::Focus(InputId::Ask) }
            Hit::NewChat => { self.thread.start_new(); self.focus = Some(InputId::Ask); Action::Focus(InputId::Ask) }
            Hit::FullChat => { self.chat_out = Some(ChatOpen { chat: self.thread.chat.clone().filter(|_| !self.thread.fresh), ..Default::default() }); Action::Relayout }
            Hit::Gear => Action::OpenMenu,
            Hit::CalPrev | Hit::CalNext => {
                let (y, m) = self.cal_month();
                self.cal_view = Some(cal::shift_month(y, m, if h == Hit::CalNext { 1 } else { -1 }));
                self.request_calendar(cal::wall_ms());
                Action::Relayout
            }
            Hit::CalDay(d) => {
                self.cal_sel = Some(d);
                let (y, m, _) = cal::ymd(d);
                self.cal_view = Some((y, m));
                self.request_calendar(cal::wall_ms());
                Action::Relayout
            }
            Hit::CalToday => { (self.cal_sel, self.cal_view) = (None, None); self.request_calendar(cal::wall_ms()); Action::Relayout }
            Hit::CalView => { self.cal_week_on = !self.cal_week_on; Action::Relayout }
            Hit::CalAdd => Action::OpenMenuPage("calendar"),
            Hit::NewEvent => { (self.cal_sel, self.cal_view) = (None, None); Action::OpenMenuPage("calendar") }
            Hit::CalJoin(i) => match self.cal.as_ref().and_then(|e| e.get(i)).and_then(|e| e.join.clone()) {
                Some(u) => Action::OpenUrl(u),
                None => Action::None,
            },
            Hit::Pact => {
                if self.top_line(now).act.as_deref() == Some("Join") {
                    let m = self.s.meet.take();
                    self.meet_skip = m.as_ref().and_then(|m| m.id.clone());
                    let url = m.and_then(|m| m.join);
                    return url.map(Action::OpenUrl).unwrap_or(Action::Relayout);
                }
                let open = self.s.toast.take().and_then(|t| t.act).as_deref() == Some("Open");
                if open { Action::OpenMenuPage("sessions") } else { Action::Relayout }
            }
            Hit::PPlay => { s.pomo.run = !s.pomo.run; if !s.pomo.run { self.release_held(now); } Action::Relayout }
            Hit::PReset => { s.pomo.run = false; s.pomo.left = s.pomo.len; self.release_held(now); Action::Relayout }
            Hit::TAdd => { self.add_open = !self.add_open; if self.add_open { self.focus = Some(InputId::AddTask); Action::Focus(InputId::AddTask) } else { Action::None } }
            Hit::Task(i) => {
                if self.live == Some(false) { return Action::None; }
                if let Some(t) = s.tasks.get_mut(i) {
                    t.d = !t.d;
                    t.doing = false;
                    if let Some(id) = t.id { self.core_out.push(("tasks.move".into(), serde_json::json!({"id": id, "column": if t.d { "done" } else { "todo" }}))); }
                }
                Action::None
            }
            Hit::Join => match self.cal.as_deref().and_then(|ev| cal::next_card(ev, cal::wall_ms(), cal::local_ms)).and_then(|c| c.join) {
                Some(u) => Action::OpenUrl(u),
                None => Action::None,
            },
            Hit::LyricsYes | Hit::LyricsNo => {
                let on = matches!(h, Hit::LyricsYes);
                self.lyrics_pref = Some(on);
                self.pref_out = Some(on);
                self.lyrics_asked.clear();
                if let Some(np) = self.np.clone() { self.ask_lyrics(&np); }
                Action::Relayout
            }
            Hit::LyricsView => { self.lyrics_view = !self.lyrics_view; Action::None }
            Hit::MPrev if self.media_live => { self.media_out.push(MediaCmd::Previous); Action::None }
            Hit::MPlay if self.media_live => { self.media_out.push(MediaCmd::PlayPause); Action::None }
            Hit::MNext if self.media_live => { self.media_out.push(MediaCmd::Next); Action::None }
            Hit::MPrev => { s.mus.i = (s.mus.i + s.tracks.len() - 1) % s.tracks.len(); s.mus.pos = 0; Action::Relayout }
            Hit::MPlay => { s.mus.play = !s.mus.play; Action::Relayout }
            Hit::MNext => { s.mus.i = (s.mus.i + 1) % s.tracks.len(); s.mus.pos = 0; Action::Relayout }
            // ponytail: live output switching needs the undocumented IPolicyConfig; the button only shows the default for now
            Hit::Dev => { if !self.media_live { s.dev = (s.dev + 1) % s.devs.len(); } Action::None }
            Hit::Vol(r) => {
                s.vol = (((x - r.x) / r.w).clamp(0.0, 1.0) * 100.0).round() as u8;
                if self.media_live { self.media_out.push(MediaCmd::SetVolume(self.s.vol)); }
                Action::None
            }
            Hit::Allow | Hit::Deny => {
                if let Some(a) = s.apps.first() { let id = a.id.clone().unwrap_or_default(); self.answer(&id, h == Hit::Allow); }
                Action::Relayout
            }
            Hit::Input(id) => { self.focus = Some(id); Action::Focus(id) }
            Hit::Send => {
                if !self.thread.running { self.submit(InputId::Ask, now); }
                else if let Some(r) = self.thread.stop() { self.core_out.push(r); }
                self.focus = Some(InputId::Ask); // keep typing
                Action::Focus(InputId::Ask)
            }
            Hit::Give(_) if !self.ai => { self.toast(TopKind::Low, "Turn on AI agents to give files to Kaito", 3000, None, now); Action::Relayout }
            Hit::Give(i) => {
                if i >= s.shelf.len() { return Action::Relayout; }
                let f = s.shelf[i].clone();
                if self.give(&[f], now) == 1 { self.s.shelf.remove(i); }
                Action::Focus(InputId::Ask)
            }
            Hit::Unpark(i) => { if i < s.shelf.len() { s.shelf.remove(i); } Action::Relayout }
            Hit::Zone(_) => Action::None,
        }
    }

    /// Enter in a field (artifact askF / addt submit).
    pub fn submit(&mut self, id: InputId, now: u64) {
        match id {
            InputId::AddTask => {
                if self.live == Some(false) { return; } // keep the text until the core is back
                let v = self.add.take();
                if !v.is_empty() { self.add_task(v); }
                self.add_open = false;
                self.focus = None;
            }
            InputId::Ask => {
                // offline, or an answer is still being written: keep the text
                if self.live == Some(false) || self.agents() && self.thread.running { return; }
                let v = self.ask.take();
                if v.is_empty() { return; }
                if self.agents() && self.live == Some(true) {
                    let r = self.thread.send(v);
                    self.core_out.push(r);
                    self.show_chat();
                    return;
                } else if self.agents() {
                    if let Some(a) = self.s.agents.first_mut() { a.t = format!("on it: {}", v.chars().take(26).collect::<String>()); a.busy = true; }
                } else {
                    self.add_task(v);
                }
                self.sent_until = now + 2200;
            }
        }
    }

    /// A live Windows signal replaces the sample state. True when it raised a toast that should wake the pill.
    pub fn apply_signal(&mut self, sig: Signal, now: u64) -> bool {
        match sig {
            Signal::Media(np) => {
                self.media_live = true;
                match np {
                    Some(np) => {
                        if self.np.as_ref().map(|o| &o.cover) != Some(&np.cover) {
                            self.cover = np.cover.as_deref().and_then(|b| skia_safe::Image::from_encoded(skia_safe::Data::new_copy(b)));
                        }
                        self.s.tracks = vec![Track { t: np.title.clone(), a: np.artist.clone(), len: (np.duration_ms / 1000) as u32, app: np.app_name.clone() }];
                        self.s.mus = Music { i: 0, pos: (np.position_now(Instant::now()) / 1000) as u32, play: np.playing };
                        self.ask_lyrics(&np);
                        self.np = Some(np);
                    }
                    None => { self.np = None; self.cover = None; self.s.mus.play = false; }
                }
                false
            }
            Signal::Volume { level, muted, user_change } => {
                self.media_live = true;
                self.s.vol = level;
                user_change && self.toast(TopKind::Vol, &if muted { "Muted".to_string() } else { format!("{level}%") }, 1800, None, now)
            }
            Signal::NoMedia => { self.media_off = true; false }
            Signal::Sessions(s) => { self.sessions = s; false }
            Signal::Outputs(outs) => {
                if outs.is_empty() { return false; }
                self.s.dev = outs.iter().position(|o| o.default).unwrap_or(0);
                self.s.devs = outs.into_iter().map(|o| o.name).collect();
                false
            }
            Signal::Lyrics(key, l) => {
                if self.np.as_ref().is_some_and(|np| Query::of(np).key() == key) { self.lyrics = l.map(|l| (key, l)); }
                false
            }
            Signal::Github(u) => {
                let line = u.repo.as_deref().and_then(|r| crate::github::headline(r, &u.news));
                self.git = u;
                if self.git.repo.is_none() { self.git_new = false; if self.tab == Tab::Github { self.tab = Tab::Today; } }
                let Some(line) = line else { return false };
                if self.open && self.tab == Tab::Github { return false; } // you are looking at it
                self.git_new = true;
                self.toast(TopKind::Done, &line, 6000, None, now)
            }
            Signal::Battery(None) => { self.s.bat = None; self.battery_live = true; false }
            Signal::Battery(Some(p)) => {
                let prev = if self.battery_live { self.s.bat } else { None };
                self.battery_live = true;
                self.s.bat = Some(Battery { pct: p.percent, chg: p.on_ac });
                let Some(prev) = prev else { return false };
                let low = |pct: u8, chg: bool| pct < 20 && !chg;
                if p.on_ac && !prev.chg {
                    self.toast(TopKind::Chg, &format!("Charging · {}%", p.percent), 2500, None, now)
                } else if low(p.percent, p.on_ac) && !low(prev.pct, prev.chg) {
                    self.toast(TopKind::Low, &format!("Battery low · {}%", p.percent), 4000, None, now)
                } else { false }
            }
        }
    }

    /// Queue one lookup per song, only when lyrics are on.
    fn ask_lyrics(&mut self, np: &NowPlaying) {
        let q = Query::of(np);
        let key = q.key();
        if self.lyrics_pref != Some(true) || key == self.lyrics_asked { return; }
        self.lyrics_asked = key;
        self.lyrics = None;
        self.lyrics_out.push(q);
    }

    /// Live: ask kaito-core (the list refreshes on tasks.changed). Sample: add locally.
    pub fn add_task(&mut self, title: String) {
        if self.live == Some(true) { self.core_out.push(("tasks.add".into(), serde_json::json!({"title": title}))); }
        else { self.s.tasks.insert(0, super::sample::Task { t: title, ..Default::default() }); }
    }

    /// A tasks.list reply: the core's items replace the sample tasks ("doing" counts as open).
    pub fn set_tasks_from_core(&mut self, items: &serde_json::Value) {
        self.live = Some(true);
        self.s.tasks = items.as_array().into_iter().flatten().filter_map(|t| Some(super::sample::Task {
            t: t.get("title")?.as_str()?.to_string(),
            d: t.get("column")?.as_str()? == "done",
            doing: t.get("column")?.as_str()? == "doing",
            id: t.get("id")?.as_i64(),
            tag: t.get("tag").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            due: t.get("due").and_then(|v| v.as_str()).map(str::to_string),
        })).collect();
    }

    /// The menu moved a card (by its index in `s.tasks`). Live: ask kaito-core; sample: move it here.
    pub fn move_task(&mut self, idx: usize, column: &str) {
        if self.live == Some(false) || !matches!(column, "todo" | "doing" | "done") { return; }
        let Some(t) = self.s.tasks.get_mut(idx) else { return };
        match t.id {
            Some(id) if self.live == Some(true) => self.core_out.push(("tasks.move".into(), serde_json::json!({"id": id, "column": column}))),
            _ => { t.d = column == "done"; t.doing = column == "doing"; }
        }
    }

    /// The menu's AI switch: live asks kaito-core (the island follows settings.changed); sample flips it here.
    /// Ask kaito-agents to read one source again (Reconnect) or all of them (None: the page opened; agents skip fresh ones).
    pub fn refresh_limits(&mut self, id: Option<&str>) {
        if self.live == Some(true) { self.core_out.push(("ai.limits.refresh".into(), serde_json::json!({ "id": id }))); }
    }

    /// The AI switch. Switching off while chats run first asks (a toast); a second switch-off within 10 s stops them.
    pub fn request_ai_at(&mut self, on: bool, now: u64) {
        if !on && self.live == Some(true) && !self.runs.is_empty() && !self.ai_off_ask.is_some_and(|t| now.saturating_sub(t) < 10_000) {
            self.ai_off_ask = Some(now);
            let n = self.runs.len();
            // ponytail: a toast instead of a dialog; the menu switch springs back on its next refresh
            self.toast(TopKind::Low, &format!("Stop {n} running chat{}? Switch AI off again", if n > 1 { "s" } else { "" }), 10_000, None, now);
            return;
        }
        self.ai_off_ask = None;
        if self.live == Some(true) { self.core_out.push(("settings.setAi".into(), serde_json::json!({"on": on}))); } else { self.set_ai(on); }
    }

    pub fn running_chats(&self) -> usize { self.runs.len() }

    /// approval.request from kaito-agents. True: wake the notch.
    pub fn apply_approval(&mut self, r: &serde_json::Value) -> bool {
        let Some(id) = r["id"].as_str() else { return false };
        if self.s.apps.iter().any(|a| a.id.as_deref() == Some(id)) { return false; }
        let str_of = |k: &str| r[k].as_str().unwrap_or_default().to_string();
        self.s.apps.push(App { who: str_of("agent"), cmd: str_of("detail"), id: Some(id.into()), cls: str_of("cls") });
        self.chime(Sound::Ask);
        true
    }

    /// Allow or deny one waiting request, by id: the queue may have moved since the menu drew it. "" = the first sample request.
    pub fn answer(&mut self, id: &str, allow: bool) {
        let Some(i) = self.s.apps.iter().position(|a| a.id.as_deref().unwrap_or_default() == id) else { return };
        if self.s.apps.remove(i).id.is_some() { self.core_out.push(("approval.answer".into(), serde_json::json!({ "id": id, "allow": allow }))); }
        else if let Some(a) = self.s.agents.get_mut(1) { a.t = if allow { "running tests" } else { "replanning" }.into(); }
    }

    /// approval.cleared: answered here, in the chat window, or denied by a cancel.
    pub fn clear_approval(&mut self, id: &str) {
        self.s.apps.retain(|a| a.id.as_deref() != Some(id));
    }

    /// An approval.list reply (on connect): the live queue becomes exactly that list.
    pub fn set_approvals(&mut self, list: &serde_json::Value) {
        self.s.apps.retain(|a| a.id.is_none());
        for r in list.as_array().into_iter().flatten() { self.apply_approval(r); }
    }

    /// chat.step: the agent's row (Agents tab, menu jobs, pill) follows its step.
    pub fn apply_step(&mut self, st: &serde_json::Value) {
        let (Some(name), Some(status)) = (st["agent"].as_str(), st["status"].as_str()) else { return };
        if let Some(chat) = st["chatId"].as_str() { if !self.runs.iter().any(|c| c == chat) { self.runs.push(chat.into()); } }
        let i = match self.s.agents.iter().position(|a| a.n == name) {
            Some(i) => i,
            None => {
                const COLORS: [u32; 5] = [0xc9a6ff, 0x3ee08f, 0x6fb5ff, 0xffb020, 0xff7ab8];
                let c = COLORS[name.bytes().map(u32::from).sum::<u32>() as usize % COLORS.len()];
                self.s.agents.push(Agent { n: name.into(), c, t: String::new(), m: String::new(), busy: false });
                self.s.agents.len() - 1
            }
        };
        let a = &mut self.s.agents[i];
        if let Some(m) = st["model"].as_str() { a.m = m.into(); }
        let short = |s: &str| s.lines().next().unwrap_or_default().chars().take(40).collect::<String>();
        match status {
            "running" => {
                a.busy = true;
                if let Some(t) = st["task"].as_str() { a.t = short(t); } else if let Some(t) = st["tool"].as_str() { a.t = format!("using {t}"); }
            }
            other => {
                a.busy = false;
                a.t = match (other, st["files"].as_array().map_or(0, Vec::len)) {
                    ("done", 0) => "says done".into(),
                    ("done", n) => format!("says done · {n} changed file{} in the project", if n == 1 { "" } else { "s" }),
                    ("failed", _) => "failed".into(),
                    _ => "stopped".into(),
                };
            }
        }
    }

    /// Silent in focus time and over a full-screen app.
    fn chime(&mut self, s: Sound) {
        if !(self.s.pomo.run && self.s.pomo.focus) && self.s.game.is_none() { self.sound_out = Some(s); }
    }

    /// The sessions list. True when it raised a toast that should wake the pill.
    pub fn apply_sessions(&mut self, v: &serde_json::Value, now: u64) -> bool {
        if !self.ai { return false; }
        let new = crate::sessions::parse(v);
        let old = self.ai_sessions.replace(new.clone());
        let (ask, done) = crate::sessions::changes(old.as_deref().unwrap_or(&new), &new);
        let (kind, sound, text) = match (&ask[..], &done[..]) {
            ([s], _) if s.state == "quiet" => (TopKind::None, Sound::Ask, format!("{} has gone quiet", s.name)),
            ([s], _) => (TopKind::None, Sound::Ask, format!("{} needs you", s.name)),
            ([_, ..], _) => (TopKind::None, Sound::Ask, format!("{} sessions need you", ask.len())),
            ([], [s]) => (TopKind::Done, Sound::Done, format!("{} says it is done", s.name)),
            ([], [_, ..]) => (TopKind::Done, Sound::Done, format!("{} sessions say they are done", done.len())),
            _ => return false,
        };
        self.chime(sound);
        self.toast(kind, &text, 6000, Some("Open"), now)
    }

    /// chat.done. True when it raised a toast that should wake the pill (your own Stop shows nothing).
    pub fn apply_done(&mut self, d: &serde_json::Value, now: u64) -> bool {
        if let Some(chat) = d["chatId"].as_str() { self.runs.retain(|c| c != chat); }
        let mine = d["chatId"].is_string() && d["chatId"].as_str() == self.thread.chat.as_deref();
        if mine && self.chat_on_screen() { return false; } // you are looking at it
        if d["ok"].as_bool() == Some(true) {
            self.chime(Sound::Done);
            let answer = if mine { self.unread = true; self.thread.headline() } else { None };
            let text = answer.map_or("Kaito finished".into(), |a| format!("Kaito: {a}"));
            return self.toast(TopKind::Done, &text, 5000, None, now);
        }
        let why = match d["error"].as_str().unwrap_or("error") {
            "cancelled" => return false,
            "needs_key" => "needs a key",
            "needs_signin" => "sign-in needed",
            "not_installed" => "tool not installed",
            "unreachable" => "can't reach the model",
            "folder_missing" => "project folder missing",
            "claude_error" => "Claude had an error",
            "codex_error" => "Codex had an error",
            _ => "something went wrong",
        };
        self.toast(TopKind::Low, &format!("Kaito stopped: {why}"), 4000, None, now)
    }

    /// A calendar.range reply. `wall` = Unix ms now.
    /// True when a countdown just appeared (the host wakes the notch).
    pub fn set_events(&mut self, events: &serde_json::Value, wall: i64) -> bool {
        self.cal = Some(cal::parse(events));
        self.refresh_meeting(wall)
    }

    /// The menu's Add event / Remove: only kaito-core keeps events. Times are local ms.
    pub fn add_event(&mut self, title: &str, start: i64, end: i64, all_day: bool, join: &str) -> Result<(), &'static str> {
        if self.live != Some(true) { return Err("Kaito core is not running, so events cannot be saved."); }
        let title = title.trim();
        if title.is_empty() { return Err("Give the event a title"); }
        if title.encode_utf16().count() > 500 { return Err("Make the title shorter: 500 characters at most"); } // kaito-core's limit
        let join = join.trim();
        if !join.is_empty() && !join.starts_with("https://") { return Err("The join link must start with https://"); }
        let iso = |t| cal::ms_iso(if all_day { t } else { cal::utc_ms(t) }); // an all-day event is a date, not a moment
        let mut d = serde_json::json!({"title": title, "start": iso(start), "end": iso(end), "allDay": all_day});
        if !join.is_empty() { d["joinUrl"] = join.into(); }
        self.core_out.push(("calendar.add".into(), d));
        Ok(())
    }

    /// Files dragged onto the island: show the zones. True = the host should open the island.
    pub fn drag_enter(&mut self) -> bool {
        if self.s.game.is_some() { return false; }
        self.s.dropping = true;
        self.hot = None;
        true
    }

    /// The zone under (x, y) in stage DIP, from the last paint; it lights up.
    pub fn drag_over(&mut self, x: f32, y: f32) -> Option<Zone> {
        self.hot = match self.hit(x, y) { Some(Hit::Zone(z)) => Some(z), _ => None };
        self.hot
    }

    pub fn drag_leave(&mut self) { self.s.dropping = false; self.hot = None; }

    /// Puts file paths into the chat box, ready for what to do with them. Returns how many fit.
    fn give(&mut self, paths: &[String], now: u64) -> usize {
        self.show_chat();
        self.focus = Some(InputId::Ask);
        self.ask.end();
        let mut n = 0;
        for p in paths {
            let t = format!("{}\"{p}\" ", if self.ask.is_empty() || self.ask.text().ends_with(' ') { "" } else { " " });
            if self.ask.text().chars().count() + t.chars().count() > ASK_MAX { break; }
            self.ask.insert(&t);
            n += 1;
        }
        if n < paths.len() { self.toast(TopKind::Low, &format!("Only {n} of {} files fit in one message", paths.len()), 4000, None, now); }
        n
    }

    /// Files dropped on a zone. Park keeps their paths (the files never move); Give puts them in the chat box,
    /// or with AI off says so and keeps nothing.
    pub fn drop_files(&mut self, zone: Zone, paths: Vec<std::path::PathBuf>, now: u64) {
        self.drag_leave();
        if paths.is_empty() { return; }
        match zone {
            Zone::Park => { self.s.shelf.extend(paths.iter().map(|p| p.display().to_string())); self.tab = Tab::Today; }
            Zone::Kaito if !self.ai => { self.toast(TopKind::Low, "Turn on AI agents to give files to Kaito", 3000, None, now); }
            Zone::Kaito => {
                self.give(&paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(), now);
            }
        }
    }

    /// The menu's output picker: sample only (live switching needs the undocumented IPolicyConfig).
    pub fn set_output(&mut self, idx: usize) {
        if !self.media_live && idx < self.s.devs.len() { self.s.dev = idx; }
    }

    pub fn remove_event(&mut self, id: &str) {
        if self.live == Some(true) && id.starts_with("local-") { self.core_out.push(("calendar.remove".into(), serde_json::json!({"id": id}))); }
    }

    /// The Calendar tab's month (year, month), its picked day (a local day number) and whether it shows the week.
    pub fn cal_month(&self) -> (i64, i64) {
        self.cal_view.unwrap_or_else(|| { let (y, m, _) = cal::ymd(Self::today()); (y, m) })
    }
    pub fn cal_day(&self) -> i64 { self.cal_sel.unwrap_or_else(Self::today) }
    pub fn cal_week(&self) -> bool { self.cal_week_on }
    fn today() -> i64 { cal::local_ms(cal::wall_ms()).div_euclid(DAY_MS) }

    /// The live calendar (None before the first calendar.range reply).
    pub fn events(&self) -> Option<&[CalEvent]> { self.cal.as_deref() }

    /// A calendar.accounts reply: any account that failed its last refresh.
    pub fn set_accounts(&mut self, accounts: &serde_json::Value) {
        self.cal_err = accounts.as_array().into_iter().flatten().any(|a| a.get("status").and_then(|s| s.as_str()) == Some("error"));
    }

    /// The pill's meeting from the live calendar (the sample meeting is left alone). True when one just appeared.
    pub fn refresh_meeting(&mut self, wall: i64) -> bool {
        let Some(ev) = &self.cal else { return false };
        let was = self.s.meet.is_some();
        self.s.meet = cal::countdown(ev, wall, self.meet_skip.as_deref())
            .map(|(e, left)| Meet { title: e.title.clone(), left_s: left, join: e.join.clone(), id: Some(e.id.clone()) });
        !was && self.s.meet.is_some()
    }

    /// Ms until the next countdown starts; at most an hour, so the range is re-read hourly. None = sample mode.
    pub fn next_meeting_in(&self, wall: i64) -> Option<u64> {
        self.cal.as_deref().map(|ev| cal::next_wake(ev, wall, 3_600_000) as u64)
    }

    /// Ask kaito-core for yesterday to two days ahead, and the accounts' status.
    pub fn request_calendar(&mut self, wall: i64) {
        if self.live != Some(true) { return; }
        // covers the menu's Monday-to-Sunday week (today's and the picked one), the island's next day, and the Calendar tab's month grid
        let (y, m) = self.cal_month();
        let cells = cal::month_cells(y, m);
        let sel = self.cal_day();
        let (from, to) = (cal::utc_ms(cells[0].min(sel - 7) * DAY_MS).min(wall - 8 * DAY_MS), cal::utc_ms((cells[41] + 1).max(sel + 7) * DAY_MS).max(wall + 8 * DAY_MS));
        self.core_out.push(("calendar.range".into(), serde_json::json!({"from": cal::ms_iso(from), "to": cal::ms_iso(to)})));
        self.core_out.push(("calendar.accounts".into(), serde_json::json!({})));
    }

    /// `.dropz`: two dashed zones over the pane (stacked on the sides).
    fn drop_zones(&self, cv: &Canvas, r: RectF, side: bool) {
        let gap = 6.0;
        let (a, b) = if side {
            let h = (r.h - gap) / 2.0;
            (RectF { h, ..r }, RectF { y: r.y + h + gap, h, ..r })
        } else {
            let w = (r.w - gap) / 2.0;
            (RectF { w, ..r }, RectF { x: r.x + w + gap, w, ..r })
        };
        // no agents yet: one zone, the shelf
        let zones: Vec<_> = if self.agents() { vec![(Zone::Kaito, a, "Give to Kaito", "your agents read it"), (Zone::Park, b, "Park on the shelf", "keep it for later")] }
            else { vec![(Zone::Park, r, "Park on the shelf", "keep it for later")] };
        for (z, zr, title, sub) in zones {
            let hot = self.hot == Some(z);
            rrect(cv, zr, 12.0, if hot { rgba(0x16261f, 1.0) } else { rgba(0x141414, 1.0) });
            let mut p = skia_safe::Paint::default();
            p.set_anti_alias(true);
            p.set_style(skia_safe::PaintStyle::Stroke);
            p.set_stroke_width(1.5);
            p.set_color(if hot { rgba(0x5fd4a8, 1.0) } else { white(0.35) });
            p.set_path_effect(skia_safe::PathEffect::dash(&[5.0, 4.0], 0.0));
            cv.draw_rrect(skia_safe::RRect::new_rect_xy(rect(inset(zr, 0.75, 0.75)), 12.0, 12.0), &p);
            let cy = zr.y + zr.h / 2.0;
            text_center(cv, title, RectF { y: cy - 16.0, h: 16.0, ..zr }, &font(W::Semibold, 13.0), white(1.0));
            text_center(cv, sub, RectF { y: cy + 1.0, h: 14.0, ..zr }, &font(W::Regular, 11.0), white(0.5));
            self.push(zr, Hit::Zone(z));
        }
    }

    pub fn input_mut(&mut self, id: InputId) -> &mut TextInput { match id { InputId::Ask => &mut self.ask, InputId::AddTask => &mut self.add } }

    /// Seconds-based work is visible (clock, countdowns, sample music position): the host runs a 1 s timer.
    pub fn needs_seconds(&self, show: Show) -> bool {
        show.open || self.s.toast.is_some() || self.s.meet.is_some() || self.s.pomo.run || self.s.mus.play
    }

    /// Eq bars or a blink are on screen (continuous frames, like the artifact's CSS animations).
    pub fn animating(&self, show: Show, now: u64) -> bool {
        (show.pill && !show.open && self.top_line(now).music) || blink(now) < 1.0
    }

    // ---------------------------------------------------------------- paint
    pub fn paint(&self, cv: &Canvas, geo: RectF, edge: Edge, open_h: f32, pill_w: f32, pose: EyePose, now: u64) {
        self.hits.borrow_mut().clear();
        cv.save();
        cv.clip_rect(kit::rect(geo), None, true);
        let side = edge.is_side();
        if self.fade[2] > 0.0 { layer(cv, self.fade[2], |cv| self.paint_bump(cv, geo, side, pose, now)); }
        let iw = if self.fade[1] > 0.0 { if side { OPEN_SIDE } else { self.wide() } } else { pill_w };
        let top = if edge == Edge::Bottom && self.fade[1] == 0.0 { (geo.h - HEAD).max(0.0) } else { 0.0 };
        let b = RectF { x: geo.x + (geo.w - iw) / 2.0, y: geo.y + top, w: iw, h: open_h };
        if self.fade[0] > 0.0 && self.fade[1] < 1.0 { layer(cv, self.fade[0] * (1.0 - self.fade[1]), |cv| self.paint_pill_head(cv, b, now)); }
        if self.fade[1] > 0.0 { layer(cv, self.fade[1], |cv| self.paint_open(cv, b, side, now)); }
        cv.restore();
        if side && !self.s.apps.is_empty() && self.fade[2] > 0.0 {
            let (x, y) = (if edge == Edge::Left { geo.x + geo.w - 8.0 } else { geo.x - 10.0 }, geo.y - 8.0);
            circle(cv, x + 9.0, y + 9.0, 11.0, rgba(0, 1.0));
            circle(cv, x + 9.0, y + 9.0, 9.0, rgba(0xff453a, 1.0));
            text_center(cv, &self.s.apps.len().to_string(), RectF { x, y, w: 18.0, h: 18.0 }, &font(W::Bold, 10.5), white(1.0));
        }
    }

    fn push(&self, r: RectF, h: Hit) { self.hits.borrow_mut().push((r, h)); }

    fn eye_color(&self) -> skia_safe::Color { if self.warn() { rgba(0xffb020, 1.0) } else { white(1.0) } }

    fn eye_h(&self) -> f32 { if matches!(self.s.bat, Some(Battery { pct, chg: false }) if pct < 20) { 5.0 } else { 10.0 } }

    fn paint_eyes(&self, cv: &Canvas, x: f32, cy: f32, now: u64) {
        let h = self.eye_h() * blink(now);
        for i in 0..2 { rrect(cv, RectF { x: x + i as f32 * 10.0, y: cy - h / 2.0, w: 5.0, h }, 2.5_f32.min(h / 2.0), self.eye_color()); }
    }

    fn paint_bump(&self, cv: &Canvas, geo: RectF, side: bool, p: EyePose, now: u64) {
        let (mid, n) = (geo.x + geo.w / 2.0, self.s.mic as u8 + self.s.cam as u8);
        // around a camera: eyes in the left wing, dots in the right one
        let (geo, dots) = match self.camera {
            Some((cw, _)) => (RectF { x: mid - cw / 2.0 - WING, w: WING, ..geo }, mid + cw / 2.0 + WING / 2.0 - 7.0 * (n as f32 - 1.0)),
            None => (geo, mid + 17.0),
        };
        let (cx, cy) = (geo.x + geo.w / 2.0, geo.y + geo.h / 2.0);
        let h = if p.sleepy { 2.0 } else if p.happy { 6.0 } else { self.eye_h() * blink(now) };
        let gap = if side { 4.0 } else { 5.0 };
        for i in 0..2 {
            let off = (i as f32 - 0.5) * (5.0 + gap);
            // side by side on every edge: the artifact's column rule hits the .beyes wrapper, not the eye row
            let (ex, ey) = (cx + off - 2.5, cy - h / 2.0);
            rrect(cv, RectF { x: ex + p.dx, y: ey + p.dy, w: 5.0, h }, 2.5_f32.min(h / 2.0), self.eye_color());
        }
        if n > 0 {
            let mut k = 0.0;
            for (on, c) in [(self.s.mic, 0xff9f0a), (self.s.cam, 0x30d158)] {
                if !on { continue; }
                let (x, y) = if side { (cx, cy + 14.0 + k) } else { (dots + k, cy) };
                circle(cv, x, y, 4.0, rgba(c, 1.0));
                k += 14.0;
            }
        }
    }

    fn paint_pill_head(&self, cv: &Canvas, b: RectF, now: u64) {
        let t = self.top_line(now);
        let (mut cy, mut x) = (b.y + HEAD / 2.0, b.x + 11.0);
        let max_text = b.w - 22.0 - self.pill_items().iter().filter(|i| i.0 != Item::Text).map(|i| i.1 + 10.0).sum::<f32>();
        // around a camera: where the next thing goes in the right wing and in the centred row under it
        let max_text = if self.camera.is_some() { b.w - 28.0 - self.pill_items().iter().filter(|i| matches!(i.0, Item::VBar | Item::Pact)).map(|i| i.1 + 10.0).sum::<f32>() } else { max_text };
        let mut row = b.x + (b.w - self.row_w().min(b.w)) / 2.0 + 14.0;
        let mut right = b.x + b.w / 2.0 + self.camera.map_or(0.0, |c| c.0 / 2.0) + 8.0;
        for (item, w) in self.pill_items() {
            let mut gap = 10.0;
            if let Some((cw, ch)) = self.camera {
                let mid = b.x + b.w / 2.0;
                (cy, x, gap) = match item {
                    Item::Eyes => (ch / 2.0, mid - cw / 2.0 - self.wing() + 8.0, 6.0),
                    Item::Eq | Item::Ico => (ch / 2.0, x, 6.0),
                    Item::SDots | Item::Ind => (ch / 2.0, right, 6.0),
                    _ => (ch + ROW / 2.0 - 2.0, row, 10.0),
                };
                match item { Item::SDots | Item::Ind => right += w + gap, i if !Self::beside(i) => row += w.min(max_text.max(20.0)) + gap, _ => {} }
            }
            match item {
                Item::Eyes => self.paint_eyes(cv, x, cy, now),
                Item::Eq => {
                    let ph = (now % 1000) as f32 / 1000.0;
                    for i in 0..3 {
                        let k = ((ph + i as f32 * 0.3) * std::f32::consts::TAU).cos() * 0.5 + 0.5;
                        let h = 3.0 + 9.0 * (1.0 - k);
                        rrect(cv, RectF { x: x + i as f32 * 4.0, y: cy + 6.0 - h, w: 2.0, h }, 1.0, rgba(0x5fd4a8, 1.0));
                    }
                }
                Item::Ico => icon(cv, t.kind, x, cy, self.s.bat),
                Item::Text => {
                    let c = if t.kind == TopKind::Stats { white(0.85) } else { white(1.0) };
                    text(cv, &t.text, x, cy, &font(W::Regular, 12.5), c, max_text.max(20.0));
                }
                Item::VBar => {
                    rrect(cv, RectF { x, y: cy - 2.0, w: 70.0, h: 4.0 }, 2.0, white(0.18));
                    rrect(cv, RectF { x, y: cy - 2.0, w: 70.0 * self.s.vol as f32 / 100.0, h: 4.0 }, 2.0, white(1.0));
                }
                Item::SDots => {
                    let mut k = 0.0;
                    for (on, c) in [(self.s.mic, 0xff9f0a), (self.s.cam, 0x30d158)] { if on { circle(cv, x + 3.0 + k, cy, 3.0, rgba(c, 1.0)); k += 10.0; } }
                }
                Item::Pact => {
                    let a = t.act.clone().unwrap_or_default();
                    let r = RectF { x, y: cy - 10.0, w, h: 20.0 };
                    rrect(cv, r, 10.0, rgba(if a == "Open" { 0x2fb874 } else { 0x3d6df2 }, 1.0));
                    text_center(cv, &a, r, &font(W::Semibold, 11.0), white(1.0));
                    self.push(r, Hit::Pact);
                }
                Item::Ind => {
                    let r = RectF { x: if self.camera.is_some() { x } else { b.x + b.w - 11.0 - w }, y: cy - 9.0, w, h: 18.0 };
                    rrect(cv, r, 9.0, rgba(0xffb020, 1.0));
                    text_center(cv, &self.s.apps.len().to_string(), r, &font(W::Bold, 10.5), rgba(0x1d1300, 1.0));
                }
            }
            x += w + gap;
        }
    }

    fn paint_open(&self, cv: &Canvas, b: RectF, side: bool, now: u64) {
        let cy = b.y + self.head() / 2.0;
        self.paint_eyes(cv, b.x + 11.0, cy, now);
        // right group first (.hbat, .hclk; top edges only), then .tabs (flex:1, centred, gear last) between
        // the eyes and that group: head padding 11, gap 10.
        let mut right = b.x + b.w - 11.0;
        // the Mac's own menu bar shows both, right beside the camera
        if !side && self.camera.is_none() {
            right -= text_right(cv, &self.clock, right, cy, &font(W::Regular, 12.0), white(0.6)) + 10.0;
            if let Some(bat) = self.s.bat {
                let pct = format!("{}%", bat.pct);
                right -= text_right(cv, &pct, right, cy, &font(W::Regular, 11.5), white(0.6)) + 4.0;
                battery(cv, right - 22.0, cy, bat);
                right -= 22.0 + 10.0;
            }
        }
        let f = font(W::Semibold, if side { 10.5 } else { 11.0 });
        let tabs = self.tabs();
        let label = |t: Tab| tab_label(t, side);
        let (pad, gap): (f32, f32) = if side { (7.0, 1.0) } else { (10.0, 2.0) };
        // a side edge has no room for the count: the label turns amber (like the eyes)
        let badge = self.warn() && !side;
        // never push the gear out: tighter tabs when there are many
        let left = b.x + 11.0 + 15.0 + if side { 6.0 } else { 10.0 };
        let fixed = tabs.iter().map(|t| width(label(*t), &f)).sum::<f32>() + 13.0 + gap * tabs.len() as f32 + if badge { 19.0 } else { 0.0 };
        let pad = if self.camera.is_some() { 8.0 } else { pad.min((right - left - fixed) / (2.0 * (tabs.len() + 1) as f32)).max(1.0) };
        let tw: Vec<f32> = tabs.iter().map(|t| width(label(*t), &f) + 2.0 * pad + if *t == Tab::Chat && badge { 19.0 } else { 0.0 }).collect();
        let gear_w = 13.0 + 2.0 * pad;
        let total = tw.iter().sum::<f32>() + gear_w + gap * tabs.len() as f32;
        let mut x = left + ((right - left - total) / 2.0).max(0.0);
        // around a camera: the first tabs end at its left side, the rest and the gear start at its right side
        let mid = b.x + b.w / 2.0;
        let around = self.camera.map(|(cw, _)| { let n = self.split_tabs().0; (n, mid + cw / 2.0 + 6.0, mid - cw / 2.0 - 4.0 - tw[..n].iter().map(|w| w + gap).sum::<f32>()) });
        if let Some((_, _, l)) = around { x = l; }
        for (i, (t, w)) in tabs.iter().zip(&tw).enumerate() {
            if let Some((n, r, _)) = around { if i == n { x = r; } }
            let r = RectF { x, y: cy - 11.0, w: *w, h: 22.0 };
            let on = *t == self.tab;
            if on { rrect(cv, r, 11.0, white(0.14)); }
            text(cv, label(*t), x + pad, cy, &f, if *t == Tab::Chat && self.warn() && side { rgba(0xffb020, 1.0) } else { white(if on { 1.0 } else { 0.6 }) }, w - pad);
            if *t == Tab::Chat && badge {
                let c = RectF { x: x + w - pad - 14.0, y: cy - 7.0, w: 14.0, h: 14.0 };
                rrect(cv, c, 7.0, rgba(0xffb020, 1.0));
                text_center(cv, &self.s.apps.len().to_string(), c, &font(W::Bold, 10.0), rgba(0x1d1300, 1.0));
            }
            self.push(r, Hit::Tab(*t));
            x += w + gap;
        }
        if let Some((n, r, _)) = around { if n == tabs.len() { x = r; } }
        let g = RectF { x, y: cy - 11.0, w: gear_w, h: 22.0 };
        gear(cv, g.x + gear_w / 2.0, cy);
        self.push(g, Hit::Gear);
        // panes
        let more = RectF { x: b.x + 10.0, y: b.y + self.head(), w: b.w - 20.0, h: self.pane_h(side) };
        if self.s.dropping { self.drop_zones(cv, more, side); } else { match self.tab {
            Tab::Today => self.pane_today(cv, more, side, now),
            Tab::Calendar => self.pane_calendar(cv, more, side),
            Tab::Agents => self.pane_agents(cv, more, side),
            Tab::Music => self.pane_music(cv, more, side),
            Tab::Chat => self.pane_chat(cv, more, now),
            Tab::Github => self.pane_github(cv, more),
        } }
        // foot
        let mut y = more.y + more.h + 6.0;
        if !self.s.shelf.is_empty() {
            let mut x = b.x + 10.0;
            let f = font(W::Regular, 11.5);
            for (i, name) in self.s.shelf.iter().map(|p| shelf_name(p)).enumerate() {
                let tw = width(name, &f).min(150.0);
                let give_w = if self.agents() { 34.0 + 5.0 } else { 0.0 };
                let r = RectF { x, y, w: 8.0 + tw + 5.0 + give_w + 16.0 + 4.0, h: 22.0 };
                if r.x + r.w > b.x + b.w - 10.0 { break; }
                rrect(cv, r, 11.0, white(0.08));
                text(cv, name, x + 8.0, y + 11.0, &f, white(1.0), 150.0);
                let give = RectF { x: x + 8.0 + tw + 5.0, y: y + 3.0, w: 34.0, h: 16.0 };
                if self.agents() {
                    rrect(cv, give, 8.0, rgba(0x2fb874, 1.0));
                    text_center(cv, "Kaito", give, &font(W::Semibold, 11.0), white(1.0));
                    self.push(give, Hit::Give(i));
                }
                let un = RectF { x: give.x + give_w, y: y + 3.0, w: 16.0, h: 16.0 };
                rrect(cv, un, 8.0, white(0.14));
                text_center(cv, "×", un, &font(W::Regular, 11.0), white(1.0));
                self.push(un, Hit::Unpark(i));
                x += r.w + 4.0;
            }
            y += SHELF_ROW;
        }
        let input = RectF { x: b.x + 10.0, y, w: b.w - 20.0 - 32.0, h: 26.0 };
        let ph = if now < self.sent_until { if self.agents() { "Sent to Kaito ✓" } else { "Added ✓" } } else { self.ask_placeholder() };
        self.paint_input(cv, input, &self.ask, ph, self.focus == Some(InputId::Ask), 12.0, 12.0, 13.0);
        self.push(input, Hit::Input(InputId::Ask));
        let send = RectF { x: input.x + input.w + 6.0, y, w: 26.0, h: 26.0 };
        rrect(cv, send, 13.0, white(1.0));
        if self.agents() && self.thread.running { rrect(cv, inset(send, 8.5, 8.5), 2.0, rgba(0, 1.0)); } // stop
        else { text_center(cv, "↑", send, &font(W::Bold, 13.0), rgba(0, 1.0)); }
        self.push(send, Hit::Send);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_input(&self, cv: &Canvas, r: RectF, t: &TextInput, placeholder: &str, focused: bool, size: f32, pad: f32, radius: f32) {
        rrect(cv, r, radius, white(if focused { 0.12 } else { 0.08 }));
        let f = font(W::Regular, size);
        let cy = r.y + r.h / 2.0;
        if t.is_empty() {
            text(cv, placeholder, r.x + pad, cy, &f, white(0.55), r.w - 2.0 * pad);
        } else {
            if let Some((s, e)) = t.selection() {
                let (x0, x1) = (width(&t.prefix(s), &f), width(&t.prefix(e), &f));
                rrect(cv, RectF { x: r.x + pad + x0, y: cy - 8.0, w: x1 - x0, h: 16.0 }, 2.0, rgba(0x3d6df2, 0.6));
            }
            cv.save();
            cv.clip_rect(kit::rect(kit::inset(r, pad - 2.0, 0.0)), None, true);
            let shift = (width(&t.prefix(t.caret()), &f) - (r.w - 2.0 * pad)).max(0.0);
            text(cv, &t.text(), r.x + pad - shift, cy, &f, white(1.0), f32::MAX);
            cv.restore();
        }
        if focused {
            let cx = r.x + pad + width(&t.prefix(t.caret()), &f).min(r.w - 2.0 * pad);
            rrect(cv, RectF { x: cx, y: cy - 7.0, w: 1.2, h: 14.0 }, 0.5, white(0.9));
        }
    }

    fn card(&self, cv: &Canvas, r: RectF) { rrect(cv, r, 12.0, white(0.08)); }

    fn lab(&self, cv: &Canvas, r: RectF, left: &str, right: &str) -> f32 {
        let f = font(W::Semibold, 10.5);
        let cy = r.y + 8.0 + 7.0;
        text(cv, left, r.x + 10.0, cy, &f, white(0.5), r.w - 20.0);
        text_right(cv, right, r.x + r.w - 10.0, cy, &f, white(0.5));
        r.y + 8.0 + 14.0 + 4.0
    }

    fn cols(&self, more: RectF, fr: &[f32], fixed_first: Option<f32>) -> Vec<RectF> {
        let gap = 6.0;
        let n = fr.len() + fixed_first.is_some() as usize;
        let free = more.w - gap * (n as f32 - 1.0) - fixed_first.unwrap_or(0.0);
        let tot: f32 = fr.iter().sum();
        let mut x = more.x;
        let mut out = Vec::new();
        if let Some(w) = fixed_first { out.push(RectF { x, y: more.y, w, h: more.h }); x += w + gap; }
        for f in fr { let w = free * f / tot; out.push(RectF { x, y: more.y, w, h: more.h }); x += w + gap; }
        out
    }

    fn stack(&self, more: RectF, hs: &[f32]) -> Vec<RectF> {
        let mut y = more.y;
        hs.iter().map(|h| { let r = RectF { x: more.x, y, w: more.w, h: *h }; y += h + 6.0; r }).collect()
    }

    /// Calendar tab: the month grid (today ringed, a dot under days with events) and the picked day's agenda, or its week.
    fn pane_calendar(&self, cv: &Canvas, more: RectF, side: bool) {
        let r = if side { self.stack(more, &[CAL_PANE, CAL_LIST_SIDE]) } else { self.cols(more, &[1.0], Some(CAL_GRID_W)) };
        let (g, l) = (r[0], r[1]);
        self.card(cv, g);
        self.card(cv, l);
        let events = self.cal.as_deref().unwrap_or_default();
        let (today, sel, (y, m)) = (Self::today(), self.cal_day(), self.cal_month());
        // month header with arrows
        let hy = g.y + 15.0;
        text(cv, &format!("{} {y}", MONTHS[(m - 1) as usize]), g.x + 12.0, hy, &font(W::Semibold, 12.5), white(0.92), g.w - 76.0);
        let af = font(W::Semibold, 14.0);
        for (i, (glyph, h)) in [("‹", Hit::CalPrev), ("›", Hit::CalNext)].into_iter().enumerate() {
            let b = RectF { x: g.x + g.w - 56.0 + i as f32 * 26.0, y: hy - 10.0, w: 22.0, h: 20.0 };
            rrect(cv, b, 6.0, white(0.06));
            text_center(cv, glyph, b, &af, white(0.8));
            self.push(b, h);
        }
        // weekday letters, then six weeks
        let cw = (g.w - 12.0) / 7.0;
        let wy = g.y + 30.0;
        for (i, wd) in WD.iter().enumerate() {
            text_center(cv, &wd[..1], RectF { x: g.x + 6.0 + i as f32 * cw, y: wy, w: cw, h: 12.0 }, &font(W::Regular, 10.0), white(0.55));
        }
        let y0 = wy + 14.0;
        let ch = (g.y + g.h - 6.0 - y0) / 6.0;
        let marks = cal::days_with_events(events, cal::local_ms);
        let rad = (ch.min(cw) / 2.0 - 1.0).min(10.0);
        let df = font(W::Regular, 10.5);
        for (i, d) in cal::month_cells(y, m).into_iter().enumerate() {
            let c = RectF { x: g.x + 6.0 + (i % 7) as f32 * cw, y: y0 + (i / 7) as f32 * ch, w: cw, h: ch };
            let (cx, cy) = (c.x + c.w / 2.0, c.y + c.h / 2.0 - 1.0);
            let (_, dm, dd) = cal::ymd(d);
            let inside = dm == m;
            if d == sel { circle(cv, cx, cy, rad, white(0.16)); }
            if d == today {
                let mut ring = Paint::default();
                ring.set_anti_alias(true);
                ring.set_style(PaintStyle::Stroke);
                ring.set_stroke_width(1.5);
                ring.set_color(rgba(0x8fe8bf, 1.0));
                cv.draw_circle((cx, cy), rad, &ring);
            }
            text_center(cv, &dd.to_string(), RectF { x: c.x, y: cy - 6.0, w: c.w, h: 12.0 }, &df, white(if inside { 0.9 } else { 0.3 }));
            if marks.contains(&d) { circle(cv, cx, cy + rad - 2.0, 1.6, rgba(0x8fe8bf, if inside { 1.0 } else { 0.4 })); }
            self.push(c, Hit::CalDay(d));
        }
        // agenda: header with Day/Week and + Event
        let ly = l.y + 15.0;
        let (_, sm, sd) = cal::ymd(sel);
        let week0 = sel - (sel + 4).rem_euclid(7); // the Sunday of the picked day's week
        let title = if self.cal_week_on { let (_, wm, wd) = cal::ymd(week0); format!("Week of {} {wd}", &MONTHS[(wm - 1) as usize][..3]) }
            else { format!("{} {} {sd}", WD[(sel + 4).rem_euclid(7) as usize], &MONTHS[(sm - 1) as usize][..3]) };
        let pf = font(W::Semibold, 10.5);
        let mut right = l.x + l.w - 10.0;
        for (label, h) in [("+ Event", Hit::CalAdd), (if self.cal_week_on { "Day" } else { "Week" }, Hit::CalView)] {
            let w = width(label, &pf) + 16.0;
            let b = RectF { x: right - w, y: ly - 10.0, w, h: 20.0 };
            rrect(cv, b, 10.0, white(if h == Hit::CalAdd { 0.14 } else { 0.07 }));
            text_center(cv, label, b, &pf, white(0.9));
            self.push(b, h);
            right -= w + 6.0;
        }
        text(cv, &title, l.x + 12.0, ly, &font(W::Semibold, 12.5), white(0.92), right - l.x - 18.0);
        let row_h = 18.0;
        let top = l.y + 32.0;
        let rows = ((l.y + l.h - 6.0 - top) / row_h).floor().max(1.0) as usize;
        let rf = font(W::Regular, 11.0);
        let on_day = |d: i64| -> Vec<(usize, &CalEvent)> {
            events.iter().enumerate().filter(|(_, e)| { let (s, en) = cal::event_days(e, cal::local_ms); s <= d && d <= en }).collect()
        };
        if self.cal_week_on {
            for i in 0..7usize.min(rows) {
                let d = week0 + i as i64;
                let cy = top + i as f32 * row_h + row_h / 2.0;
                let (_, _, dd) = cal::ymd(d);
                let day_evs = on_day(d);
                text(cv, &format!("{} {dd}", WD[i]), l.x + 12.0, cy, &font(W::Semibold, 11.0), white(if d == today { 1.0 } else { 0.6 }), 50.0);
                let what = match day_evs.len() { 0 => String::new(), 1 => day_evs[0].1.title.clone(), n => format!("{} +{}", day_evs[0].1.title, n - 1) };
                text(cv, &what, l.x + 66.0, cy, &rf, white(0.85), l.w - 78.0);
                self.push(RectF { x: l.x, y: cy - row_h / 2.0, w: l.w, h: row_h }, Hit::CalDay(d));
            }
            return;
        }
        let day_evs = on_day(sel);
        if day_evs.is_empty() {
            text(cv, "Nothing on this day.", l.x + 12.0, top + row_h / 2.0, &rf, white(0.55), l.w - 24.0);
            return;
        }
        let now = cal::wall_ms();
        // the now-line sits before the first event that has not started yet (today only)
        let now_at = (sel == today).then(|| day_evs.iter().position(|(_, e)| !e.all_day && e.start > now).unwrap_or(day_evs.len()));
        let shown = day_evs.len().min(if day_evs.len() > rows { rows - 1 } else { rows });
        for (k, (idx, e)) in day_evs.iter().take(shown).enumerate() {
            let cy = top + k as f32 * row_h + row_h / 2.0;
            if now_at == Some(k) { rrect(cv, RectF { x: l.x + 8.0, y: cy - row_h / 2.0 - 1.0, w: l.w - 16.0, h: 1.5 }, 1.0, rgba(0xff5a52, 0.9)); }
            let when = if e.all_day { "All day".to_string() } else { cal::hm(cal::local_ms(e.start)) };
            text(cv, &when, l.x + 12.0, cy, &rf, white(0.5), 46.0);
            let mut tw = l.w - 72.0;
            if e.join.is_some() {
                let b = RectF { x: l.x + l.w - 44.0, y: cy - 8.0, w: 34.0, h: 16.0 };
                rrect(cv, b, 8.0, rgba(0x8fe8bf, 0.9));
                text_center(cv, "Join", b, &font(W::Semibold, 10.0), rgba(0x0d1a14, 1.0));
                self.push(b, Hit::CalJoin(*idx));
                tw -= 40.0;
            }
            text(cv, &e.title, l.x + 60.0, cy, &rf, white(0.9), tw);
        }
        if now_at == Some(shown) && shown < rows { rrect(cv, RectF { x: l.x + 8.0, y: top + shown as f32 * row_h - 1.0, w: l.w - 16.0, h: 1.5 }, 1.0, rgba(0xff5a52, 0.9)); }
        if day_evs.len() > shown { text(cv, &format!("+{} more", day_evs.len() - shown), l.x + 12.0, top + shown as f32 * row_h + row_h / 2.0, &rf, white(0.45), l.w - 24.0); }
    }

    fn pane_today(&self, cv: &Canvas, more: RectF, side: bool, _now: u64) {
        let r = if side { self.stack(more, &[42.0, 66.0, 94.0]) } else { self.cols(more, &[1.0, 1.4], Some(116.0)) };
        // focus card
        let fc = r[0];
        self.card(cv, fc);
        let p = &self.s.pomo;
        let (ring_r, rcx, rcy) = if side { (11.0, fc.x + 10.0 + 13.0, fc.y + fc.h / 2.0) } else { (16.0, fc.x + fc.w / 2.0, fc.y + 8.0 + 20.0) };
        let mut ring = Paint::default();
        ring.set_anti_alias(true);
        ring.set_style(PaintStyle::Stroke);
        ring.set_stroke_width(if side { 2.5 } else { 3.5 });
        ring.set_color(white(0.16));
        cv.draw_circle((rcx, rcy), ring_r, &ring);
        ring.set_color(rgba(if p.focus { 0xff7a59 } else { 0x3ee08f }, 1.0));
        ring.set_stroke_cap(skia_safe::paint::Cap::Round);
        let sweep = 360.0 * (p.left as f32 / p.len as f32);
        cv.draw_arc(skia_safe::Rect::from_xywh(rcx - ring_r, rcy - ring_r, 2.0 * ring_r, 2.0 * ring_r), -90.0, sweep, false, &ring);
        let pv = mmss(p.left as i64);
        let dnd = if p.run && p.focus { format!("DND{}", if self.s.held.is_empty() { String::new() } else { format!(" · {} held", self.s.held.len()) }) } else { String::new() };
        let (bx, by) = if side {
            text(cv, &pv, rcx + ring_r + 10.0, fc.y + fc.h / 2.0, &font(W::Semibold, 15.0), white(1.0), 80.0);
            (fc.x + fc.w - 10.0 - 48.0, fc.y + fc.h / 2.0 - 11.0)
        } else {
            text_center(cv, &pv, RectF { x: fc.x, y: rcy + 20.0 + 3.0, w: fc.w, h: 20.0 }, &font(W::Semibold, 15.0), white(1.0));
            if !dnd.is_empty() { text_center(cv, &dnd, RectF { x: fc.x, y: rcy + 20.0 + 3.0 + 16.0, w: fc.w, h: 10.0 }, &font(W::Semibold, 10.0), rgba(0xb69cff, 1.0)); }
            (fc.x + fc.w / 2.0 - 24.0, fc.y + fc.h - 8.0 - 22.0)
        };
        let play = RectF { x: bx, y: by, w: 22.0, h: 22.0 };
        let reset = RectF { x: bx + 26.0, y: by, w: 22.0, h: 22.0 };
        ibtn(cv, play, if p.run { "❚❚" } else { "▶" }, false);
        ibtn(cv, reset, "↺", false);
        self.push(play, Hit::PPlay);
        self.push(reset, Hit::PReset);
        // next meeting
        let nc = r[1];
        self.card(cv, nc);
        if self.live == Some(true) && self.cal.is_some() { self.next_live(cv, nc, side); }
        else if self.live == Some(false) {
            let y = self.lab(cv, nc, "Next", "");
            text(cv, crate::core_client::OFFLINE_TEXT, nc.x + 10.0, y + 10.0, &font(W::Regular, 12.0), white(0.5), nc.w - 20.0);
        } else { self.next_sample(cv, nc, side); }
        // tasks
        let tc = r[2];
        self.tasks_card(cv, tc);
    }

    fn next_live(&self, cv: &Canvas, nc: RectF, side: bool) {
        let card = cal::next_card(self.cal.as_deref().unwrap_or_default(), cal::wall_ms(), cal::local_ms);
        let later = card.as_ref().filter(|c| c.later > 0).map(|c| format!("+{} later", c.later)).unwrap_or_default();
        let y = self.lab(cv, nc, "Next", if self.cal_err { "not refreshed" } else { &later });
        let Some(c) = card else {
            text(cv, "No more meetings", nc.x + 10.0, y + 7.0, &font(W::Semibold, 13.0), white(1.0), nc.w - 20.0);
            let add = RectF { x: nc.x + 10.0, y: nc.y + nc.h - 8.0 - 20.0, w: 92.0, h: 20.0 };
            rrect(cv, add, 10.0, white(0.14));
            text_center(cv, "Add an event", add, &font(W::Semibold, 10.5), white(1.0));
            self.push(add, Hit::NewEvent);
            return;
        };
        text(cv, &c.range, nc.x + 10.0, y + 7.0, &font(W::Regular, 11.0), white(0.5), nc.w - 20.0);
        text(cv, &c.title, nc.x + 10.0, y + 7.0 + 16.0, &font(W::Semibold, 13.0), white(1.0), nc.w - 20.0);
        let join = RectF { x: nc.x + nc.w - 10.0 - 44.0, y: nc.y + nc.h - 8.0 - 20.0, w: 44.0, h: 20.0 };
        if !side { text(cv, &c.source, nc.x + 10.0, join.y + 10.0, &font(W::Regular, 11.0), white(0.5), nc.w - 70.0); }
        if c.join.is_some() {
            rrect(cv, join, 10.0, rgba(0x3d6df2, 1.0));
            text_center(cv, "Join", join, &font(W::Semibold, 10.5), white(1.0));
            self.push(join, Hit::Join);
        }
    }

    fn next_sample(&self, cv: &Canvas, nc: RectF, side: bool) {
        let y = self.lab(cv, nc, "Next", "+2 later");
        text(cv, "10:30 – 10:45", nc.x + 10.0, y + 7.0, &font(W::Regular, 11.0), white(0.5), nc.w - 20.0);
        text(cv, "Standup", nc.x + 10.0, y + 7.0 + 16.0, &font(W::Semibold, 13.0), white(1.0), nc.w - 20.0);
        let join = RectF { x: nc.x + nc.w - 10.0 - 44.0, y: nc.y + nc.h - 8.0 - 20.0, w: 44.0, h: 20.0 };
        if !side { text(cv, "Teams", nc.x + 10.0, join.y + 10.0, &font(W::Regular, 11.0), white(0.5), nc.w - 70.0); }
        rrect(cv, join, 10.0, rgba(0x3d6df2, 1.0));
        text_center(cv, "Join", join, &font(W::Semibold, 10.5), white(1.0));
        self.push(join, Hit::Join);
    }

    fn tasks_card(&self, cv: &Canvas, tc: RectF) {
        self.card(cv, tc);
        let open = self.s.tasks.iter().filter(|t| !t.d).count();
        let mut y = self.lab(cv, tc, &format!("Tasks · {open} open"), "");
        let plus = RectF { x: tc.x + tc.w - 10.0 - 16.0, y: tc.y + 8.0 - 1.0, w: 16.0, h: 16.0 };
        rrect(cv, plus, 8.0, white(0.14));
        text_center(cv, "+", plus, &font(W::Semibold, 11.0), white(1.0));
        self.push(plus, Hit::TAdd);
        if self.add_open {
            let r = RectF { x: tc.x + 10.0, y, w: tc.w - 20.0, h: 20.0 };
            self.paint_input(cv, r, &self.add, "New task", self.focus == Some(InputId::AddTask), 11.5, 6.0, 6.0);
            self.push(r, Hit::Input(InputId::AddTask));
            y += 22.0;
        }
        if self.live == Some(false) {
            text(cv, crate::core_client::OFFLINE_TEXT, tc.x + 10.0, y + 10.0, &font(W::Regular, 12.0), white(0.5), tc.w - 20.0);
            return;
        }
        let mut list: Vec<_> = self.s.tasks.iter().enumerate().collect();
        list.sort_by_key(|(_, t)| t.d);
        for (i, t) in list.into_iter().take(if self.add_open { 2 } else { 3 }) {
            let row = RectF { x: tc.x + 10.0, y, w: tc.w - 20.0, h: 20.0 };
            let (cx, cy) = (row.x + 6.0, row.y + 10.0);
            if t.d { circle(cv, cx, cy, 6.0, rgba(0x3ee08f, 1.0)); text_center(cv, "✓", RectF { x: cx - 6.0, y: cy - 6.0, w: 12.0, h: 12.0 }, &font(W::Bold, 8.0), rgba(0x04140c, 1.0)); }
            else {
                let mut p = Paint::default();
                p.set_anti_alias(true);
                p.set_style(PaintStyle::Stroke);
                p.set_stroke_width(1.5);
                p.set_color(white(0.45));
                cv.draw_circle((cx, cy), 5.25, &p);
            }
            let w = text(cv, &t.t, row.x + 19.0, cy, &font(W::Regular, 12.0), white(if t.d { 0.4 } else { 1.0 }), row.w - 19.0);
            if t.d { rrect(cv, RectF { x: row.x + 19.0, y: cy, w, h: 1.0 }, 0.0, white(0.4)); }
            self.push(row, Hit::Task(i));
            y += 20.0;
        }
    }

    fn pane_agents(&self, cv: &Canvas, more: RectF, side: bool) {
        let r = if side { self.stack(more, &[94.0, 94.0]) } else { self.cols(more, &[1.3, 1.0], None) };
        let wc = r[0];
        self.card(cv, wc);
        let busy: Vec<_> = self.s.agents.iter().filter(|a| a.busy).collect();
        let mut y = self.lab(cv, wc, "Working", &if self.live == Some(true) { "Open chat ›".to_string() } else { format!("{} busy", busy.len()) });
        let now = cal::wall_ms();
        if self.live == Some(true) { self.push(RectF { y: wc.y, h: 26.0, ..wc }, Hit::Tab(Tab::Chat)); }
        for a in busy.iter().take(3) {
            let cy = y + 10.0;
            circle(cv, wc.x + 13.5, cy, 3.5, rgba(a.c, 1.0));
            let mw = text_right(cv, &a.m, wc.x + wc.w - 10.0, cy, &font(W::Regular, 11.0), white(0.5));
            let nw = text(cv, &a.n, wc.x + 24.0, cy, &font(W::Regular, 12.0), white(1.0), wc.w - 44.0 - mw);
            text(cv, &a.t, wc.x + 24.0 + nw + 5.0, cy, &font(W::Regular, 11.0), white(0.5), (wc.w - 44.0 - mw - nw - 5.0).max(0.0));
            y += 20.0;
        }
        for s in self.ai_sessions.iter().flatten().take(3usize.saturating_sub(busy.len())) {
            let cy = y + 10.0;
            circle(cv, wc.x + 13.5, cy, 3.5, match s.state.as_str() { "waiting" => rgba(0xff6b5e, 1.0), "quiet" => rgba(0xffb020, 1.0), "working" => rgba(0x3ee08f, 1.0), _ => white(0.35) });
            let nw = text(cv, &s.name, wc.x + 24.0, cy, &font(W::Regular, 12.0), white(1.0), (wc.w - 34.0) * 0.45);
            text(cv, &s.line(now), wc.x + 24.0 + nw + 5.0, cy, &font(W::Regular, 11.0), white(0.5), (wc.w - 39.0 - nw).max(0.0));
            y += 20.0;
        }
        let lc = r[1];
        self.card(cv, lc);
        let rows = crate::limits::notch_rows(&self.limits, 3);
        let age = rows.iter().map(|l| l.at).max().map(|at| crate::limits::age(at, cal::wall_ms())).unwrap_or_default();
        let mut y = self.lab(cv, lc, "Limits", &age);
        if rows.is_empty() {
            let msg = if self.limits.is_empty() { "Reading your plans…" } else { "No plan limits to show" };
            text_center(cv, msg, RectF { y, h: lc.y + lc.h - y - 6.0, ..lc }, &font(W::Regular, 11.0), white(0.5));
            return;
        }
        for l in rows {
            let cy = y + 10.0;
            // the artifact's colors: Claude's weekly bar a darker purple, any other second bar dimmed
            let (col, col2) = match l.id.as_str() { "claude" => (0xd4a3ff, 0xa77bdb), "codex" => (0x5fd4a8, 0x3f9c7a), "antigravity" => (0x7aa7ff, 0x5577bb), _ => (0xcfcfcf, 0x8f8f8f) };
            text(cv, &l.name, lc.x + 10.0, cy, &font(W::Regular, 12.0), white(1.0), 50.0);
            let sw = text_right(cv, &crate::limits::short(l), lc.x + lc.w - 10.0, cy, &font(W::Regular, 11.0), white(0.5));
            let top = cy - (l.bars.len() as f32 * 6.0 - 2.0) / 2.0;
            for (i, b) in l.bars.iter().enumerate() {
                let bar = RectF { x: lc.x + 10.0 + 57.0, y: top + i as f32 * 6.0, w: (lc.w - 20.0 - 57.0 - sw - 7.0).max(10.0), h: 4.0 };
                rrect(cv, bar, 2.0, white(0.12));
                rrect(cv, RectF { w: bar.w * b.pct as f32 / 100.0, ..bar }, 2.0, rgba(if i == 0 { col } else { col2 }, 1.0));
            }
            y += 20.0;
        }
    }

    fn git_url(&self, path: &[&str]) -> Action {
        let v = self.git.snap.as_ref().and_then(|s| s.pointer(&format!("/{}", path.join("/")))).and_then(|u| u.as_str());
        v.filter(|u| !u.is_empty()).map_or(Action::None, |u| Action::OpenUrl(u.into()))
    }

    /// GitHub tab: the latest release always on top, then open pull requests and the newest activity. A row opens GitHub.
    fn pane_github(&self, cv: &Canvas, more: RectF) {
        let r = self.stack(more, &[34.0, more.h - 40.0]);
        let now = cal::wall_ms();
        let small = font(W::Regular, 11.0);
        let plural = |n: &serde_json::Value, one: &str| { let n = n.as_u64().unwrap_or(0); format!("{n} {one}{}", if n == 1 { "" } else { "s" }) };
        let (top, c) = (r[0], r[1]);
        self.card(cv, top);
        self.card(cv, c);
        let Some(s) = &self.git.snap else {
            text_center(cv, self.git.error.as_deref().unwrap_or("Reading GitHub…"), c, &font(W::Regular, 12.0), white(0.6));
            text(cv, self.git.repo.as_deref().unwrap_or_default(), top.x + 10.0, top.y + 17.0, &font(W::Semibold, 12.0), white(1.0), top.w - 20.0);
            self.push(top, Hit::GitRepo);
            return;
        };
        let cy = top.y + 17.0;
        let rel = &s["latest"];
        if let Some(tag) = rel["tag"].as_str() {
            circle(cv, top.x + 13.5, cy, 3.5, rgba(0x2fb874, 1.0));
            let rw = text_right(cv, &format!("{} · {}", plural(&rel["downloads"], "download"), crate::github::age(&rel["at"], now)), top.x + top.w - 10.0, cy, &small, white(0.7));
            let w = text(cv, tag, top.x + 24.0, cy, &font(W::Semibold, 13.0), white(1.0), top.w - 44.0 - rw);
            text(cv, "latest release", top.x + 24.0 + w + 6.0, cy, &small, white(0.5), (top.w - 50.0 - rw - w).max(0.0));
            self.push(top, Hit::GitRelease);
        } else { text(cv, "No release yet", top.x + 10.0, cy, &font(W::Regular, 12.0), white(0.6), top.w - 20.0); }

        let name = s["repo"].as_str().and_then(|r| r.rsplit('/').next()).unwrap_or_default();
        let sums = match &self.git.error {
            Some(e) => e.clone(),
            None => [plural(&s["prs"], "PR"), plural(&s["issues"], "issue"), plural(&s["stars"], "star"), plural(&s["forks"], "fork")].join(" · "),
        };
        let mut y = self.lab(cv, c, &format!("{name} ›"), &sums);
        self.push(RectF { h: 26.0, ..c }, Hit::GitRepo);
        let items = s["items"].as_array().map(Vec::as_slice).unwrap_or_default();
        if items.is_empty() { text_center(cv, "Nothing has happened here yet", RectF { y, h: c.y + c.h - y, ..c }, &font(W::Regular, 12.0), white(0.6)); }
        // ponytail: five rows, no scrolling; the repository link has the rest
        for (i, it) in items.iter().take(5).enumerate() {
            let cy = y + 10.0;
            let (kind, state) = (it["kind"].as_str().unwrap_or_default(), it["state"].as_str().unwrap_or_default());
            let col = match (kind, state) { ("comment", _) => 0x7aa7ff, (_, "open") => 0x2fb874, (_, "merged") => 0xa77bdb, (_, "draft") => 0x8f8f8f, _ => 0xd6455a };
            circle(cv, c.x + 13.5, cy, 3.5, rgba(col, 1.0));
            let what = match kind { "comment" => it["who"].as_str().unwrap_or("Comment").to_string(), "pr" => format!("PR {state}"), _ => format!("Issue {state}") };
            let rw = text_right(cv, &crate::github::age(&it["at"], now), c.x + c.w - 10.0, cy, &small, white(0.5));
            let head = format!("#{} {}", it["n"], it["text"].as_str().unwrap_or_default());
            let ww = text(cv, &what, c.x + 24.0, cy, &small, white(0.5), 84.0);
            text(cv, &head, c.x + 24.0 + ww + 6.0, cy, &font(W::Regular, 12.0), white(1.0), (c.w - 48.0 - ww - rw).max(0.0));
            self.push(RectF { x: c.x, y, w: c.w, h: 20.0 }, Hit::GitItem(i));
            y += 20.0;
        }
    }

    fn pane_music(&self, cv: &Canvas, more: RectF, side: bool) {
        let ask = self.lyrics_asking();
        let c = RectF { h: more.h - if ask { LYR_ASK } else { 0.0 }, ..more };
        if ask { self.lyrics_ask(cv, RectF { y: c.y + c.h + 6.0, h: LYR_ASK - 6.0, ..c }); }
        self.card(cv, c);
        if self.media_live && self.np.is_none() {
            text_center(cv, if self.media_off { "Music is not available on this macOS version" } else { "Nothing playing" }, c, &font(W::Regular, 12.0), white(0.6));
            return;
        }
        let tr = &self.s.tracks[self.s.mus.i];
        // Measured from the artifact: info block .mi 74.5 high, control column .mcol 74.8 (row 30, gap 6, vol 14.8,
        // gap 6, device 18), 107.3 wide on top; on a side edge the column drops under the info, full width.
        let (art, mi_h, col_h, col_w) = (if side { 52.0 } else { 80.0 }, 74.5, 74.8, 107.3);
        let mi_y = if side { c.y + 8.0 } else { c.y + (c.h - mi_h) / 2.0 };
        let ar = RectF { x: c.x + 10.0, y: if side { mi_y + (mi_h - art) / 2.0 } else { c.y + (c.h - art) / 2.0 }, w: art, h: art };
        let grad = skia_safe::gradient_shader::linear(
            ((ar.x, ar.y), (ar.x + ar.w, ar.y + ar.h)),
            skia_safe::gradient_shader::GradientShaderColors::Colors(&[rgba(0xff9a62, 1.0), rgba(0xc0468f, 1.0), rgba(0x3b2a7a, 1.0)]),
            Some(&[0.0, 0.55, 1.0][..]), skia_safe::TileMode::Clamp, None, None,
        );
        let mut gp = Paint::default();
        gp.set_anti_alias(true);
        gp.set_shader(grad);
        let rr = skia_safe::RRect::new_rect_xy(kit::rect(ar), 10.0, 10.0);
        if let Some(img) = &self.cover {
            cv.save();
            cv.clip_rrect(rr, None, true);
            cv.draw_image_rect(img, None, kit::rect(ar), &Paint::default());
            cv.restore();
        } else {
            cv.draw_rrect(rr, &gp);
            circle(cv, ar.x + ar.w / 2.0, ar.y + ar.h / 2.0, art * 0.275, white(0.12));
            circle(cv, ar.x + ar.w / 2.0, ar.y + ar.h / 2.0, art * 0.05, rgba(0x1d1033, 1.0));
        }
        let col = if side { RectF { x: c.x + 10.0, y: mi_y + mi_h + 10.0, w: c.w - 20.0, h: col_h } }
            else { RectF { x: c.x + c.w - 10.0 - col_w, y: c.y + (c.h - col_h) / 2.0, w: col_w, h: col_h } };
        let mi = RectF { x: ar.x + art + 10.0 + if side { 0.0 } else { 2.0 }, y: mi_y, w: 0.0, h: mi_h };
        let mi = RectF { w: if side { c.x + c.w - 10.0 - mi.x } else { col.x - 12.0 - mi.x }, ..mi };
        // line centres: 14.8 / 17 / 14.8 / 14.8 high rows at 0, 17.9, 37.9, 59.7
        let has_lyrics = self.lyrics_pref == Some(true) && self.lyrics.as_ref().is_some_and(|(k, _)| self.np.as_ref().is_some_and(|np| Query::of(np).key() == *k));
        let mut label_w = mi.w;
        if has_lyrics {
            let lf = font(W::Semibold, 10.0);
            let lw = width("Lyrics", &lf) + 14.0;
            let chip = RectF { x: mi.x + mi.w - lw, y: mi.y + 7.4 - 8.0, w: lw, h: 16.0 };
            rrect(cv, chip, 8.0, if self.lyrics_view { white(0.9) } else { white(0.12) });
            text_center(cv, "Lyrics", chip, &lf, if self.lyrics_view { rgba(0x000000, 1.0) } else { white(1.0) });
            self.push(chip, Hit::LyricsView);
            label_w -= lw + 6.0;
        }
        text(cv, &tr.app, mi.x, mi.y + 7.4, &font(W::Regular, 11.0), white(0.5), label_w);
        if has_lyrics && self.lyrics_view {
            // ponytail: two lines around the current one (the card has room for three); plain lyrics show their start, no scrolling yet
            let (_, l) = self.lyrics.as_ref().unwrap();
            let rows: Vec<(String, bool)> = if l.synced.is_empty() {
                l.plain.as_deref().unwrap_or("").lines().filter(|x| !x.trim().is_empty()).take(2).map(|x| (x.to_string(), false)).collect()
            } else {
                let cur = lyrics::line_at(&l.synced, self.lyric_pos()).map(|(i, _)| i);
                let at = |i: Option<usize>| i.and_then(|i| l.synced.get(i)).map(|x| if x.1.trim().is_empty() { "♪".to_string() } else { x.1.clone() }).unwrap_or_default();
                let now_line = at(cur);
                vec![(if now_line.is_empty() { tr.t.clone() } else { now_line }, true), (at(Some(cur.map_or(0, |i| i + 1))), false)]
            };
            for (k, (line, now)) in rows.iter().enumerate() {
                let (f, a) = if *now { (font(W::Semibold, 13.0), 1.0) } else { (font(W::Regular, 11.0), 0.5) };
                text(cv, line, mi.x, mi.y + [26.4, 45.3][k], &f, white(a), mi.w);
            }
        } else {
            text(cv, &tr.t, mi.x, mi.y + 26.4, &font(W::Semibold, 13.0), white(1.0), mi.w);
            text(cv, &tr.a, mi.x, mi.y + 45.3, &font(W::Regular, 11.0), white(0.5), mi.w);
        }
        let y = mi.y + 67.1;
        let f = font(W::Regular, 11.0);
        let pos = mmss(self.s.mus.pos as i64);
        let len = mmss(tr.len as i64);
        let pw = text(cv, pos.strip_prefix('0').unwrap_or(&pos), mi.x, y, &f, white(0.5), 40.0);
        let lw = text_right(cv, len.strip_prefix('0').unwrap_or(&len), mi.x + mi.w, y, &f, white(0.5));
        let bar = RectF { x: mi.x + pw + 8.0, y: y - 2.0, w: (mi.w - pw - lw - 16.0).max(10.0), h: 4.0 };
        rrect(cv, bar, 2.0, white(0.12));
        rrect(cv, RectF { w: bar.w * self.s.mus.pos as f32 / tr.len as f32, ..bar }, 2.0, white(1.0));
        // control column, every row centred
        let (mx, my) = (col.x + (col.w - 86.0) / 2.0, col.y);
        let prev = RectF { x: mx, y: my + 4.0, w: 22.0, h: 22.0 };
        let play = RectF { x: mx + 28.0, y: my, w: 30.0, h: 30.0 };
        let next = RectF { x: mx + 64.0, y: my + 4.0, w: 22.0, h: 22.0 };
        ibtn(cv, prev, "⏮", false);
        ibtn(cv, play, if self.s.mus.play { "❚❚" } else { "▶" }, true);
        ibtn(cv, next, "⏭", false);
        self.push(prev, Hit::MPrev);
        self.push(play, Hit::MPlay);
        self.push(next, Hit::MNext);
        let vy = col.y + 36.0 + 7.4;
        let vx = col.x + (col.w - col_w) / 2.0;
        text(cv, "Vol", vx, vy, &font(W::Regular, 11.0), white(0.5), 30.0);
        let vr = RectF { x: vx + col_w - 86.0, y: vy - 2.0, w: 86.0, h: 4.0 };
        rrect(cv, vr, 2.0, white(0.12));
        let vk = vr.w * self.s.vol as f32 / 100.0;
        rrect(cv, RectF { w: vk, ..vr }, 2.0, white(1.0));
        circle(cv, vr.x + vk.clamp(7.0, vr.w - 7.0), vr.y + 2.0, 7.0, white(1.0)); // range thumb
        let vhit = RectF { y: vr.y - 6.0, h: 16.0, ..vr };
        self.push(vhit, Hit::Vol(vr));
        let df = font(W::Semibold, 10.5);
        let name = &kit::fit(&self.s.devs[self.s.dev], &df, col.w - 16.0);
        let dw = width(name, &df) + 16.0;
        let dev = RectF { x: col.x + (col.w - dw) / 2.0, y: col.y + 56.8, w: dw, h: 18.0 };
        rrect(cv, dev, 9.0, white(0.12));
        text_center(cv, name, dev, &df, white(1.0));
        self.push(dev, Hit::Dev);
    }

    /// "Show lyrics?" once, with the privacy note.
    fn lyrics_ask(&self, cv: &Canvas, r: RectF) {
        let bf = font(W::Semibold, 10.5);
        let (yes, no) = ("Show lyrics", "No thanks");
        let nw = width(no, &bf) + 18.0;
        let yw = width(yes, &bf) + 18.0;
        let nr = RectF { x: r.x + r.w - nw, y: r.y + (r.h - 20.0) / 2.0, w: nw, h: 20.0 };
        let yr = RectF { x: nr.x - 6.0 - yw, ..nr };
        rrect(cv, yr, 10.0, white(0.9));
        text_center(cv, yes, yr, &bf, rgba(0x000000, 1.0));
        rrect(cv, nr, 10.0, white(0.12));
        text_center(cv, no, nr, &bf, white(1.0));
        self.push(yr, Hit::LyricsYes);
        self.push(nr, Hit::LyricsNo);
        text(cv, "Show lyrics? Kaito looks up the song title and artist on lrclib.net", r.x + 4.0, r.y + r.h / 2.0, &font(W::Regular, 11.0), white(0.6), yr.x - r.x - 12.0);
    }

    /// Chat pane height on an island this wide: header 30, text, gap 6, approval; never past `max`.
    fn chat_h(&self, island_w: f32, max: f32) -> f32 {
        let w = island_w - 20.0;
        (36.0 + self.thread.text_h(w - 18.0) + self.approval_h(w)).clamp(PANE, max)
    }

    /// Chat tab: the project and two buttons, the messages, and what an agent is waiting for you to allow.
    fn pane_chat(&self, cv: &Canvas, c: RectF, now: u64) {
        self.card(cv, c);
        let t = &self.thread;
        let cy = c.y + 15.0;
        let pf = font(W::Semibold, 10.5);
        let mut right = c.x + c.w - 8.0;
        let buttons = [("Full chat ›", Hit::FullChat, self.live == Some(true)), ("New", Hit::NewChat, !t.msgs.is_empty())];
        for (label, h, _) in buttons.into_iter().filter(|b| b.2) {
            let w = width(label, &pf) + 16.0;
            let b = RectF { x: right - w, y: cy - 10.0, w, h: 20.0 };
            rrect(cv, b, 10.0, white(0.1));
            text_center(cv, label, b, &pf, white(0.9));
            self.push(b, h);
            right -= w + 5.0;
        }
        let title = if t.fresh { "New chat" } else if t.project.is_empty() { "Kaito" } else { &t.project };
        text(cv, title, c.x + 12.0, cy, &pf, white(0.5), right - c.x - 18.0);
        let ask_h = self.approval_h(c.w);
        if ask_h > 0.0 { self.approval_strip(cv, RectF { x: c.x + 6.0, y: c.y + c.h - ask_h, w: c.w - 12.0, h: ask_h - 6.0 }); }
        let r = RectF { x: c.x + 12.0, y: c.y + 30.0, w: c.w - 18.0, h: c.h - 36.0 - ask_h };
        self.push(r, Hit::Thread);
        if !t.msgs.is_empty() { t.paint(cv, r, now); }
        else if ask_h == 0.0 {
            let mid = r.y + r.h / 2.0 - 6.0;
            text_center(cv, "Ask a question or hand over a task", RectF { y: mid - 17.0, h: 16.0, ..r }, &font(W::Semibold, 12.5), white(0.9));
            text_center(cv, if self.live == Some(false) { crate::core_client::OFFLINE_TEXT } else { "The answer shows up right here." }, RectF { y: mid + 1.0, h: 14.0, ..r }, &font(W::Regular, 11.0), white(0.5));
        }
    }

    /// What the waiting agent wants to do, wrapped for a strip this wide: up to five lines, so you can read what you allow.
    fn approval_lines(&self, strip_w: f32) -> Vec<String> {
        let Some(app) = self.s.apps.first() else { return Vec::new() };
        let (mf, tw) = (font(W::Mono, 11.0), strip_w - APPROVAL_SIDE);
        let mut lines = super::thread::wrap(&app.cmd.replace(['\n', '\r'], " "), &mf, tw);
        if lines.len() > 5 { lines.truncate(5); lines[4] = kit::fit(&format!("{}…", lines[4]), &mf, tw); }
        lines
    }

    /// Room the approval takes at the bottom of a chat card this wide, with its gap (0 = nothing waits).
    fn approval_h(&self, card_w: f32) -> f32 {
        match self.approval_lines(card_w - 12.0).len() { 0 => 0.0, n => 32.0 + n as f32 * 14.0 }
    }

    /// "Coder wants to run …" with Allow and Deny.
    fn approval_strip(&self, cv: &Canvas, r: RectF) {
        let Some(app) = self.s.apps.first() else { return };
        let (bw, mf, tw) = (54.0, font(W::Mono, 11.0), r.w - APPROVAL_SIDE);
        let lines = self.approval_lines(r.w);
        rrect(cv, r, 9.0, rgba(0x3a2a08, 1.0));
        let n = self.s.apps.len();
        let more = if n > 1 { format!(" · 1 of {n}") } else { String::new() };
        text(cv, &format!("{} wants to {}{more}", app.who, app.verb()), r.x + 10.0, r.y + 12.0, &font(W::Semibold, 11.0), rgba(0xffb020, 1.0), tw);
        for (i, l) in lines.iter().enumerate() { text(cv, l, r.x + 10.0, r.y + 27.0 + i as f32 * 14.0, &mf, white(0.9), tw + 2.0); }
        let y = r.y + (r.h - 26.0) / 2.0;
        // label colours: 7.4:1 on the green, 5.2:1 on the red
        for (label, hit, color, ink, x) in [("Deny", Hit::Deny, 0xc4384c, 0xffffff, r.x + r.w - 8.0 - bw), ("Allow", Hit::Allow, 0x2fb874, 0x04140c, r.x + r.w - 14.0 - 2.0 * bw)] {
            let b = RectF { x, y, w: bw, h: 26.0 };
            rrect(cv, b, 8.0, rgba(color, 1.0));
            text_center(cv, label, b, &font(W::Semibold, 11.5), rgba(ink, 1.0));
            self.push(b, hit);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item { Eyes, Eq, Ico, Text, VBar, SDots, Pact, Ind }

fn tab_label(t: Tab, side: bool) -> &'static str {
    match t { Tab::Today => "Today", Tab::Calendar => "Calendar", Tab::Agents => "Agents", Tab::Music => "Music", Tab::Chat => "Chat", Tab::Github => if side { "Git" } else { "GitHub" } }
}

/// Eye height factor for the 5 s blink (scaleY .1 between 94% and 100% of the cycle).
fn blink(now: u64) -> f32 {
    let p = (now % 5000) as f32 / 5000.0;
    if (0.94..0.96).contains(&p) { 1.0 - (p - 0.94) / 0.02 * 0.9 } else if (0.96..1.0).contains(&p) { 0.1 + (p - 0.96) / 0.04 * 0.9 } else { 1.0 }
}

/// Draw inside a fading layer: opacity `a` plus the artifact's blur-in (6 px at 0).
fn layer(cv: &Canvas, a: f32, draw: impl FnOnce(&Canvas)) {
    if a >= 0.999 { draw(cv); return; }
    let mut p = Paint::default();
    p.set_alpha_f(a);
    let sigma = (1.0 - a) * 3.0;
    if sigma > 0.05 { p.set_image_filter(skia_safe::image_filters::blur((sigma, sigma), None, None, None)); }
    cv.save_layer(&skia_safe::canvas::SaveLayerRec::default().paint(&p));
    draw(cv);
    cv.restore();
}

fn ibtn(cv: &Canvas, r: RectF, label: &str, big: bool) {
    rrect(cv, r, r.w / 2.0, if big { white(1.0) } else { white(0.14) });
    text_center(cv, label, r, &font(W::Regular, if big { 11.0 } else { 9.0 }), if big { rgba(0, 1.0) } else { white(1.0) });
}

fn gear(cv: &Canvas, cx: f32, cy: f32) {
    let mut p = Paint::default();
    p.set_anti_alias(true);
    p.set_style(PaintStyle::Stroke);
    p.set_stroke_width(1.1);
    p.set_color(white(0.6));
    cv.draw_circle((cx, cy), 1.6, &p);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        cv.draw_line((cx + a.cos() * 3.5, cy + a.sin() * 3.5), (cx + a.cos() * 5.5, cy + a.sin() * 5.5), &p);
    }
}

fn battery(cv: &Canvas, x: f32, cy: f32, b: Battery) {
    let mut p = Paint::default();
    p.set_anti_alias(true);
    p.set_style(PaintStyle::Stroke);
    p.set_color(white(0.5));
    cv.draw_rrect(skia_safe::RRect::new_rect_xy(skia_safe::Rect::from_xywh(x + 0.5, cy - 5.0, 19.0, 10.0), 2.5, 2.5), &p);
    rrect(cv, RectF { x: x + 20.0, y: cy - 1.5, w: 2.0, h: 3.0 }, 1.0, white(0.5));
    let col = if b.chg { rgba(0x30d158, 1.0) } else if b.pct < 20 { rgba(0xff453a, 1.0) } else { white(0.75) };
    rrect(cv, RectF { x: x + 2.0, y: cy - 3.5, w: 16.0 * b.pct as f32 / 100.0, h: 7.0 }, 1.5, col);
}

/// The artifact's toast icons, drawn as simple shapes.
fn icon(cv: &Canvas, k: TopKind, x: f32, cy: f32, bat: Option<Battery>) {
    let mut p = Paint::default();
    p.set_anti_alias(true);
    p.set_style(PaintStyle::Stroke);
    p.set_stroke_width(1.4);
    p.set_stroke_cap(skia_safe::paint::Cap::Round);
    match k {
        TopKind::Vol => {
            let mut b = skia_safe::PathBuilder::new();
            b.move_to((x + 2.0, cy - 2.0)).line_to((x + 4.5, cy - 2.0)).line_to((x + 8.0, cy - 5.0)).line_to((x + 8.0, cy + 5.0)).line_to((x + 4.5, cy + 2.0)).line_to((x + 2.0, cy + 2.0)).close();
            cv.draw_path(&b.detach(), &kit::paint(white(1.0)));
            p.set_color(white(1.0));
            cv.draw_arc(skia_safe::Rect::from_xywh(x + 7.0, cy - 3.5, 6.0, 7.0), -60.0, 120.0, false, &p);
        }
        TopKind::Chg | TopKind::Low => { if let Some(b) = bat { battery(cv, x, cy, b) } }
        TopKind::Done => {
            p.set_color(rgba(0x3ee08f, 1.0));
            cv.draw_line((x + 2.0, cy), (x + 5.5, cy + 3.5), &p);
            cv.draw_line((x + 5.5, cy + 3.5), (x + 12.0, cy - 4.0), &p);
        }
        TopKind::Dl => {
            p.set_color(rgba(0x6fb5ff, 1.0));
            cv.draw_line((x + 7.0, cy - 6.0), (x + 7.0, cy + 3.0), &p);
            cv.draw_line((x + 3.5, cy), (x + 7.0, cy + 3.5), &p);
            cv.draw_line((x + 10.5, cy), (x + 7.0, cy + 3.5), &p);
            cv.draw_line((x + 2.0, cy + 6.0), (x + 12.0, cy + 6.0), &p);
        }
        TopKind::Meet => {
            rrect(cv, RectF { x: x + 0.5, y: cy - 3.0, w: 8.5, h: 7.0 }, 1.5, rgba(0x6fb5ff, 1.0));
            let mut b = skia_safe::PathBuilder::new();
            b.move_to((x + 9.5, cy - 0.5)).line_to((x + 13.5, cy - 3.0)).line_to((x + 13.5, cy + 4.0)).line_to((x + 9.5, cy + 1.5)).close();
            cv.draw_path(&b.detach(), &kit::paint(rgba(0x6fb5ff, 1.0)));
        }
        TopKind::Focus => { circle(cv, x + 7.0, cy, 5.0, rgba(0xff7a59, 1.0)); }
        TopKind::None | TopKind::Stats => {}
    }
}

/// A shelf entry is a full path (dropped) or a bare name (sample): show the file name.
pub fn shelf_name(p: &str) -> &str { p.rsplit(['\\', '/']).next().unwrap_or(p) }
