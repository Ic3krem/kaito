//! Kaito's window (Slint): an ordinary window, built on open, dropped on close (memory goes back to the notch-only baseline).
//! The Chat page is a web view (crate::chat) laid over the part right of the sidebar, made when that page first shows.
use super::{event_span, resolve, visible_pages, Page, View, COLUMNS, LENGTHS};
use crate::notch::RectF;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, rc::Rc, time::{Duration, Instant}};
#[cfg(windows)]
use super::win as sys;
#[cfg(target_os = "macos")]
use super::mac as sys;

slint::include_modules!();

const POLL: Duration = Duration::from_millis(250);

struct Open { stale: bool, filled: Instant,
    win: MenuWindow,
    _poll: slint::Timer,
    stats: crate::system::Sampler,
    stats_at: Option<Instant>,
    tiles_at: Option<Instant>,
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
    static PAGE: std::cell::Cell<Page> = const { std::cell::Cell::new(Page::Home) };
    static VIEW: RefCell<Option<View>> = const { RefCell::new(None) };
    /// What the chat page is opened for: (text to send, chat to show).
    static ASK: RefCell<Option<(String, Option<String>)>> = const { RefCell::new(None) };
    /// Where the window was when not full size (px position, px size), for the next time it opens.
    static LAST: std::cell::Cell<Option<(slint::PhysicalPosition, slint::PhysicalSize)>> = const { std::cell::Cell::new(None) };
    /// It was full size when it closed; LAST is then where it goes back to.
    static FULL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static UPDATE: RefCell<crate::update::State> = const { RefCell::new(crate::update::State::Idle) };
}

/// Hooks into the host, so this module does not depend on it (set once by `host::run`).
pub struct Hooks {
    pub set_ai: Box<dyn Fn(bool)>,
    /// (title, start, end, all day, join link) in local ms; Err = text for the form.
    pub add_event: Box<dyn Fn(String, i64, i64, bool, String) -> Result<(), String>>,
    pub remove_event: Box<dyn Fn(String)>,
    /// Weeks to move the calendar by; 0 = back to today.
    pub move_week: Box<dyn Fn(i32)>,
    pub media: Box<dyn Fn(crate::ui::island::Hit)>,
    pub set_volume: Box<dyn Fn(u8)>,
    pub set_output: Box<dyn Fn(usize)>,
    /// Approve (true) or deny the first waiting request.
    pub decide: Box<dyn Fn(&str, bool)>,
    /// Read one AI source again (Some(id)) or all that are stale (None).
    pub refresh_limits: Box<dyn Fn(Option<String>)>,
    pub add_task: Box<dyn Fn(String)>,
    pub move_task: Box<dyn Fn(usize, String)>,
    /// A request to kaito-core / kaito-agents (agents, projects and keys saves, removals and lists).
    pub core: Box<dyn Fn(&str, serde_json::Value)>,
    /// Settings page: (key, value) -> applied and saved, or text for the toast. Keys: startup, quit, ics, github, longPress, edge, game.
    pub setting: Box<dyn Fn(&str, serde_json::Value) -> Result<(), String>>,
    /// Controls page tools: screenshot, record, colour, bt-settings. Err = text for the toast.
    pub tool: Box<dyn Fn(&str) -> Result<(), String>>,
}
// Reconnects in flight: id -> (the row's `at` when pressed, when pressed). Busy until a newer read or 45 s.
thread_local! { static PENDING: RefCell<std::collections::HashMap<String, (i64, Instant)>> = RefCell::new(Default::default()); }
thread_local! { static HOOKS: RefCell<Option<Rc<Hooks>>> = const { RefCell::new(None) }; }

pub fn set_hooks(h: Hooks) { HOOKS.with(|x| *x.borrow_mut() = Some(Rc::new(h))); }
fn hooks() -> Option<Rc<Hooks>> { HOOKS.with(|x| x.borrow().clone()) }

pub fn is_open() -> bool { OPEN.with(|o| o.borrow().is_some()) }

/// The open window, with OPEN let go: showing, hiding or focusing a window sends messages that come straight back here
/// (the notch loses the keyboard and refreshes this menu), so nothing may hold OPEN while it calls the system.
fn window() -> Option<MenuWindow> { OPEN.with(|o| o.borrow().as_ref().map(|m| m.win.clone_strong())) }

/// Opens (or raises) the menu at `rect` (DIP on the monitor whose top-left is `origin` px, at `scale`).
pub fn open(rect: RectF, origin: (i32, i32), scale: f32, view: &View) {
    VIEW.with(|v| *v.borrow_mut() = Some(view.clone()));
    if let Some(win) = window() {
        refresh(view);
        win.window().set_minimized(false);
        sys::front(&win);
        show_chat();
        return;
    }
    let t0 = Instant::now();
    let Ok(win) = MenuWindow::new() else { eprintln!("menu: window failed"); return };
    win.set_version(env!("CARGO_PKG_VERSION").into());
    win.set_offline_text(crate::core_client::OFFLINE_TEXT.into());
    show_update(&win);
    match LAST.with(|l| l.get()).filter(|(p, s)| sys::on_screen(*p, *s)) {
        Some((p, s)) => { win.window().set_position(p); win.window().set_size(s); }
        None => {
            win.window().set_position(slint::PhysicalPosition::new(origin.0 + (rect.x * scale) as i32, origin.1 + (rect.y * scale) as i32));
            win.window().set_size(slint::LogicalSize::new(rect.w, rect.h));
        }
    }
    if FULL.with(|f| f.get()) { win.window().set_maximized(true); }
    win.window().on_close_requested(|| { close_soon(); slint::CloseRequestResponse::KeepWindowShown });
    wire(&win);
    fill(&win, view, PAGE.with(|p| p.get()));
    TILES.with(|t| if let Some(t) = t.borrow().as_ref() { apply_tiles(&win, t); });
    if win.show().is_err() { eprintln!("menu: show failed"); return; }
    // ponytail: the skia-software renderer has no rendering notifier; the first loop pass after show (which paints) stands in
    slint::Timer::single_shot(Duration::ZERO, move || eprintln!("menu: first loop pass {} ms", t0.elapsed().as_millis()));
    sys::front(&win);
    let poll = slint::Timer::default();
    poll.start(slint::TimerMode::Repeated, POLL, check);
    OPEN.with(|o| *o.borrow_mut() = Some(Open { stale: false, filled: Instant::now(), win, _poll: poll, stats: Default::default(), stats_at: None, tiles_at: None }));
    eprintln!("menu: shown in {} ms", t0.elapsed().as_millis());
    // a moment later: the web view needs the shown window's size
    slint::Timer::single_shot(Duration::ZERO, show_chat);
}

