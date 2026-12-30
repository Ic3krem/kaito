//! The full menu window (Slint): which pages show, where it opens, when it closes. The window itself is in `ui`.
pub mod ai;
pub mod board;
pub mod brain;
#[cfg(target_os = "macos")]
mod mac;
pub mod ui;
#[cfg(windows)]
mod win;

pub use ai::{agent_form_fields, validate_agent, AgentRow, Field, KeyRow, ProjectRow, SkillRow};

use crate::calendar::{iso_ms, local_ms, ms_iso, next_card, wall_ms, CalEvent, NextCard};
use crate::signals::MediaSession;
use crate::ink::Edge;
use crate::notch::RectF;
use crate::ui::{island::Island, sample::Task};

/// The window opens at this share of the screen's work area, from 880 × 560 up to 1280 × 820; the user can take it from
/// 600 × 400 (ui/menu.slint) to the full screen.
const SHARE: (f32, f32) = (0.6, 0.7);
const FROM: (f32, f32) = (880.0, 560.0);
const TO: (f32, f32) = (1280.0, 820.0);
/// Gap between the island and the menu, and the menu and the work-area border.
const GAP: f32 = 12.0;
const MARGIN: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page { Home, Chat, Media, Controls, Calendar, Tasks, Team, Skills, Sessions, Brain, Connections, Automations, Scheduler, Settings }

impl Page {
    pub const ALL: [Page; 14] = [Page::Home, Page::Media, Page::Controls, Page::Calendar, Page::Tasks, Page::Chat,
        Page::Team, Page::Skills, Page::Sessions, Page::Brain, Page::Connections, Page::Automations, Page::Scheduler, Page::Settings];

    pub fn id(self) -> &'static str {
        match self {
            Page::Home => "home", Page::Chat => "chat", Page::Media => "media", Page::Controls => "controls", Page::Calendar => "calendar",
            Page::Tasks => "tasks", Page::Connections => "connections", Page::Brain => "brain", Page::Team => "team",
            Page::Skills => "skills", Page::Sessions => "sessions",
            Page::Automations => "automations", Page::Scheduler => "scheduler", Page::Settings => "settings",
        }
    }

    pub fn from_id(id: &str) -> Option<Page> { Page::ALL.into_iter().find(|p| p.id() == id) }

    /// Pages that only exist while the AI layer is on.
    pub fn ai(self) -> bool { matches!(self, Page::Chat | Page::Team | Page::Skills | Page::Sessions | Page::Brain | Page::Connections | Page::Automations | Page::Scheduler) }

    /// Sample-only pages, hidden until they are built.
    pub fn preview(self) -> bool { matches!(self, Page::Automations | Page::Scheduler) || (matches!(self, Page::Team | Page::Skills | Page::Sessions | Page::Brain) && !crate::AGENTS_READY) }
}

/// Sidebar order (artifact renderNav): base pages, the AI group when on, Settings last.
pub fn visible_pages(ai: bool) -> Vec<Page> {
    Page::ALL.into_iter().filter(|p| (ai || !p.ai()) && !p.preview()).collect()
}

/// A page that is gone (AI switched off) falls back to Home, as the artifact's go().
pub fn resolve(page: Page, ai: bool) -> Page { if page.ai() && !ai || page.preview() { Page::Home } else { page } }

/// Sized for the screen, centred along the island's edge, beside it (never over it), inside the work area.
/// A work area smaller than the menu shrinks the menu.
pub fn menu_rect(island: RectF, work: RectF, edge: Edge) -> RectF {
    let w = (work.w * SHARE.0).clamp(FROM.0, TO.0).min(work.w - 2.0 * MARGIN);
    let h = (work.h * SHARE.1).clamp(FROM.1, TO.1).min(work.h - 2.0 * MARGIN);
    let (cx, cy) = (island.x + island.w / 2.0, island.y + island.h / 2.0);
    let (x, y) = match edge {
        Edge::Top => (cx - w / 2.0, island.y + island.h + GAP),
        Edge::Bottom => (cx - w / 2.0, island.y - GAP - h),
        Edge::Left => (island.x + island.w + GAP, cy - h / 2.0),
        Edge::Right => (island.x - GAP - w, cy - h / 2.0),
    };
    let clamp = |v: f32, lo: f32, hi: f32| v.max(lo).min(hi.max(lo));
    RectF {
        x: clamp(x, work.x + MARGIN, work.x + work.w - MARGIN - w),
        y: clamp(y, work.y + MARGIN, work.y + work.h - MARGIN - h),
        w, h,
    }
}