/// The next `open` shows the chat page, sends `ask` when it is not empty, and shows `chat` when given.
pub fn ask_chat(ask: String, chat: Option<String>) {
    ASK.with(|a| *a.borrow_mut() = Some((ask, chat)));
    set_page("chat");
}

/// On the chat page: the web view over the window's right part (made the first time). Elsewhere: hidden, so a half-written
/// message is still there on return. It goes with the window.
fn show_chat() {
    let Some(win) = window() else { return };
    if PAGE.with(|p| p.get()) != Page::Chat { crate::chat::hide(); return; }
    let (ask, chat) = ASK.with(|a| a.borrow_mut().take()).unwrap_or_default();
    let r = match crate::core_client::read_core_json(&crate::core_client::default_core_json()) {
        Some(core) => crate::chat::open(win.window(), chat_area(&win), &core, &ask, chat.as_deref()),
        None => Err("Kaito core is not running.".into()),
    };
    win.set_chat_note(match r { Ok(()) => "Opening the chat…".into(), Err(e) => format!("The chat could not open. {e}").into() });
}

/// Right of the sidebar, in the window's own px.
fn chat_area(win: &MenuWindow) -> crate::chat::Area {
    let (s, side) = (win.window().size(), (win.get_side_w() * win.window().scale_factor()).round() as i32);
    crate::chat::Area { x: side, y: 0, w: (s.width as i32 - side).max(1), h: (s.height as i32).max(1) }
}

/// The web view could not start: say why on its page.
pub fn chat_failed(why: &str) { if let Some(w) = window() { w.set_chat_note(why.into()); } }

/// The page the menu opens on next (or shows now, if open), by id.
pub fn set_page(id: &str) {
    let Some(p) = Page::from_id(id) else { return };
    PAGE.with(|c| c.set(p));
    if let (Some(v), Some(w)) = (VIEW.with(|v| v.borrow().clone()), window()) { fill(&w, &v, p); }
}

/// Hide now, drop on the next loop turn (a callback of the window may still be running).
pub fn close() {
    let Some(m) = OPEN.with(|o| o.borrow_mut().take()) else { return };
    let full = m.win.window().is_maximized();
    FULL.with(|f| f.set(full));
    if !full { LAST.with(|l| l.set(Some((m.win.window().position(), m.win.window().size())))); }
    crate::chat::close();
    let _ = m.win.hide();
    sys::closed();
    slint::Timer::single_shot(Duration::ZERO, move || drop(m));
}

/// New island state for an open menu.
pub fn refresh(view: &View) {
    let same = VIEW.with(|v| v.borrow_mut().replace(view.clone())).is_some_and(|old| old.same(view));
    // the notch calls this on every eye move: the same content waits for `check`, which fills at most once a second
    OPEN.with(|o| if let Some(m) = o.borrow_mut().as_mut() { m.stale = true; });
    if !same { refill(view); }
}

fn refill(view: &View) {
    let Some(win) = window() else { return };
    OPEN.with(|o| if let Some(m) = o.borrow_mut().as_mut() { (m.stale, m.filled) = (false, Instant::now()); });
    fill(&win, view, PAGE.with(|p| p.get()));
    if PAGE.with(|p| p.get()) != Page::Chat { crate::chat::hide(); } // AI went off: the page is gone
}

/// A menu window filled with `view` on `page`, not shown and not wired (look checks).
pub fn preview(view: &View, page: Page) -> Result<MenuWindow, slint::PlatformError> {
    let win = MenuWindow::new()?;
    win.set_version(env!("CARGO_PKG_VERSION").into());
    win.set_offline_text(crate::core_client::OFFLINE_TEXT.into());
    show_update(&win);
    VIEW.with(|v| *v.borrow_mut() = Some(view.clone()));
    wire_rules(&win);
    fill(&win, view, page);
    if page == Page::Brain { load_brain(&win, &super::brain::root()); }
    Ok(win)
}

/// Brain page state: the scanned notes, their graph positions, and what the search matched.
struct BrainView { root: std::path::PathBuf, graph: super::brain::Graph, pos: Vec<(f32, f32)>, hits: Vec<usize>, sel: Option<usize> }
thread_local! { static BRAIN: RefCell<Option<BrainView>> = const { RefCell::new(None) }; }
const GRAPH_BOX: f32 = 390.0;

/// Scans the brain and fills the page (only when the page opens or a note is added: the layout is O(n²)).
fn load_brain(win: &MenuWindow, root: &std::path::Path) {
    let graph = super::brain::scan(root);
    // labels are up to 110 px wide: keep dots 45 px from the sides so a label is never cut
    let pos = super::brain::layout(graph.notes.len(), &graph.edges, GRAPH_BOX - 90.0, GRAPH_BOX - 30.0, 150).into_iter().map(|(x, y)| (x + 45.0, y + 4.0)).collect();
    BRAIN.with(|b| *b.borrow_mut() = Some(BrainView { root: root.to_path_buf(), graph, pos, hits: Vec::new(), sel: None }));
    show_brain(win);
}

fn show_brain(win: &MenuWindow) {
    BRAIN.with(|b| {
        let b = b.borrow();
        let Some(b) = b.as_ref() else { return };
        let files = win.get_brain_files_view();
        let order: Vec<usize> = if files { let mut o: Vec<usize> = (0..b.graph.notes.len()).collect(); o.sort_by(|&x, &y| b.graph.notes[x].path.cmp(&b.graph.notes[y].path)); o } else { (0..b.graph.notes.len()).collect() };
        win.set_brain_nodes(ModelRc::new(VecModel::from(order.iter().map(|&i| {
            let n = &b.graph.notes[i];
            BrainNode { x: b.pos[i].0, y: b.pos[i].1, label: (if files { n.path.as_str() } else { n.name.as_str() }).into(), kind: n.kind.id().into(), hit: b.hits.contains(&i) }
        }).collect::<Vec<_>>())));
        win.set_brain_edges(b.graph.edges.iter().map(|&(i, j)| format!("M{:.1} {:.1}L{:.1} {:.1}", b.pos[i].0, b.pos[i].1, b.pos[j].0, b.pos[j].1)).collect::<String>().into());
        win.set_brain_searching(!b.hits.is_empty());
        win.set_brain_sel(b.sel.and_then(|s| order.iter().position(|&i| i == s)).map_or(-1, |i| i as i32));
        match b.sel.map(|s| &b.graph.notes[s]) {
            Some(n) => { win.set_brain_title(n.name.as_str().into()); win.set_brain_text(super::brain::note_text(&b.root, n).into()); }
            None => { win.set_brain_title(SharedString::new()); win.set_brain_text(SharedString::new()); }
        }
    });
}

/// The note under the page's row/node index `i` (Files view lists by path).
fn brain_pick(win: &MenuWindow, i: i32) -> Option<usize> {
    BRAIN.with(|b| {
        let b = b.borrow();
        let b = b.as_ref()?;
        let i = usize::try_from(i).ok()?;
        if !win.get_brain_files_view() { return (i < b.graph.notes.len()).then_some(i); }
        let mut o: Vec<usize> = (0..b.graph.notes.len()).collect();
        o.sort_by(|&x, &y| b.graph.notes[x].path.cmp(&b.graph.notes[y].path));
        o.get(i).copied()
    })
}

/// The rules the agent and project editors ask Rust for (pure, so look checks get them too).
fn wire_rules(win: &MenuWindow) {
    win.on_shows(|rt, f| super::agent_form_fields(&rt).iter().any(|x| x.id() == f.as_str()));
    win.on_project_note(|m| super::ai::project_note(&m).into());
}

/// `new` as a list; the one shown stays when nothing in it changed. A new list makes its buttons again, and a click that
/// was half done on one of them is lost.
fn keep<T: Clone + PartialEq + 'static>(shown: ModelRc<T>, new: Vec<T>) -> ModelRc<T> {
    if shown.row_count() == new.len() && shown.iter().zip(&new).all(|(a, b)| a == *b) { shown } else { ModelRc::new(VecModel::from(new)) }
}