/// One kanban card; `idx` is its index in the island's task list.
#[derive(Clone, Debug, PartialEq)]
pub struct Card { pub idx: usize, pub title: String, pub tag: String, pub due: String }

/// What the menu shows, taken from the island after every change.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct View {
    /// Kaito sits around a camera notch.
    pub camera: bool,
    pub ai: bool,
    pub offline: bool,
    pub columns: [Vec<Card>; 3],
    pub due_today: usize,
    /// "Thursday, December 10"
    pub date: String,
    pub next: Option<NextCard>,
    pub week: Week,
    pub media: Media,
    /// The island's approval queue (id, who, what) and agent jobs (name, status, busy).
    pub approvals: Vec<(String, String, String)>,
    pub jobs: Vec<(String, String, bool)>,
    /// Claude Code and Codex sessions (name, tool, status, state).
    pub ai_sessions: Vec<(String, String, String, String)>,
    /// AI plan limits and the wall clock (Unix ms) their ages are measured against.
    pub limits: Vec<crate::limits::AiLimit>,
    pub now_ms: i64,
    /// The notch's Pomodoro while it runs: (focus, not break; seconds left).
    pub pomo: Option<(bool, u32)>,
    /// kaito-agents' agents and projects, and which API keys kaito-core holds.
    pub agents: Vec<AgentRow>,
    pub projects: Vec<ProjectRow>,
    pub keys: Vec<KeyRow>,
    /// The workflow API (agents/api.mjs): its keys and where it listens.
    pub api_keys: Vec<ai::ApiKeyRow>,
    pub api_status: String,
    pub api_address: String,
    /// Kaito's suggested team (Simple), not the owner's own list; the starter skills; the agents' board.
    pub team_simple: bool,
    pub skills: Vec<SkillRow>,
    pub board: [Vec<board::Card>; 5],
}

/// The Media page and the Sound card. `sessions` has one chip per app Windows lists.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub pos_s: u32,
    pub len_s: u32,
    pub playing: bool,
    pub vol: u8,
    pub outputs: Vec<String>,
    pub output: usize,
    pub sessions: Vec<MediaSession>,
    pub live: bool,
    /// Kaito cannot read what plays on this system version.
    pub off: bool,
}

/// One timed event in the week grid: hours from the grid's first hour, and its slot among overlapping events.
#[derive(Clone, Debug, PartialEq)]
pub struct WeekEv { pub id: String, pub day: usize, pub top: f32, pub len: f32, pub col: usize, pub cols: usize, pub title: String, pub time: String, pub kind: &'static str, pub local: bool }

/// Monday to Sunday of the picked week (local). `first_h..last_h` is the visible part of the day.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Week {
    /// Local midnight of Monday, in `local_ms` terms.
    pub monday: i64,
    pub days: Vec<String>,
    /// None: another week.
    pub today: Option<usize>,
    /// The picked day.
    pub sel: usize,
    pub first_h: u32,
    pub last_h: u32,
    pub events: Vec<WeekEv>,
    pub all_day: Vec<WeekEv>,
    /// Hours from `first_h`, when now is inside the grid.
    pub now: Option<f32>,
}

const DAY: i64 = 86_400_000;

impl Week {
    /// "Dec 28 – Jan 3"
    pub fn span(&self) -> String {
        let at = |d: i64| { let (_, m, day) = crate::calendar::ymd(d); (&MO_LONG[(m - 1).clamp(0, 11) as usize][..3], day) };
        let (a, b) = (at(self.monday.div_euclid(DAY)), at(self.monday.div_euclid(DAY) + 6));
        if a.0 == b.0 { format!("{} {} – {}", a.0, a.1, b.1) } else { format!("{} {} – {} {}", a.0, a.1, b.0, b.1) }
    }
}
const WD: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const WD_LONG: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MO_LONG: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// Day number since 1970 → 0 = Monday (1970-01-01 was a Thursday).
fn weekday(day: i64) -> usize { (day + 3).rem_euclid(7) as usize }

/// Lengths offered by the Add event form; None = all day.
pub const LENGTHS: [(&str, Option<i64>); 7] = [("15 min", Some(15)), ("30 min", Some(30)), ("45 min", Some(45)), ("1 h", Some(60)), ("1 h 30", Some(90)), ("2 h", Some(120)), ("All day", None)];