fn fill(win: &MenuWindow, v: &View, page: Page) {
    let page = resolve(page, v.ai);
    PAGE.with(|p| p.set(page));
    let item = |p: Page, group: &str| NavItem { id: p.id().into(), label: title(p).into(), icon: icon(p).into(), badge: if p == Page::Sessions { v.approvals.len() as i32 } else { 0 }, group: group.into() };
    let mut first_ai = true;
    let nav: Vec<NavItem> = visible_pages(v.ai).into_iter().filter(|p| *p != Page::Settings).map(|p| {
        let g = if p.ai() && std::mem::take(&mut first_ai) { "AI" } else { "" };
        item(p, g)
    }).collect();
    win.set_nav(keep(win.get_nav(), nav));
    win.set_settings_item(item(Page::Settings, ""));
    win.set_ai(v.ai);
    win.set_page(page.id().into());
    win.set_page_title(title(page).into());
    win.set_page_action(if page == Page::Tasks { format!("{} due today", v.due_today).into() } else if page == Page::Home { v.date.as_str().into() } else if page == Page::Calendar { v.week.span().into() } else { SharedString::new() });
    win.set_offline(v.offline);
    let cols: Vec<TaskColumn> = COLUMNS.iter().zip(&v.columns).enumerate().map(|(i, ((key, name), cards))| TaskColumn {
        key: (*key).into(),
        name: (*name).into(),
        items: keep(win.get_task_columns().row_data(i).map(|c| c.items).unwrap_or_default(), cards.iter().map(|c| TaskRow { idx: c.idx as i32, title: c.title.as_str().into(), tag: c.tag.as_str().into(), due: c.due.as_str().into() }).collect()),
    }).collect();
    win.set_task_columns(keep(win.get_task_columns(), cols));
    win.set_due_today(v.due_today as i32);
    win.set_doing_count(v.columns[1].len() as i32);
    win.set_done_count(v.columns[2].len() as i32);
    match &v.next {
        Some(n) => {
            win.set_next_title(n.title.as_str().into());
            win.set_next_note(format!("{} · {}{}", n.range, n.source, if n.join.is_some() { " · Join from the notch" } else { "" }).into());
        }
        None => {
            win.set_next_title("No more meetings".into());
            win.set_next_note("Add one on the Calendar page.".into());
        }
    }
    let w = &v.week;
    let ev = |e: &super::WeekEv| WeekEvent { id: e.id.as_str().into(), day: e.day as i32, top: e.top, len: e.len, col: e.col as i32, cols: e.cols as i32, title: e.title.as_str().into(), time: e.time.as_str().into(), kind: e.kind.into(), local: e.local };
    win.set_week_days(keep(win.get_week_days(), w.days.iter().map(|d| SharedString::from(d.as_str())).collect::<Vec<_>>()));
    win.set_week_today(w.today.map_or(-1, |d| d as i32));
    win.set_week_sel(w.sel as i32);
    win.set_first_hour(w.first_h as i32);
    win.set_hours((w.last_h - w.first_h) as i32);
    win.set_week_events(keep(win.get_week_events(), w.events.iter().map(ev).collect::<Vec<_>>()));
    win.set_all_day(keep(win.get_all_day(), w.all_day.iter().map(ev).collect::<Vec<_>>()));
    win.set_now_line(w.now.unwrap_or(-1.0));
    win.set_lengths(keep(win.get_lengths(), LENGTHS.iter().map(|l| SharedString::from(l.0)).collect::<Vec<_>>()));
    win.set_can_add(!v.offline);
    let m = &v.media;
    let mmss = |s: u32| format!("{}:{:02}", s / 60, s % 60);
    win.set_m_off(m.off);
    win.set_m_title(m.title.as_str().into());
    win.set_m_artist(m.artist.as_str().into());
    win.set_m_app(m.app.as_str().into());
    win.set_m_pos(mmss(m.pos_s).into());
    win.set_m_len(mmss(m.len_s).into());
    win.set_m_progress(if m.len_s > 0 { m.pos_s as f32 / m.len_s as f32 } else { 0.0 });
    win.set_m_playing(m.playing);
    win.set_sessions(keep(win.get_sessions(), m.sessions.iter().map(|s| SessionChip { app: s.app.as_str().into(), title: s.title.as_str().into(), playing: s.playing, current: s.current }).collect::<Vec<_>>()));
    win.set_volume(m.vol as i32);
    win.set_outputs(keep(win.get_outputs(), m.outputs.iter().map(|o| SharedString::from(o.as_str())).collect::<Vec<_>>()));
    win.set_output(m.output as i32);
    win.set_media_live(m.live);
    let pending = PENDING.with(|p| { let mut p = p.borrow_mut(); p.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(45)); p.iter().map(|(k, (at, _))| (k.clone(), *at)).collect() });
    let conns: Vec<Conn> = super::conn_rows(v, &pending).into_iter().enumerate().map(|(i, r)| Conn {
        id: r.id.into(), name: r.name.into(), plan: r.plan.into(), status: r.status.into(), note: r.note.into(), meta: r.meta.into(), busy: r.busy,
        bars: keep(win.get_conns().row_data(i).map(|c| c.bars).unwrap_or_default(), r.bars.into_iter().map(|(l, p, n)| ConnBar { label: l.into(), pct: p as i32, note: n.into() }).collect()),
    }).collect();
    win.set_conns(keep(win.get_conns(), conns));
    win.set_claude_bars(win.get_conns().iter().find(|c| c.id == "claude").map(|c| c.bars).unwrap_or_default());
    win.set_claude_note(super::claude_note(v).into());
    win.set_agents_now(keep(win.get_agents_now(), super::agents_now(v).into_iter().map(|(n, st, dot)| Job { name: n.into(), who: "".into(), status: st.into(), dot: dot.into() }).collect()));
    let (big, note) = crate::menu::focus_card(v);
    win.set_focus_big(big.into());
    win.set_focus_note(note.into());
    let prefs = crate::settings_local::path();
    win.set_s_startup(crate::system::startup::enabled());
    win.set_s_camera(v.camera);
    win.set_s_sounds(crate::settings_local::sounds(&prefs));
    win.set_s_auto_update(crate::settings_local::auto_update(&prefs));
    win.set_s_eyes(crate::settings_local::camera_eyes(&prefs));
    win.set_s_github(crate::settings_local::github(&prefs).unwrap_or_default().into());
    win.set_s_press(match crate::settings_local::long_press(&prefs) { None => 2, Some(ms) if ms >= 800 => 1, _ => 0 });
    win.set_s_edge(crate::settings_local::edge(&prefs).and_then(|e| crate::settings_local::EDGES.iter().position(|(x, _)| *x == e)).unwrap_or(0) as i32);
    win.set_s_game(i32::from(crate::settings_local::game(&prefs) == crate::notch::GameMode::Stats));
    win.set_ai_agents(keep(win.get_ai_agents(), v.agents.iter().map(|a| AgentForm { id: a.id.as_str().into(), name: a.name.as_str().into(), slug: a.slug.as_str().into(), good_at: a.good_at.as_str().into(),
        runtime: a.runtime.as_str().into(), provider: a.provider.as_str().into(), model: a.model.as_str().into(), auth: a.auth.as_str().into(),
        instructions: a.instructions.as_str().into(), tools: a.tools.as_str().into(), mode: a.mode.as_str().into(), label: a.label.as_str().into(), note: a.note.as_str().into(), standin: a.standin }).collect::<Vec<_>>()));
    win.set_team_simple(v.team_simple);
    win.set_skills(keep(win.get_skills(), v.skills.iter().map(|k| SkillUi { id: k.id.as_str().into(), name: k.name.as_str().into(), about: k.about.as_str().into(), from: k.from.as_str().into(), on: k.on, url: k.url.as_str().into() }).collect::<Vec<_>>()));
    win.set_board(keep(win.get_board(), super::board::COLUMNS.iter().zip(&v.board).enumerate().map(|(i, (name, cards))| BoardColumn { name: (*name).into(),
        items: keep(win.get_board().row_data(i).map(|c| c.items).unwrap_or_default(), cards.iter().map(|c| BoardCard { id: c.id.as_str().into(), chat: c.chat.as_str().into(), title: c.title.as_str().into(), who: c.who.as_str().into(), line: c.line.as_str().into(), dot: c.dot.into() }).collect()) }).collect::<Vec<_>>()));
    let has = |p: &super::ProjectRow, c: &str| p.approve.iter().any(|x| x == c);
    win.set_projects(keep(win.get_projects(), v.projects.iter().map(|p| ProjectForm { id: p.id.as_str().into(), name: p.name.as_str().into(), slug: p.slug.as_str().into(), folder: p.folder.as_str().into(),
        mode: p.mode.as_str().into(), edit: has(p, "edit"), command: has(p, "command"), install: has(p, "install"), git: has(p, "git"), outside: has(p, "outside"), network: has(p, "network"),
        brain: p.brain.as_str().into(), model: p.model.as_str().into() }).collect::<Vec<_>>()));
    win.set_api_keys(keep(win.get_api_keys(), v.api_keys.iter().map(|k| ApiKeyUi { id: k.id.as_str().into(), name: k.name.as_str().into(), project: k.project.as_str().into(), created: k.created.as_str().into() }).collect::<Vec<_>>()));
    win.set_api_status(v.api_status.as_str().into());
    win.set_api_address(v.api_address.as_str().into());
    win.set_project_names(keep(win.get_project_names(), v.projects.iter().map(|p| slint::SharedString::from(p.name.as_str())).collect::<Vec<_>>()));
    win.set_keys(keep(win.get_keys(), v.keys.iter().map(|k| KeyRowUi { id: k.id.into(), label: k.label.into(), set: k.set, status: k.status.into() }).collect::<Vec<_>>()));
    win.set_approvals(keep(win.get_approvals(), v.approvals.iter().map(|(id, w, c)| Approval { id: id.as_str().into(), who: w.as_str().into(), what: c.as_str().into() }).collect::<Vec<_>>()));
    win.set_ai_sessions(keep(win.get_ai_sessions(), v.ai_sessions.iter().map(|(n, t, line, st)| Job { name: n.as_str().into(), who: t.as_str().into(), status: line.as_str().into(), dot: (match st.as_str() { "waiting" => "r", "quiet" => "w", "working" => "ok", _ => "" }).into() }).collect::<Vec<_>>()));
    win.set_jobs(keep(win.get_jobs(), v.jobs.iter().map(|(n, t, busy)| Job { name: n.as_str().into(), who: "".into(), status: t.as_str().into(), dot: (if t.contains("waiting") { "w" } else if *busy { "ok" } else { "" }).into() }).collect::<Vec<_>>()));
}

fn wire(win: &MenuWindow) {
    wire_rules(win);
    let weak = win.as_weak();
    win.on_go(move |id| {
        let Some(p) = Page::from_id(&id) else { return };
        PAGE.with(|c| c.set(p));
        if p == Page::Connections { if let Some(h) = hooks() { (h.refresh_limits)(None); } }
        if let (Some(w), Some(v)) = (weak.upgrade(), VIEW.with(|v| v.borrow().clone())) {
            fill(&w, &v, p);
            if p == Page::Brain { load_brain(&w, &super::brain::root()); }
        }
        show_chat();
    });
    let weak = win.as_weak();
    win.on_resized(move || if let Some(w) = weak.upgrade() { crate::chat::place(chat_area(&w)); });
    let weak = win.as_weak();
    win.on_brain_select(move |i| {
        let Some(w) = weak.upgrade() else { return };
        let pick = brain_pick(&w, i);
        BRAIN.with(|b| if let Some(b) = b.borrow_mut().as_mut() { b.sel = pick; });
        show_brain(&w);
    });
    let weak = win.as_weak();
    win.on_brain_search(move |q| {
        BRAIN.with(|b| if let Some(b) = b.borrow_mut().as_mut() { b.hits = super::brain::search(&b.root, &b.graph, &q); });
        if let Some(w) = weak.upgrade() { show_brain(&w); }
    });
    let weak = win.as_weak();
    win.on_brain_files_toggled(move || { if let Some(w) = weak.upgrade() { show_brain(&w); } });
    let weak = win.as_weak();
    win.on_brain_edit(move || {
        let target = BRAIN.with(|b| b.borrow().as_ref().and_then(|b| b.sel.map(|s| {
            let n = &b.graph.notes[s];
            if n.kind == super::brain::Kind::Project { b.root.join(&n.path).join("spec.md") } else { b.root.join(&n.path) }
        })));
        if let (Some(t), Some(w)) = (target, weak.upgrade()) { if let Err(e) = super::brain::open(&t) { w.set_toast(e.into()); } }
    });
    let weak = win.as_weak();
    win.on_brain_new(move || {
        let Some(w) = weak.upgrade() else { return };
        let root = super::brain::root();
        match super::brain::new_note(&root) {
            Ok(p) => { let _ = super::brain::open(&p); load_brain(&w, &root); }
            Err(e) => w.set_toast(format!("Kaito could not make the note ({e}).").into()),
        }
    });
    let weak = win.as_weak();
    win.on_brain_obsidian(move || {
        let root = super::brain::root();
        // no Obsidian: the folder in Explorer instead
        let r = super::brain::open_in_obsidian(&root).or_else(|_| super::brain::open(&root));
        if let (Err(e), Some(w)) = (r, weak.upgrade()) { w.set_toast(e.into()); }
    });
    win.on_close_menu(close_soon);
    let send = |kind: &str, data: serde_json::Value| { if let Some(h) = hooks() { (h.core)(kind, data); } };
    win.on_browse(|cur| pick_folder(&cur).into());
    let weak = win.as_weak();
    win.on_open_brain(move |slug, what| {
        let r = super::brain::project_target(&super::brain::root(), &slug, &what).ok_or_else(|| "Kaito could not find that note.".to_string()).and_then(|t| super::brain::open(&t));
        if let (Err(e), Some(w)) = (r, weak.upgrade()) { w.set_toast(e.into()); }
    });
    let weak = win.as_weak();
    win.on_save_agent(move |f| {
        let a = super::AgentRow { id: f.id.into(), name: f.name.into(), slug: f.slug.into(), good_at: f.good_at.into(), runtime: f.runtime.into(), provider: f.provider.into(),
            model: f.model.into(), auth: f.auth.into(), instructions: f.instructions.into(), tools: f.tools.into(), mode: f.mode.into(), ..Default::default() };
        let all = VIEW.with(|v| v.borrow().as_ref().map(|v| v.agents.clone()).unwrap_or_default());
        if let Err(e) = super::validate_agent(&a, &all) { if let Some(w) = weak.upgrade() { w.set_agent_error(e.into()); } return false; }
        send("agents.save", super::ai::agent_json(&a));
        send("agents.list", serde_json::json!({}));
        true
    });
    let weak = win.as_weak();
    win.on_save_project(move |f| {
        let approve = [("edit", f.edit), ("command", f.command), ("install", f.install), ("git", f.git), ("outside", f.outside), ("network", f.network)]
            .into_iter().filter(|(_, on)| *on).map(|(c, _)| c.to_string()).collect();
        let p = super::ProjectRow { id: f.id.into(), name: f.name.into(), slug: f.slug.into(), folder: f.folder.into(), mode: f.mode.into(), approve, brain: f.brain.into(), model: f.model.into() };
        if let Err(e) = super::ai::validate_project(&p) { if let Some(w) = weak.upgrade() { w.set_project_error(e.into()); } return false; }
        send("projects.save", super::ai::project_json(&p));
        send("projects.list", serde_json::json!({}));
        true
    });
    win.on_remove_agent(move |id| { send("agents.remove", serde_json::json!({"id": id.as_str()})); send("agents.list", serde_json::json!({})); });
    win.on_remove_project(move |id| { send("projects.remove", serde_json::json!({"id": id.as_str()})); send("projects.list", serde_json::json!({})); });
    // workflow API keys: the reply to create carries the key once; the host copies it (host/mod.rs)
    win.on_create_api_key(move |project, name| { send("projects.keys.create", serde_json::json!({"projectId": project.as_str(), "name": name.as_str()})); send("projects.keys.list", serde_json::json!({})); });
    win.on_revoke_api_key(move |id| { send("projects.keys.revoke", serde_json::json!({"id": id.as_str()})); send("projects.keys.list", serde_json::json!({})); });
    win.on_copy_api_address(|| {
        let address = VIEW.with(|v| v.borrow().as_ref().map(|v| v.api_address.clone()).unwrap_or_default());
        crate::host::clipboard::set(&address);
        toast("Address copied");
    });
    // the key goes straight to kaito-core (Credential Manager); nothing here keeps it
    win.on_save_key(move |p, v| send("keys.set", serde_json::json!({"provider": p.as_str(), "value": v.trim()})));
    win.on_remove_key(move |p| send("keys.remove", serde_json::json!({"provider": p.as_str()})));
    win.on_set_ai(|on| { if let Some(h) = hooks() { (h.set_ai)(on); } });
    win.on_add_task(|s| { if let Some(h) = hooks() { (h.add_task)(s.to_string()); } });
    let weak = win.as_weak();
    win.on_add_event(move |title, day, time, length, join| {
        let (Some(w), Some(v)) = (weak.upgrade(), VIEW.with(|v| v.borrow().clone())) else { return false };
        let r = event_span(v.week.monday, day.max(0) as usize, &time, length.max(0) as usize).map_err(str::to_string).and_then(|(s, e, all)| {
            let h = hooks().ok_or_else(|| "Not ready".to_string())?;
            (h.add_event)(title.to_string(), s, e, all, join.to_string())
        });
        w.set_cal_error(r.as_ref().err().map(|e| e.as_str()).unwrap_or("").into());
        r.is_ok()
    });
    win.on_move_week(|by| { if let Some(h) = hooks() { (h.move_week)(by); } });
    win.on_remove_event(|id| { if let Some(h) = hooks() { (h.remove_event)(id.to_string()); } });
    win.on_media(|c| {
        use crate::ui::island::Hit;
        let hit = match c.as_str() { "prev" => Hit::MPrev, "next" => Hit::MNext, _ => Hit::MPlay };
        if let Some(h) = hooks() { (h.media)(hit); }
    });
    win.on_set_volume(|v| { if let Some(h) = hooks() { (h.set_volume)(v.clamp(0, 100) as u8); } });
    win.on_set_output(|i| { if let Some(h) = hooks() { (h.set_output)(i.max(0) as usize); } });
    let weak = win.as_weak();
    win.on_refresh_limits(move |id| {
        let at = VIEW.with(|v| v.borrow().as_ref().and_then(|v| v.limits.iter().find(|l| l.id == id.as_str()).map(|l| l.at))).unwrap_or(0);
        PENDING.with(|p| p.borrow_mut().insert(id.to_string(), (at, Instant::now())));
        if let Some(h) = hooks() { (h.refresh_limits)(Some(id.to_string())); }
        if let (Some(w), Some(v)) = (weak.upgrade(), VIEW.with(|v| v.borrow().clone())) { fill(&w, &v, PAGE.with(|c| c.get())); }
    });
    let weak = win.as_weak();
    win.on_power(move |id| {
        let Some(a) = crate::system::Action::from_id(&id) else { return };
        if let Err(e) = crate::system::power::run(a) { if let Some(w) = weak.upgrade() { w.set_toast(e.into()); } }
        else if a != crate::system::Action::Lock { close_soon(); }
    });
    win.on_tile(|id, on| {
        use crate::system::tiles;
        use crate::system::Radio;
        match id.as_str() {
            "wifi" => change(move || tiles::set_radio(Some(Radio::Wifi), on)),
            "bt" => change(move || tiles::set_radio(Some(Radio::Bluetooth), on)),
            "air" => change(move || tiles::set_radio(None, !on)), // airplane on = every radio off
            "mic" => change(move || tiles::set_mic_muted(on)),
            "awake" => {
                // on the UI thread: the request lasts as long as this thread, i.e. while Kaito runs
                tiles::keep_awake(on);
                AWAKE.with(|a| a.set(on));
                if let Some(w) = window() { w.set_t_awake(on); }
            }
            _ => {}
        }
    });
    win.on_set_mode(|i| { change(move || crate::system::tiles::set_power_mode(i.max(0) as usize)); });
    win.on_set_brightness(|i, p| { change(move || crate::system::tiles::set_brightness(i.max(0) as usize, p.clamp(0, 100) as u8)); });
    let weak = win.as_weak();
    win.on_setting(move |key, val| {
        let v = match key.as_str() {
            "startup" | "cameraEyes" | "sounds" | "autoUpdate" => serde_json::json!(val == "on"),
            "longPress" => serde_json::json!(match val.as_str() { "0" => 500, "1" => 800, _ => 0 }),
            "edge" => serde_json::json!(val.parse::<usize>().ok().and_then(|i| crate::settings_local::EDGES.get(i)).map_or("top", |(_, id)| id)),
            "game" => serde_json::json!(if val == "1" { "stats" } else { "hide" }),
            _ => serde_json::json!(val.as_str()),
        };
        let Some(h) = hooks() else { return };
        let r = (h.setting)(&key, v);
        if let Some(w) = weak.upgrade() {
            match r {
                Err(e) => w.set_toast(e.into()),
                Ok(()) if key == "github" => w.set_toast(if val.trim().is_empty() { "GitHub is off" } else { "Watching it: see the GitHub tab on the notch" }.into()),
                Ok(()) if key == "ics" => w.set_toast("Adding the calendar…".into()),
                Ok(()) => {}
            }
            // show what was really saved
            if let Some(v) = VIEW.with(|v| v.borrow().clone()) { fill(&w, &v, PAGE.with(|c| c.get())); }
        }
    });
    let weak = win.as_weak();
    win.on_tool(move |id| {
        let Some(h) = hooks() else { return };
        match (h.tool)(&id) {
            Err(e) => if let Some(w) = weak.upgrade() { w.set_toast(e.into()); },
            Ok(()) => close_soon(), // out of the way of the snip, the recorder, the pixel or Settings
        }
    });
    win.on_open_chat(|c| { ask_chat(String::new(), Some(c.to_string())); show_chat(); });
    win.on_check_card(move |id, on| send("agents.board.check", serde_json::json!({"id": id.as_str(), "on": on})));
    win.on_clear_board(move || send("agents.board.clear", serde_json::json!({})));
    win.on_set_team(move |mode| send("agents.setTeam", serde_json::json!({"mode": mode.as_str()})));
    win.on_set_skill(move |id, on| send("agents.skills", serde_json::json!({"id": id.as_str(), "on": on})));
    win.on_open_link(|u| if u.starts_with("https://") { crate::system::shell(u.as_ref()); });
    win.on_decide(|id, ok| { if let Some(h) = hooks() { (h.decide)(&id, ok); } });
    win.on_move_task(|i, c| { if let Some(h) = hooks() { (h.move_task)(i.max(0) as usize, c.to_string()); } });
}