/// "9", "9:30", "09:30", "930", "2:15 pm" → minutes after midnight.
pub fn parse_time(s: &str) -> Option<i64> {
    let s = s.trim().to_ascii_lowercase();
    if !s.is_ascii() { return None; } // it is cut by bytes below
    let (s, pm) = match s.strip_suffix("pm").or_else(|| s.strip_suffix("p")) {
        Some(r) => (r.trim().to_string(), Some(true)),
        None => match s.strip_suffix("am").or_else(|| s.strip_suffix("a")) { Some(r) => (r.trim().to_string(), Some(false)), None => (s, None) },
    };
    let (h, m) = match s.split_once(':') {
        Some((h, m)) if m.len() == 2 => (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?),
        None if s.len() <= 2 => (s.parse().ok()?, 0),
        None if s.len() <= 4 => (s[..s.len() - 2].parse().ok()?, s[s.len() - 2..].parse().ok()?),
        _ => return None,
    };
    let h = match pm { Some(_) if !(1..=12).contains(&h) => return None, Some(true) => h % 12 + 12, Some(false) => h % 12, None => h };
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// The Add event form → (start, end, all day) in local ms. `monday` = Week::monday.
pub fn event_span(monday: i64, day: usize, time: &str, length: usize) -> Result<(i64, i64, bool), &'static str> {
    let day0 = monday + day.min(6) as i64 * DAY;
    match LENGTHS.get(length).ok_or("Pick a length")?.1 {
        None => Ok((day0, day0 + DAY, true)),
        Some(min) => {
            let t = parse_time(time).ok_or("Write the start like 9:30 or 2 pm")?;
            Ok((day0 + t * 60_000, day0 + (t + min) * 60_000, false))
        }
    }
}

pub fn hm(local: i64) -> String { let m = local.rem_euclid(DAY) / 60_000; format!("{}:{:02}", m / 60, m % 60) }

/// An event is drawn at least 20 px high (calendar.slint, 36 px an hour), so it takes up this long beside the next one.
const MIN_SHOWN: i64 = 35 * 60_000;

/// The grid of the week that has the local day number `sel`. `now_local` is local ms, `local` maps Unix ms to local ms.
pub fn week(events: &[CalEvent], now_local: i64, sel: i64, local: impl Fn(i64) -> i64) -> Week {
    let today_day = now_local.div_euclid(DAY);
    let monday = (sel - weekday(sel) as i64) * DAY;
    let today = usize::try_from(today_day - monday / DAY).ok().filter(|d| *d < 7);
    let days = (0..7).map(|i| format!("{} {}", WD[i], ms_iso(monday + i as i64 * DAY)[8..10].trim_start_matches('0'))).collect();
    let (mut first_h, mut last_h) = (8u32, 18u32);
    let mut timed: Vec<(usize, i64, i64, &CalEvent)> = Vec::new();
    let mut all_day = Vec::new();
    for e in events {
        if e.all_day {
            let kind = match e.provider.as_str() { "microsoft" => "m", "google" => "g", "local" => "l", _ => "i" };
            let (first, last) = crate::calendar::event_days(e, &local);
            for day in (first - monday / DAY).max(0)..=(last - monday / DAY).min(6) {
                all_day.push(WeekEv { id: e.id.clone(), day: day as usize, top: 0.0, len: 0.0, col: 0, cols: 1, title: e.title.clone(), time: String::new(), kind, local: e.provider == "local" });
            }
            continue;
        }
        let (s, en) = (local(e.start), local(e.end));
        let day = (s - monday).div_euclid(DAY);
        if !(0..7).contains(&day) { continue; }
        // ponytail: an event past midnight is cut at the end of its first day
        let (sm, em) = (s - monday - day * DAY, (en - monday - day * DAY).min(DAY).max(s - monday - day * DAY + 15 * 60_000));
        first_h = first_h.min((sm / 3_600_000) as u32);
        last_h = last_h.max(((em + 3_599_999) / 3_600_000) as u32);
        timed.push((day as usize, sm, em, e));
    }
    timed.sort_by_key(|t| (t.0, t.1, -(t.2)));
    let mut out: Vec<WeekEv> = Vec::new();
    // overlapping events share the day's width: greedy columns per cluster
    let mut cluster: Vec<usize> = Vec::new();
    let mut ends: Vec<i64> = Vec::new();
    let mut cluster_end = i64::MIN;
    let mut cluster_day = usize::MAX;
    let close = |out: &mut Vec<WeekEv>, cluster: &mut Vec<usize>, ends: &mut Vec<i64>| {
        for &i in cluster.iter() { out[i].cols = ends.len(); }
        cluster.clear();
        ends.clear();
    };
    for (day, sm, em, e) in timed {
        if day != cluster_day || sm >= cluster_end { close(&mut out, &mut cluster, &mut ends); cluster_end = i64::MIN; cluster_day = day; }
        let col = ends.iter().position(|&x| x <= sm).unwrap_or(ends.len());
        let shown = em.max(sm + MIN_SHOWN);
        if col == ends.len() { ends.push(shown) } else { ends[col] = shown }
        cluster_end = cluster_end.max(shown);
        cluster.push(out.len());
        let h = |m: i64| m as f32 / 3_600_000.0 - first_h as f32;
        out.push(WeekEv { id: e.id.clone(), day, top: h(sm), len: (em - sm) as f32 / 3_600_000.0, col, cols: 1, title: e.title.clone(), time: hm(sm), kind: match e.provider.as_str() { "microsoft" => "m", "google" => "g", "local" => "l", _ => "i" }, local: e.provider == "local" });
    }
    close(&mut out, &mut cluster, &mut ends);
    let into_day = now_local.rem_euclid(DAY) as f32 / 3_600_000.0;
    Week { monday, days, today, sel: weekday(sel), first_h, last_h, events: out, all_day, now: (today.is_some() && into_day >= first_h as f32 && into_day < last_h as f32).then(|| into_day - first_h as f32) }
}