// ---------- quick tiles: WinRT/WMI/DDC calls block, so they run on a worker and land back on the UI loop ----------
thread_local! {
    static TILES: RefCell<Option<crate::system::Tiles>> = const { RefCell::new(None) };
    static AWAKE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static TILES_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn read_tiles() {
    if TILES_BUSY.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }
    std::thread::spawn(|| {
        let t = crate::system::tiles::read();
        TILES_BUSY.store(false, std::sync::atomic::Ordering::SeqCst);
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(w) = window() { apply_tiles(&w, &t); }
            TILES.with(|x| *x.borrow_mut() = Some(t));
        });
    });
}

fn apply_tiles(win: &MenuWindow, t: &crate::system::Tiles) {
    let st = |v: Option<bool>| v.map_or(-1, i32::from);
    win.set_t_wifi(st(t.wifi));
    win.set_t_wifi_text(if t.wifi_name.is_empty() { "Not connected".into() } else { t.wifi_name.as_str().into() });
    win.set_t_bt(st(t.bt));
    win.set_t_air(st(t.airplane()));
    win.set_t_mic(st(t.mic_muted));
    win.set_t_awake(AWAKE.with(|a| a.get()));
    win.set_t_mode(t.mode.map_or(-1, |m| m as i32));
    win.set_t_bt_devices(keep(win.get_t_bt_devices(), t.bt_devices.iter().map(|d| BtDev {
        name: d.name.as_str().into(),
        connected: d.connected,
        note: if !d.connected { "Not connected".into() } else { d.battery.map_or("Connected".into(), |b| format!("{b}% battery")).into() },
    }).collect::<Vec<_>>()));
    win.set_t_displays(keep(win.get_t_displays(), t.displays.iter().map(|d| Disp { name: d.name.as_str().into(), pct: d.pct as i32 }).collect::<Vec<_>>()));
}