pub const COLUMNS: [(&str, &str); 3] = [("todo", "To do"), ("doing", "Doing"), ("done", "Done")];

/// One AI connections row, ready for the page. `bars` = (label, pct, "resets in …").
#[derive(Clone, Debug, PartialEq)]
pub struct ConnRow { pub id: String, pub name: String, pub plan: String, pub status: String, pub note: String, pub meta: String, pub busy: bool, pub bars: Vec<(String, u8, String)> }

/// `pending`: id → the `at` it had when Reconnect was pressed; the row is busy until a newer read arrives.
pub fn conn_rows(v: &View, pending: &std::collections::HashMap<String, i64>) -> Vec<ConnRow> {
    use crate::limits::{age, resets_in};
    v.limits.iter().map(|l| ConnRow {
        id: l.id.clone(), name: l.name.clone(), plan: l.plan.clone(), status: l.status.clone(), note: l.note.clone(),
        meta: match l.status.as_str() {
            "ok" => format!("{} · {}", l.source, age(l.at, v.now_ms)),
            "error" => "Could not read".into(),
            _ => "Not connected".into(),
        },
        busy: pending.get(&l.id).is_some_and(|&at| l.at <= at),
        bars: l.bars.iter().map(|b| (b.label.clone(), b.pct, resets_in(b.resets, v.now_ms).unwrap_or_default())).collect(),
    }).collect()
}

/// Why the Home card has no Claude limits to show; empty when it has.
pub fn claude_note(v: &View) -> String {
    match v.limits.iter().find(|l| l.id == "claude") {
        Some(l) if !l.bars.is_empty() => String::new(),
        Some(l) if !l.note.is_empty() => l.note.clone(),
        Some(_) => "Not available".into(),
        None => "Not read yet".into(),
    }
}

/// Home's "Agents now" (name, status, dot): jobs and terminal sessions at work, the ones that need a look first. Three fit.
pub fn agents_now(v: &View) -> Vec<(String, String, &'static str)> {
    let jobs = v.jobs.iter().filter(|j| j.2 || j.1.contains("waiting")).map(|(n, t, _)| (n.clone(), t.clone(), if t.contains("waiting") { "w" } else { "ok" }));
    let sessions = v.ai_sessions.iter().filter_map(|(n, _, line, st)| Some((n.clone(), line.clone(), match st.as_str() { "waiting" => "r", "quiet" => "w", "working" => "ok", _ => return None })));
    let mut out: Vec<_> = jobs.chain(sessions).collect();
    out.sort_by_key(|x| match x.2 { "r" => 0, "w" => 1, _ => 2 });
    out.truncate(3);
    out
}

/// The Home Focus card: the notch's running Pomodoro.
pub fn focus_card(v: &View) -> (String, String) {
    match v.pomo {
        Some((focus, left)) => (format!("{}:{:02}", left / 60, left % 60), format!("{} left · Pomodoro on the notch", if focus { "Focus" } else { "Break" })),
        None => ("Off".into(), "Start a Pomodoro from the notch's Focus button".into()),
    }
}