/// Run a blocking change off the UI thread, then re-read the tiles; an error becomes the menu's toast.
fn change(f: impl FnOnce() -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        let err = f().err();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(e) = err { toast(&e); }
            read_tiles();
        });
    });
}

/// Where the update stands, for the Settings row and the sidebar.
pub fn set_update(s: crate::update::State) {
    UPDATE.with(|u| *u.borrow_mut() = s);
    if let Some(w) = window() { show_update(&w); }
}

fn show_update(win: &MenuWindow) {
    let (text, button, version) = UPDATE.with(|u| u.borrow().row());
    win.set_up_text(text.into());
    win.set_up_button(button.into());
    win.set_up_version(version.into());
}

/// A line on the open menu's toast (a refused save).
pub fn toast(text: &str) { if let Some(w) = window() { w.set_toast(text.into()); } }

/// The system's folder picker over the menu; the current text when cancelled.
fn pick_folder(current: &str) -> String {
    let picked = window().and_then(|w| sys::picker(&w)());
    picked.unwrap_or_else(|| current.to_string())
}

pub(super) fn close_soon() { slint::Timer::single_shot(Duration::ZERO, close); }

/// Every 250 ms while open: live numbers on the Controls page, and new content that was held back.
fn check() {
    let late = OPEN.with(|o| {
        let mut o = o.borrow_mut();
        let Some(m) = o.as_mut() else { return false };
        // live system stats, once a second, only while the Controls page shows them
        if PAGE.with(|p| p.get()) == Page::Controls && m.stats_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            m.stats_at = Some(Instant::now());
            let s = m.stats.read();
            m.win.set_sys_cpu(s.cpu);
            m.win.set_sys_gpu(s.gpu.unwrap_or(-1.0));
            m.win.set_sys_ram(s.ram);
            m.win.set_sys_disk(s.disk.unwrap_or(-1.0));
            m.win.set_sys_net(s.net_mbps);
        }
        if PAGE.with(|p| p.get()) == Page::Controls && m.tiles_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
            m.tiles_at = Some(Instant::now());
            read_tiles();
        }
        m.stale && m.filled.elapsed() >= Duration::from_secs(1)
    });
    if late { if let Some(v) = VIEW.with(|v| v.borrow().clone()) { refill(&v); } }
}