impl View {
    pub fn of(isl: &Island) -> View {
        let today = ms_iso(local_ms(wall_ms()))[..10].to_string();
        let (wall, now_local) = (wall_ms(), local_ms(wall_ms()));
        let events = isl.events();
        let s = &isl.s;
        let t = s.tracks.get(s.mus.i).filter(|_| !isl.media_live || isl.np.is_some()); // nothing plays: no sample song
        let media = Media {
            title: t.map(|t| t.t.clone()).unwrap_or_default(),
            artist: t.map(|t| t.a.clone()).unwrap_or_default(),
            app: t.map(|t| t.app.clone()).unwrap_or_default(),
            pos_s: s.mus.pos,
            len_s: t.map_or(0, |t| t.len),
            playing: s.mus.play,
            vol: s.vol,
            outputs: s.devs.clone(),
            output: s.dev,
            sessions: if isl.media_live { isl.sessions.clone() } else {
                s.tracks.iter().enumerate().map(|(i, t)| MediaSession { app: t.app.clone(), title: t.t.clone(), playing: i == s.mus.i && s.mus.play, current: i == s.mus.i }).collect()
            },
            live: isl.media_live,
            off: isl.media_off,
        };
        let ai_sessions: Vec<_> = isl.ai_sessions.iter().flatten().map(|s| (s.name.clone(), s.tool.clone(), s.line(wall), s.state.clone())).collect();
        View {
            board: board::columns(&isl.board, &ai_sessions),
            team_simple: isl.team["mode"] == "simple", skills: ai::skill_rows(&isl.skills),
            camera: isl.camera.is_some(),
            ai: isl.ai(), offline: isl.live == Some(false), columns: task_columns(&s.tasks, &today), due_today: due_today(&s.tasks, &today),
            date: long_date(now_local),
            next: events.and_then(|e| next_card(e, wall, local_ms)),
            week: week(events.unwrap_or(&[]), now_local, isl.cal_day(), local_ms),
            media,
            approvals: s.apps.iter().map(|a| (a.id.clone().unwrap_or_default(), a.who.clone(), a.what())).collect(),
            jobs: s.agents.iter().map(|a| (a.n.clone(), a.t.clone(), a.busy)).collect(),
            ai_sessions,
            limits: isl.limits.clone(),
            now_ms: wall,
            pomo: s.pomo.run.then_some((s.pomo.focus, s.pomo.left)),
            agents: ai::agent_rows(&isl.ai_agents), projects: ai::project_rows(&isl.projects), keys: ai::key_rows(&isl.keys),
            api_keys: ai::api_key_rows(&isl.api_keys, &ai::project_rows(&isl.projects), local_ms), api_status: ai::api_status(&isl.api), api_address: ai::api_address(&isl.api),
        }
    }
}

impl View {
    /// Shows the same: all but the clock that ages are measured against.
    pub fn same(&self, o: &View) -> bool { *self == View { now_ms: self.now_ms, ..o.clone() } }
}

/// "Thursday, December 10"
pub fn long_date(local: i64) -> String {
    let iso = ms_iso(local);
    let m: usize = iso[5..7].parse().unwrap_or(1);
    format!("{}, {} {}", WD_LONG[weekday(local.div_euclid(DAY))], MO_LONG[(m - 1).min(11)], iso[8..10].trim_start_matches('0'))
}

pub fn task_columns(tasks: &[Task], today: &str) -> [Vec<Card>; 3] {
    let mut cols: [Vec<Card>; 3] = Default::default();
    for (idx, t) in tasks.iter().enumerate() {
        let c = if t.d { 2 } else if t.doing { 1 } else { 0 };
        cols[c].push(Card { idx, title: t.t.clone(), tag: t.tag.clone(), due: t.due.as_deref().map(|d| due_label(d, today)).unwrap_or_default() });
    }
    cols
}

pub fn due_today(tasks: &[Task], today: &str) -> usize { tasks.iter().filter(|t| !t.d && t.due.as_deref() == Some(today)).count() }

/// "Today", "Tomorrow", a weekday within the week ahead, else "Dec 8" (also for overdue days).
pub fn due_label(due: &str, today: &str) -> String {
    let day = |d: &str| iso_ms(&format!("{d}T00:00:00Z")).map(|ms| ms.div_euclid(86_400_000));
    let (Some(d), Some(t)) = (day(due), day(today)) else { return due.to_string() };
    const WD: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"]; // 1970-01-01 was a Thursday
    const MO: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    match d - t {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        2..=6 => WD[d.rem_euclid(7) as usize].into(),
        _ => {
            let m: usize = due[5..7].parse().unwrap_or(1);
            format!("{} {}", MO[(m - 1).min(11)], due[8..10].trim_start_matches('0'))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORK: RectF = RectF { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 };

    #[test]
    fn nav_ai_off_hides_ai_pages() {
        assert_eq!(visible_pages(false), [Page::Home, Page::Media, Page::Controls, Page::Calendar, Page::Tasks, Page::Settings]);
        assert_eq!(resolve(Page::Sessions, false), Page::Home);
    }

    #[test]
    fn nav_ai_on_shows_ai_pages() {
        let v = visible_pages(true);
        assert_eq!(v.len(), 12, "automations and scheduler are not built yet");
        assert_eq!(v[5..], [Page::Chat, Page::Team, Page::Skills, Page::Sessions, Page::Brain, Page::Connections, Page::Settings]);
        assert_eq!(resolve(Page::Team, true), Page::Team);
        assert_eq!(resolve(Page::Scheduler, true), Page::Home);
        assert!(Page::ALL.iter().all(|p| Page::from_id(p.id()) == Some(*p)));
    }

    #[test]
    fn menu_rect_top_edge_below_island() {
        let isl = RectF { x: 680.0, y: 0.0, w: 560.0, h: 180.0 };
        let r = menu_rect(isl, WORK, Edge::Top);
        assert_eq!((r.x, r.y, r.w, r.h), (384.0, 192.0, 1152.0, 728.0));
    }

    #[test]
    fn menu_rect_left_edge_beside_island() {
        let isl = RectF { x: 0.0, y: 400.0, w: 44.0, h: 26.0 };
        let r = menu_rect(isl, WORK, Edge::Left);
        assert_eq!(r.x, 56.0);
        assert!(r.y >= 8.0 && r.y + r.h <= 1032.0);
        assert_eq!(r.y, 400.0 + 13.0 - 364.0);
        let isl = RectF { x: 1876.0, y: 500.0, w: 44.0, h: 26.0 };
        let r = menu_rect(isl, WORK, Edge::Right);
        assert_eq!(r.x + r.w, 1876.0 - 12.0);
    }

    #[test]
    fn menu_rect_clamped_to_work_area() {
        // island near the right end of the top edge: slides left, stays below the island
        let r = menu_rect(RectF { x: 1800.0, y: 0.0, w: 110.0, h: 36.0 }, WORK, Edge::Top);
        assert_eq!((r.x, r.y), (1920.0 - 8.0 - 1152.0, 48.0));
        // bottom edge above a 40 px taskbar: work area ends at 1040
        let r = menu_rect(RectF { x: 900.0, y: 1004.0, w: 120.0, h: 36.0 }, WORK, Edge::Bottom);
        assert_eq!(r.y + r.h, 1004.0 - 12.0);
        // tiny screen: the menu shrinks to fit
        let r = menu_rect(RectF { x: 300.0, y: 0.0, w: 200.0, h: 36.0 }, RectF { x: 0.0, y: 0.0, w: 800.0, h: 560.0 }, Edge::Top);
        assert_eq!((r.w, r.h, r.x), (784.0, 544.0, 8.0));
        // a laptop at 150%: the old size; a 4K screen at 100%: the largest it opens at
        let at = |w: f32, h: f32| { let r = menu_rect(RectF { x: w / 2.0, y: 0.0, w: 200.0, h: 36.0 }, RectF { x: 0.0, y: 0.0, w, h }, Edge::Top); (r.w, r.h) };
        assert_eq!((at(1280.0, 680.0), at(3840.0, 2120.0)), ((880.0, 560.0), (1280.0, 820.0)));
    }

    #[test]
    fn tasks_split_into_columns_with_due_labels() {
        let t = |t: &str, d: bool, doing: bool, due: Option<&str>| Task { t: t.into(), d, doing, due: due.map(Into::into), ..Default::default() };
        let tasks = [t("a", false, false, Some("2026-12-10")), t("b", false, true, Some("2026-12-14")), t("c", true, false, Some("2026-12-10")), t("d", false, false, None)];
        let c = task_columns(&tasks, "2026-12-10");
        assert_eq!(c[0].iter().map(|c| (c.idx, c.due.as_str())).collect::<Vec<_>>(), [(0, "Today"), (3, "")]);
        assert_eq!((c[1][0].idx, c[1][0].due.as_str()), (1, "Mon"));
        assert_eq!(c[2][0].idx, 2);
        assert_eq!(due_today(&tasks, "2026-12-10"), 1, "done tasks do not count");
        assert_eq!(due_label("2026-12-11", "2026-12-10"), "Tomorrow");
        assert_eq!(due_label("2026-12-08", "2026-12-10"), "Dec 8");
        assert_eq!(due_label("2027-01-20", "2026-12-10"), "Jan 20");
    }

    fn ev(id: &str, s: &str, e: &str, provider: &str) -> CalEvent {
        CalEvent { id: id.into(), title: id.into(), start: iso_ms(s).unwrap(), end: iso_ms(e).unwrap(), all_day: false, join: None, provider: provider.into() }
    }

    #[test]
    fn calendar_week_layout_overlaps_side_by_side() {
        // Thursday 2026-12-10 12:00 "local" (identity local fn)
        let now = iso_ms("2026-12-10T12:00:00Z").unwrap();
        let evs = [
            ev("a", "2026-12-10T09:00:00Z", "2026-12-10T10:00:00Z", "local"),
            ev("b", "2026-12-10T09:30:00Z", "2026-12-10T11:00:00Z", "microsoft"),
            ev("c", "2026-12-10T10:00:00Z", "2026-12-10T10:30:00Z", "google"),
            ev("d", "2026-12-10T14:00:00Z", "2026-12-10T15:00:00Z", "local"),
            ev("e", "2026-12-07T07:00:00Z", "2026-12-07T08:00:00Z", "ics"),
            ev("x", "2026-12-14T09:00:00Z", "2026-12-14T10:00:00Z", "local"),
        ];
        let w = week(&evs, now, now / DAY, |t| t);
        assert_eq!(w.days[0], "Mon 7");
        assert_eq!((w.today, w.sel, w.first_h, w.last_h), (Some(3), 3, 7, 18));
        let next = week(&evs, now, now / DAY + 7, |t| t);
        assert_eq!((next.days[0].as_str(), next.today, next.now, next.events.len(), next.span().as_str()), ("Mon 14", None, None, 1, "Dec 14 – 20"));
        let holiday = CalEvent { all_day: true, ..ev("h", "2026-12-06T00:00:00Z", "2026-12-09T00:00:00Z", "google") };
        let west = week(&[holiday], now, now / DAY, |t| t - 5 * 3_600_000);
        assert_eq!(west.all_day.iter().map(|e| e.day).collect::<Vec<_>>(), [0, 1], "a date is not moved to local time; Sunday to Tuesday");
        let by = |id: &str| w.events.iter().find(|e| e.id == id).unwrap().clone();
        assert!(w.events.iter().all(|e| e.id != "x"), "next week is left out");
        let (a, b, c, d) = (by("a"), by("b"), by("c"), by("d"));
        assert_eq!((a.col, b.col, c.col), (0, 1, 0), "c reuses a's column once a ends");
        assert_eq!((a.cols, b.cols, c.cols, d.cols), (2, 2, 2, 1));
        assert_eq!((a.day, a.top, a.len, a.time.as_str(), a.kind, a.local), (3, 2.0, 1.0, "9:00", "l", true));
        assert_eq!((by("e").day, by("e").top), (0, 0.0));
        assert_eq!(w.now, Some(5.0));
        assert_eq!(long_date(now), "Thursday, December 10");
    }

    #[test]
    fn only_the_clock_moving_is_the_same_view() {
        let a = View { now_ms: 1, ..Default::default() };
        assert!(a.same(&View { now_ms: 66, ..Default::default() }));
        assert!(!a.same(&View { now_ms: 1, due_today: 1, ..Default::default() }));
    }

    #[test]
    fn media_page_lists_one_chip_per_session() {
        let mut isl = Island::sample();
        let v = View::of(&isl);
        assert_eq!(v.media.sessions.len(), isl.s.tracks.len(), "sample: one chip per sample track");
        assert_eq!(v.media.sessions.iter().filter(|s| s.current).count(), 1);
        let s = |app: &str, cur: bool| MediaSession { app: app.into(), title: "t".into(), playing: cur, current: cur };
        isl.apply_signal(crate::signals::Signal::Sessions(vec![s("Spotify", true), s("Chrome", false)]), 0);
        isl.apply_signal(crate::signals::Signal::Volume { level: 40, muted: false, user_change: false }, 0);
        let v = View::of(&isl);
        assert!(v.media.live);
        assert_eq!(v.media.sessions.iter().map(|s| s.app.as_str()).collect::<Vec<_>>(), ["Spotify", "Chrome"]);
        assert_eq!(v.media.vol, 40);
        assert_eq!(v.media.title, "", "nothing plays: no sample song");
    }

    #[test]
    fn add_event_form_parses_times() {
        assert_eq!(parse_time("9"), Some(540));
        assert_eq!(parse_time("09:30"), Some(570));
        assert_eq!(parse_time("930"), Some(570));
        assert_eq!(parse_time("2:15 pm"), Some(14 * 60 + 15));
        assert_eq!(parse_time("12am"), Some(0));
        assert_eq!(parse_time("12 pm"), Some(720));
        for bad in ["", "24:00", "9:7", "13pm", "abc", "12345"] { assert_eq!(parse_time(bad), None, "{bad}"); }
        let mon = iso_ms("2026-12-07T00:00:00Z").unwrap();
        assert_eq!(event_span(mon, 3, "9:30", 1), Ok((mon + 3 * DAY + 570 * 60_000, mon + 3 * DAY + 600 * 60_000, false)));
        assert_eq!(event_span(mon, 6, "", 6), Ok((mon + 6 * DAY, mon + 7 * DAY, true)));
        assert!(event_span(mon, 0, "later", 0).is_err());
    }

    #[test]
    fn focus_card_shows_the_running_pomodoro() {
        assert_eq!(focus_card(&View { pomo: Some((true, 18 * 60 + 5)), ..Default::default() }).0, "18:05");
        assert!(focus_card(&View { pomo: Some((false, 60)), ..Default::default() }).1.starts_with("Break"));
        assert_eq!(focus_card(&View::default()).0, "Off");
    }

    #[test]
    fn conn_rows_say_why_and_track_reconnects() {
        let now = 10_000_000;
        let v = View { now_ms: now, limits: crate::limits::parse(&serde_json::json!([
            {"id":"claude","name":"Claude","plan":"Team","status":"ok","source":"Claude Code","at":now - 120_000,"bars":[{"label":"5-hour","pct":21,"resets":now + 45 * 60_000}]},
            {"id":"codex","name":"Codex","status":"error","note":"Could not read limits (timed out).","at":now,"bars":[]},
            {"id":"antigravity","name":"Antigravity","status":"off","note":"Not running.","at":now,"bars":[]}
        ])), ..Default::default() };
        let mut pending = std::collections::HashMap::new();
        pending.insert("claude".to_string(), now - 120_000);
        let r = conn_rows(&v, &pending);
        assert_eq!(r[0].meta, "Claude Code · 2 min ago");
        assert_eq!(r[0].bars, vec![("5-hour".to_string(), 21, "resets in 45 min".to_string())]);
        assert!(r[0].busy, "no newer read yet");
        assert_eq!((r[1].meta.as_str(), r[1].busy), ("Could not read", false));
        assert_eq!(r[2].meta, "Not connected");
        pending.insert("claude".to_string(), now - 200_000);
        assert!(!conn_rows(&v, &pending)[0].busy, "a newer read arrived");
        assert_eq!(claude_note(&v), "", "it has bars");
        assert_eq!(claude_note(&View::default()), "Not read yet");
    }

    #[test]
    fn agents_now_puts_what_needs_a_look_first() {
        let ses = |n: &str, st: &str| (n.to_string(), "Claude".to_string(), format!("{n} line"), st.to_string());
        let v = View { jobs: vec![("Build".into(), "Running".into(), true), ("Old".into(), "Finished".into(), false)],
            ai_sessions: vec![ses("fix", "working"), ses("site", "done"), ses("report", "quiet"), ses("ask", "waiting")], ..Default::default() };
        assert_eq!(agents_now(&v).iter().map(|x| (x.0.as_str(), x.2)).collect::<Vec<_>>(), [("ask", "r"), ("report", "w"), ("Build", "ok")], "finished work is left out, three at most");
        assert!(agents_now(&View::default()).is_empty());
    }

    #[test]
    fn short_events_do_not_cover_the_next_one() {
        let now = iso_ms("2026-12-10T12:00:00Z").unwrap();
        let w = week(&[ev("a", "2026-12-10T09:00:00Z", "2026-12-10T09:15:00Z", "local"), ev("b", "2026-12-10T09:15:00Z", "2026-12-10T10:00:00Z", "local"), ev("c", "2026-12-10T10:00:00Z", "2026-12-10T11:00:00Z", "local")], now, now / DAY, |t| t);
        assert_eq!(w.events.iter().map(|e| (e.col, e.cols)).collect::<Vec<_>>(), [(0, 2), (1, 2), (0, 1)]);
    }
}