fn title(p: Page) -> &'static str {
    match p {
        Page::Home => "Home", Page::Chat => "Chat", Page::Media => "Media", Page::Controls => "Controls", Page::Calendar => "Calendar",
        Page::Tasks => "Tasks", Page::Connections => "AI connections", Page::Brain => "Brain", Page::Team => "Team",
        Page::Skills => "Skills", Page::Sessions => "Sessions",
        Page::Automations => "Automations", Page::Scheduler => "Scheduler", Page::Settings => "Settings",
    }
}

// The artifact's 24 × 24 stroke icons (menu.html IC), rects and circles written as paths.
fn icon(p: Page) -> String {
    let c = |x: f32, y: f32, r: f32| format!("M{} {}a{r} {r} 0 1 0 {} 0a{r} {r} 0 1 0 {} 0", x - r, y, 2.0 * r, -2.0 * r);
    let r = |x: f32, y: f32, w: f32, h: f32, k: f32| format!("M{} {y}h{}a{k} {k} 0 0 1 {k} {k}v{}a{k} {k} 0 0 1 -{k} {k}h-{}a{k} {k} 0 0 1 -{k} -{k}v-{}a{k} {k} 0 0 1 {k} -{k}z", x + k, w - 2.0 * k, h - 2.0 * k, w - 2.0 * k, h - 2.0 * k);
    match p {
        Page::Home => "M3 11l9-7 9 7v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z".into(),
        Page::Chat => "M5 4h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-7l-5 4v-4H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z".into(),
        Page::Media => format!("{}{}M10 17V5l11-2v12", c(7.0, 17.0, 3.0), c(18.0, 15.0, 3.0)),
        Page::Controls => format!("M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12{}{}{}", c(16.0, 6.0, 2.0), c(10.0, 12.0, 2.0), c(18.0, 18.0, 2.0)),
        Page::Calendar => format!("{}M3 10h18M8 3v4M16 3v4", r(3.0, 5.0, 18.0, 16.0, 2.0)),
        Page::Tasks => format!("{}{}{}", r(3.0, 4.0, 5.0, 16.0, 1.0), r(10.0, 4.0, 5.0, 11.0, 1.0), r(17.0, 4.0, 4.0, 7.0, 1.0)),
        Page::Scheduler => format!("{}M12 7v5l3 2", c(12.0, 12.0, 9.0)),
        Page::Connections => "M9 7H6a5 5 0 0 0 0 10h3M15 7h3a5 5 0 0 1 0 10h-3M8 12h8".into(),
        Page::Skills => "M12 3l2.7 5.8 6.3.8-4.6 4.3 1.200 6.300L12 17.100l-5.600 3.100 1.200-6.300L3 9.600l6.300-.8z".into(),
        Page::Sessions => format!("{}M7 9l3 3-3 3M13 15h4", r(3.0, 4.0, 18.0, 16.0, 2.0)),
        Page::Team => format!("{}{}{}M12 9v3M12 12l-5 4M12 12l5 4", c(12.0, 6.0, 3.0), c(5.0, 18.0, 3.0), c(19.0, 18.0, 3.0)),
        Page::Brain => format!("{}{}{}M8.4 6.4l7.2 1.2M6.6 8.4l2.6 7.2M16.6 10l-4.8 6.4", c(6.0, 6.0, 2.5), c(18.0, 8.0, 2.5), c(10.0, 18.0, 2.5)),
        Page::Automations => format!("{}{}M9 7h3a2 2 0 0 1 2 2v6a2 2 0 0 0 2 2", r(2.0, 4.0, 7.0, 6.0, 1.5), r(15.0, 14.0, 7.0, 6.0, 1.5)),
        Page::Settings => format!("{}M12 2v3M12 19v3M4.2 4.2l2.1 2.1M17.7 17.7l2.1 2.1M2 12h3M19 12h3M4.2 19.8l2.1-2.1M17.7 6.3l2.1-2.1", c(12.0, 12.0, 3.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unchanged_list_stays_so_a_click_on_it_is_not_lost() {
        let a: ModelRc<i32> = ModelRc::new(VecModel::from(vec![1, 2]));
        assert!(keep(a.clone(), vec![1, 2]) == a);
        for new in [vec![1, 3], vec![1], vec![]] { let b = keep(a.clone(), new.clone()); assert!(b != a && b.iter().collect::<Vec<_>>() == new); }
    }
}
