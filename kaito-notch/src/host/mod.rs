//! The app around the island: input, timers, messages. Shape behaviour lives in `Notch`, content in `Island`.
//! `win` and `mac` hold the same functions for each system (windows, timers, clipboard) and turn its events into the
//! `App` calls below.
mod dev_panel;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;
#[cfg(target_os = "macos")]
use mac as sys;
#[cfg(windows)]
use win as sys;
pub use sys::{clipboard, cursor, display, single_instance};

use crate::ink::{Edge, State};
use crate::notch::{Event, GameMode, Key, Notch, RectF, Screen};
use crate::ui::eyes::{look, EyePose};
use crate::ui::island::{Action, ChatOpen, Hit, InputId, Island, Show, Tab};
use crate::core_client::{self, CoreHandle, CoreMsg};
use crate::signals::{self, Signal, SignalsHandle};
use crate::{lyrics, settings_local};
use std::{cell::RefCell, collections::VecDeque, sync::Mutex, time::Instant};

const TIMER_FRAME: usize = 1;
const TIMER_DEADLINE: usize = 2;
const TIMER_SECOND: usize = 3;
const TIMER_BLINK: usize = 4;
const TIMER_LOOK: usize = 5;
const TIMER_LYRIC: usize = 6;
const TIMER_MEET: usize = 7;
/// Every 2 s: is a full-screen app running (game mode), and its stats line.
const TIMER_GAME: usize = 8;
const MAC: bool = cfg!(target_os = "macos");
/// Room around the island for flares (14 × 1.9) and the belly (14).
const PAD: f32 = 32.0;

/// The stage in DIP plus where it sits in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub screen: Screen,
    pub origin: (i32, i32),
    pub scale: f32,
    /// The screen's camera notch, and whether it is only pretend (`KAITO_FAKE_NOTCH`) and has to be drawn.
    pub camera: Option<RectF>,
    pub fake: bool,
}

/// What another thread has ready for the UI thread (`sys::wake`).
#[derive(Clone, Copy)]
enum Wake { Core, Signals }

/// The mouse pointer to show.
enum Pointer { Arrow, Text, Hand }

/// A key press that is not text. `cmd` in `Mods` is Ctrl on Windows and Command on the Mac.
#[derive(Clone, Copy, PartialEq)]
enum Press { Esc, Enter, Back, Delete, Left, Right, Up, Down, PageUp, PageDown, Home, End, F10, Menu, Letter(char) }

#[derive(Clone, Copy, Default)]
struct Mods { cmd: bool, shift: bool, word: bool }

struct App {
    notch: Notch,
    island: Island,
    display: Display,
    win: sys::Surface,
    blob: sys::Surface,
    start: Instant,
    last_frame: Instant,
    frame_on: bool,
    tracking: bool,
    /// Control under the press, clicked on release if still under the pointer.
    pressed: Option<Hit>,
    cursor_last: (i32, i32),
    moved_at: u64,
    pose: EyePose,
    was_open: bool,
    /// A full-screen app is in front (TIMER_GAME).
    full: bool,
    on_event: Box<dyn FnMut(Event)>,
    core: Option<CoreHandle>,
    signals: Option<SignalsHandle>,
    lyrics: Option<lyrics::LyricsHandle>,
    github: Option<crate::github::Watch>,
    sampler: crate::system::Sampler,
    /// The edge last written to notch.json; a landed drag to another edge is saved.
    saved_edge: crate::ink::Edge,
    /// An ICS link sent from Settings; its reply (or refusal) becomes a toast.
    ics_pending: bool,
    /// Ids of saves and removals sent from the menu; a refusal of one becomes a menu toast.
    menu_writes: std::collections::HashSet<String>,
    /// chat.* requests waiting for their reply (id → kind).
    chat_reqs: std::collections::HashMap<String, String>,
    /// Quit was pressed: nothing shows any more, and Kaito ends once kaito-core has.
    quitting: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

fn clock() -> String {
    let (hour, minute) = sys::clock_now();
    // toLocaleTimeString([], {hour:'numeric', minute:'2-digit'}) in en-US
    let h = match hour % 12 { 0 => 12, h => h };
    format!("{h}:{minute:02} {}", if hour < 12 { "AM" } else { "PM" })
}

impl App {
    fn now(&self) -> u64 { self.start.elapsed().as_millis() as u64 }
    /// Cursor in stage DIP.
    fn cursor(&self) -> (f32, f32) {
        let (x, y) = sys::cursor();
        ((x - self.display.origin.0) as f32 / self.display.scale, (y - self.display.origin.1) as f32 / self.display.scale)
    }

    fn show(&self) -> Show {
        let (pill, open, bump) = self.notch.show();
        Show { pill, open, bump }
    }

    /// Control under the cursor while content is visible.
    fn control_at(&self, x: f32, y: f32) -> Option<Hit> {
        let s = self.show();
        if s.pill || s.open { self.island.hit(x, y) } else { None }
    }

    fn redraw(&mut self) {
        // .gaming.ghide: Kaito is hidden for the whole game
        if self.quitting || self.notch.game == Some(GameMode::Hide) { self.win.hide(); self.blob.hide(); return; }
        let t = self.start.elapsed().as_secs_f32();
        let now = self.now();
        let d = self.display;
        let g = self.notch.island_geo();
        let x = (g.x - PAD).max(0.0);
        let y = (g.y - PAD).max(0.0);
        let r = RectF { x, y, w: (g.x + g.w + PAD).min(d.screen.w) - x, h: (g.y + g.h + PAD).min(d.screen.h) - y };
        let (n, isl, pose) = (&self.notch, &self.island, self.pose);
        self.win.present(&d, r, |c| {
            n.paint_ink(c, t);
            isl.paint(c, g, n.edge(), n.open_h(), n.pill_w(), pose, now);
            if let Some(cam) = d.camera.filter(|_| d.fake) { crate::camera::paint_marked(c, cam); }
        });
        match n.blob_geo() {
            Some(b) => self.blob.present(&d, b, |c| n.paint_blob(c, t)),
            None => self.blob.hide(),
        }
    }

    /// Content size feeds the shape (artifact measure()).
    fn relayout(&mut self) {
        self.island.camera = self.notch.cam().map(|c| (c.w, c.h));
        let (w, h) = self.island.measure(self.notch.edge());
        self.notch.set_content_size(w, h);
        let now = self.now();
        self.notch.set_around(self.island.wide(), self.island.idle(), now);
    }

    /// After any change: open/close bookkeeping, then one frame timer while moving, a deadline timer for the
    /// next idle/hover/press step, a 1 s timer while seconds show, and a blink wake-up.
    fn schedule(&mut self) {
        let (song, now) = (self.island.lyric_song(), self.now());
        self.notch.set_lyrics(song, now);
        if let Some(sg) = &self.signals {
            for c in self.island.media_out.drain(..) { sg.send(c); }
        }
        if let Some(l) = &self.lyrics {
            for q in self.island.lyrics_out.drain(..) { l.request(q); }
        }
        if let Some(s) = self.island.sound_out.take() { if settings_local::sounds(&settings_local::path()) { crate::sound::play(s); } }
        if let Some(on) = self.island.pref_out.take() {
            if let Err(e) = settings_local::set_lyrics(&settings_local::path(), on) { eprintln!("notch.json: {e}"); }
        }
        let edge = self.notch.edge();
        if edge != self.saved_edge && self.notch.state() != State::Float {
            self.saved_edge = edge;
            let id = settings_local::EDGES.iter().find(|(e, _)| *e == edge).map_or("top", |(_, id)| id);
            if let Err(e) = settings_local::set(&settings_local::path(), "edge", serde_json::json!(id)) { eprintln!("notch.json: {e}"); }
        }
        for e in self.notch.take_events() {
            if e == Event::FocusTellKaito { self.island.tell(); self.relayout(); }
            if e == Event::OpenMenu { self.open_menu(); }
            (self.on_event)(e);
        }
        let open = self.notch.state() == State::Open;
        if open && !self.was_open { self.island.on_open(); self.island.request_calendar(crate::calendar::wall_ms()); self.island.clock = clock(); self.relayout(); }
        if !open && self.was_open { self.island.on_close(); }
        self.was_open = open;
        if let Some(c) = &self.core {
            for (kind, data) in self.island.core_out.drain(..) {
                let write = crate::menu::ai::is_write(&kind, &data);
                let id = c.request(&kind, data);
                if write { self.menu_writes.insert(id); }
                else if kind.starts_with("chat.") { self.chat_reqs.insert(id, kind); }
            }
        }
        if let Some(o) = self.island.chat_out.take() {
            // outside this borrow of the app: creating the window sends messages that can reach the island
            slint::Timer::single_shot(std::time::Duration::ZERO, move || open_chat(&o));
        }
        self.notch.input_focused = self.island.focus.is_some();
        let (now, show) = (self.now(), self.show());
        if !self.frame_on {
            self.frame_on = true;
            self.last_frame = Instant::now();
            sys::set_timer(TIMER_FRAME, 16);
        }
        match self.notch.next_deadline() {
            Some(t) => { sys::set_timer(TIMER_DEADLINE, t.saturating_sub(now).max(1) as u32); }
            None => { sys::kill_timer(TIMER_DEADLINE); }
        }
        if self.island.needs_seconds(show) { sys::set_timer(TIMER_SECOND, 1000 - (now % 1000) as u32); }
        if show.pill || show.open || show.bump {
            let next = (now / 5000) * 5000 + 4700;
            let next = if next <= now { next + 5000 } else { next };
            sys::set_timer(TIMER_BLINK, (next - now) as u32);
        }
        // one-shot at the next lyric line (pause or seek re-runs schedule through the media event)
        match self.island.next_lyric_in() {
            Some(ms) => { sys::set_timer(TIMER_LYRIC, ms as u32 + 15); }
            None => { sys::kill_timer(TIMER_LYRIC); }
        }
        // one-shot when the next meeting countdown starts (capped at 1 h: the range is re-read then)
        match self.island.next_meeting_in(crate::calendar::wall_ms()) {
            Some(ms) => { sys::set_timer(TIMER_MEET, (ms as u32).max(1) + 15); }
            None => { sys::kill_timer(TIMER_MEET); }
        }
        if show.bump { sys::set_timer(TIMER_LOOK, 66); } else { sys::kill_timer(TIMER_LOOK); }
        if crate::menu::ui::is_open() { crate::menu::ui::refresh(&crate::menu::View::of(&self.island)); }
    }

    /// Long press, right-click, Shift+F10, the Menu key or the gear: sink an open island, then show the menu by its edge.
    fn open_menu(&mut self) {
        let now = self.now();
        self.notch.sink_for_menu(now);
        let (g, edge, s) = (self.notch.island_geo(), self.notch.edge(), self.display.screen);
        // place it by the strip the island sinks to, not by the open island it is leaving
        let strip = match edge {
            Edge::Top => RectF { h: g.h.min(40.0), ..g },
            Edge::Bottom => RectF { y: g.y + g.h - g.h.min(40.0), h: g.h.min(40.0), ..g },
            Edge::Left => RectF { w: g.w.min(48.0), ..g },
            Edge::Right => RectF { x: g.x + g.w - g.w.min(48.0), w: g.w.min(48.0), ..g },
        };
        let rect = crate::menu::menu_rect(strip, RectF { x: 0.0, y: 0.0, w: s.w, h: s.h - s.taskbar }, edge);
        let (origin, scale, view) = (self.display.origin, self.display.scale, crate::menu::View::of(&self.island));
        // outside this borrow of the app: creating the window can run Slint callbacks
        slint::Timer::single_shot(std::time::Duration::ZERO, move || crate::menu::ui::open(rect, origin, scale, &view));
    }

    fn frame(&mut self) {
        let dt = self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();
        let now = self.now();
        let around = self.notch.cam().is_some();
        let moving = self.notch.tick(now, dt);
        // landed on, or left, the camera: the content is laid out differently
        if around != self.notch.cam().is_some() || around != self.island.camera.is_some() { self.relayout(); }
        let fading = self.island.animate(self.show(), dt, self.notch.reduced);
        let anim = !self.notch.reduced && self.island.animating(self.show(), now);
        self.redraw();
        if !(moving || fading || anim) {
            self.frame_on = false;
            sys::kill_timer(TIMER_FRAME);
        }
    }

    /// Bump eyes: poll the global cursor (the artifact listens to mousemove on the whole page).
    fn look(&mut self) {
        let now = self.now();
        let px = sys::cursor();
        if px != self.cursor_last { self.cursor_last = px; self.moved_at = now; }
        let g = self.notch.island_geo();
        let pose = look(Some(self.cursor()), (g.x + g.w / 2.0, g.y + g.h / 2.0), self.notch.edge().is_side(), now, self.moved_at, self.notch.hovering());
        if pose != self.pose { self.pose = pose; self.redraw(); }
        // the eyes can be out all day: look less often while the pointer is still
        sys::set_timer(TIMER_LOOK, if now.saturating_sub(self.moved_at) < 2_000 { 66 } else { 400 });
    }

    /// The open island takes focus so typing, Esc and Enter work and a press elsewhere reads as "outside".
    fn focus_if_open(&self, before: State) {
        if self.notch.state() == State::Open && before != State::Open {
            sys::focus();
        }
    }

    fn act(&mut self, a: Action) {
        match a {
            Action::None => {}
            Action::Relayout => self.relayout(),
            Action::OpenMenu => { self.open_menu(); (self.on_event)(Event::OpenMenu) }
            Action::OpenMenuPage(id) => { crate::menu::ui::set_page(id); self.open_menu(); (self.on_event)(Event::OpenMenu) }
            Action::Focus(_) => { self.relayout(); sys::focus(); }
            Action::OpenUrl(u) => {
                // only web links from calendar data are opened
                // outside this borrow of the app: starting a browser can run other messages first
                if u.starts_with("https://") { slint::Timer::single_shot(std::time::Duration::ZERO, move || { crate::system::shell(u.as_ref()); }); }
                self.relayout();
            }
        }
    }

    /// Keys while a text field has focus. Returns false for keys the shape should get (Esc).
    fn field_key(&mut self, id: InputId, key: Press, Mods { cmd, shift, word }: Mods) -> bool {
        let now = self.now();
        let chat = self.island.tab == Tab::Chat;
        let t = self.island.input_mut(id);
        match key {
            Press::Esc if id == InputId::AddTask => { self.island.focus = None; self.island.add_open = false; return true; }
            Press::Esc => { self.island.focus = None; return false; } // closes the island; the text stays
            Press::Up | Press::Down | Press::PageUp | Press::PageDown if chat => {
                self.island.thread.scroll_by(match key { Press::Up => 34.0, Press::Down => -34.0, Press::PageUp => 150.0, _ => -150.0 });
            }
            Press::Enter => { self.island.submit(id, now); self.relayout(); }
            Press::Back => t.backspace(),
            Press::Delete => t.delete(),
            Press::Left if word => t.word_left(shift),
            Press::Right if word => t.word_right(shift),
            Press::Left => t.left(shift),
            Press::Right => t.right(shift),
            Press::Home => t.home_select(shift),
            Press::End => t.end_select(shift),
            Press::Letter('A') if cmd => t.select_all(),
            Press::Letter('C') if cmd => clipboard::set(&t.copy()),
            Press::Letter('X') if cmd => { let s = t.cut(); clipboard::set(&s); }
            Press::Letter('V') if cmd => t.paste(&clipboard::get()),
            Press::Letter('Z') if cmd => t.undo(),
            _ => return false,
        }
        true
    }
}

/// Create the windows and run the message loop. `on_event` receives menu/focus requests.
/// With `dev`, the artifact's control bar opens too and Slint's loop pumps the thread (our windows included).
pub fn run(on_event: Box<dyn FnMut(Event)>, dev: bool) -> Result<(), String> {
    // Skia on the CPU: the GPU path costs ~200 MB private bytes per open menu (Task 13 measurement), the CPU path ~2 MB.
    // SLINT_BACKEND still overrides it for comparisons.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        if let Err(e) = sys::backend().renderer_name("skia-software".into()).select() { eprintln!("slint backend: {e}"); }
    }
    create_windows(on_event)?;
    start_core();
    start_signals();
    start_updater();
    use crate::menu::ui::{set_hooks, Hooks};
    set_hooks(Hooks {
        set_ai: Box::new(|on| { update(|_, i, now| { i.request_ai_at(on, now); String::new() }); }),
        add_task: Box::new(|t| { update(|_, i, _| { let t = t.trim(); if !t.is_empty() { i.add_task(t.to_string()); } String::new() }); }),
        move_task: Box::new(|idx, c| { update(|_, i, _| { i.move_task(idx, &c); String::new() }); }),
        add_event: Box::new(|t, s, e, all, j| {
            let mut r = Ok(());
            update(|_, i, _| { r = i.add_event(&t, s, e, all, &j).map_err(str::to_string); String::new() });
            r
        }),
        move_week: Box::new(|by| { update(|_, i, now| { i.click(if by == 0 { Hit::CalToday } else { Hit::CalDay(i.cal_day() + 7 * i64::from(by)) }, 0.0, now); String::new() }); }),
        remove_event: Box::new(|id| { update(|_, i, _| { i.remove_event(&id); String::new() }); }),
        media: Box::new(|hit| { update(|_, i, now| { i.click(hit, 0.0, now); String::new() }); }),
        set_volume: Box::new(|v| {
            // the island's own volume hit: x along a 0..100 wide bar
            update(|_, i, now| { i.click(Hit::Vol(RectF { x: 0.0, y: 0.0, w: 100.0, h: 1.0 }), v as f32, now); String::new() });
        }),
        set_output: Box::new(|idx| { update(|_, i, _| { i.set_output(idx); String::new() }); }),
        refresh_limits: Box::new(|id| { update(|_, i, _| { i.refresh_limits(id.as_deref()); String::new() }); }),
        core: Box::new(|kind, data| { let kind = kind.to_string(); update(move |_, i, _| { i.core_out.push((kind, data)); String::new() }); }),
        decide: Box::new(|id, ok| { let id = id.to_string(); update(move |_, i, _| { i.answer(&id, ok); String::new() }); }),
        tool: Box::new(|id| {
            use crate::system::tools;
            match id {
                "screenshot" => tools::open(tools::SCREENSHOT),
                "record" => tools::open(tools::RECORD),
                "bt-settings" => tools::open(tools::BT_SETTINGS),
                "colour" => {
                    update(|_, i, now| { i.toast(crate::ui::island::TopKind::None, "Point at a colour…", 3000, None, now); String::new() });
                    slint::Timer::single_shot(std::time::Duration::from_secs(3), || {
                        let text = match tools::colour_under_cursor() {
                            Some(hex) => { clipboard::set(&hex); format!("{hex} copied") }
                            None => "Could not read that colour".into(),
                        };
                        update(|n, i, now| { if i.toast(crate::ui::island::TopKind::Done, &text, 3000, None, now) { n.wake(now); } String::new() });
                    });
                    Ok(())
                }
                _ => Err(format!("Unknown tool {id}")),
            }
        }),
        setting: Box::new(|key, v| {
            let p = settings_local::path();
            let save = |v| settings_local::set(&p, key, v).map_err(|e| e.to_string());
            match key {
                "startup" => crate::system::startup::set(v.as_bool() == Some(true)),
                "quit" => { quit(); Ok(()) }
                "update" => { UPDATER.with(|u| if let Some(u) = u.borrow().as_ref() { u.press(); }); Ok(()) }
                "autoUpdate" => save(v),
                "ics" => {
                    let url = v.as_str().unwrap_or("").trim().to_string();
                    if !url.starts_with("https://") { return Err("The address must start with https://".into()); }
                    if with(|a| a.core.is_none()).unwrap_or(true) { return Err(crate::core_client::OFFLINE_TEXT.into()); }
                    with(|a| a.ics_pending = true);
                    update(|_, i, _| { i.core_out.push(("calendar.addIcs".into(), serde_json::json!({ "url": url }))); String::new() });
                    Ok(())
                }
                "github" => {
                    let repo = crate::github::parse_repo(v.as_str().unwrap_or(""))?;
                    save(serde_json::json!(repo))?;
                    with(|a| if let Some(g) = &a.github { g.set(repo); });
                    Ok(())
                }
                "longPress" => { let ms = v.as_u64(); update(|n, _, _| { n.long_press = ms.filter(|m| *m > 0); String::new() }); save(v) }
                "cameraEyes" => { let on = v.as_bool() == Some(true); update(|n, _, _| { n.eyes = on; String::new() }); save(v) }
                "sounds" => save(v),
                "edge" => {
                    let e = settings_local::EDGES.iter().find(|(_, id)| v.as_str() == Some(id)).map(|(e, _)| *e).ok_or("Unknown edge")?;
                    update(|n, _, now| { n.move_to(e, now); String::new() });
                    Ok(()) // saved once it lands (schedule)
                }
                "game" => {
                    let r = save(v);
                    with(|a| if a.notch.game.is_some() { a.notch.game = Some(settings_local::game(&settings_local::path())); a.island.s.game = a.notch.game; });
                    update(|_, _, _| String::new());
                    r
                }
                _ => Err(format!("Unknown setting {key}")),
            }
        }),
    });
    // Measurement runs (spike/foundation.ps1): open and close the menu at fixed seconds after start.
    let arg = |k: &str| std::env::args().skip_while(|a| a != k).nth(1).and_then(|v| v.parse::<u64>().ok());
    if let Some(s) = arg("--open-menu-at") { slint::Timer::single_shot(std::time::Duration::from_secs(s), || { with(|a| a.open_menu()); }); }
    if let Some(s) = arg("--open-chat-at") { slint::Timer::single_shot(std::time::Duration::from_secs(s), || open_chat(&ChatOpen { ask: String::new(), chat: None })); }
    if let Some(s) = arg("--quit-at") { slint::Timer::single_shot(std::time::Duration::from_secs(s), quit); }
    if let Some(s) = arg("--close-menu-at") { slint::Timer::single_shot(std::time::Duration::from_secs(s), crate::menu::ui::close); }
    // Slint's loop pumps the whole thread (our own windows included), so the menu can open at any time.
    let _panel = dev.then(dev_panel::open);
    slint::run_event_loop_until_quit().expect("event loop");
    Ok(())
}

/// Signals from the media/volume thread, handed over with `Wake::Signals`.
static SIGNALS: Mutex<VecDeque<Signal>> = Mutex::new(VecDeque::new());

thread_local! { static UPDATER: std::cell::RefCell<Option<crate::update::Updater>> = const { std::cell::RefCell::new(None) }; }

fn start_updater() {
    let u = crate::update::start(|| settings_local::auto_update(&settings_local::path()), |s| {
        let _ = slint::invoke_from_event_loop(move || {
            let ready = matches!(s, crate::update::State::Ready { .. });
            crate::menu::ui::set_update(s);
            if ready { quit(); }
        });
    });
    UPDATER.with(|x| *x.borrow_mut() = Some(u));
}

fn start_signals() {
    let h = signals::start(move |s| {
        SIGNALS.lock().unwrap().push_back(s);
        sys::wake(Wake::Signals);
    });
    let l = lyrics::start(move |key, l| {
        SIGNALS.lock().unwrap().push_back(Signal::Lyrics(key, l));
        sys::wake(Wake::Signals);
    });
    let g = crate::github::start(move |u| {
        SIGNALS.lock().unwrap().push_back(Signal::Github(u));
        sys::wake(Wake::Signals);
    });
    with(|a| {
        a.island.git.repo = settings_local::github(&settings_local::path());
        g.set(a.island.git.repo.clone());
        a.github = Some(g);
        a.island.lyrics_pref = settings_local::lyrics(&settings_local::path());
        a.signals = Some(h);
        a.lyrics = Some(l);
        a.signal(Signal::Battery(signals::battery::read()));
    });
}

impl App {
    fn signal(&mut self, s: Signal) {
        let now = self.now();
        if self.island.apply_signal(s, now) { self.notch.wake(now); }
    }

    fn signal_msgs(&mut self) {
        let msgs: Vec<Signal> = SIGNALS.lock().unwrap().drain(..).collect();
        for s in msgs { self.signal(s); }
        self.relayout();
        self.schedule();
        self.redraw();
    }
}

/// Messages from the kaito-core client thread, handed over with `Wake::Core`.
static INBOX: Mutex<VecDeque<CoreMsg>> = Mutex::new(VecDeque::new());

fn start_core() {
    let json = core_client::default_core_json();
    crate::system::startup::ensure_core(&json);
    let core = core_client::start(json, move |m| {
        INBOX.lock().unwrap().push_back(m);
        sys::wake(Wake::Core);
    });
    with(|a| a.core = Some(core));
}

impl App {
    fn core_msgs(&mut self) {
        let msgs: Vec<CoreMsg> = INBOX.lock().unwrap().drain(..).collect();
        for m in msgs {
            if let Some(c) = &self.core { c.on_msg(&m); }
            match &m {
                CoreMsg::Online(on) => {
                    if !on && self.quitting { end(); }
                    self.island.live = Some(*on);
                    if !on { self.island.core_out.clear(); self.chat_reqs.clear(); self.island.thread.lost(); }
                    self.island.request_calendar(crate::calendar::wall_ms());
                    if *on {
                        self.island.core_out.push(("ai.limits".into(), serde_json::json!({})));
                        // ai_off replies while AI is off: harmless; agents.online repeats these once kaito-agents is up
                        for kind in ["approval.list", "agents.list", "projects.list", "projects.keys.list", "keys.status", "chat.latest", "agents.sessions", "agents.skills", "agents.board"] { self.island.core_out.push((kind.into(), serde_json::json!({}))); }
                    }
                }
                // first: a chat reply's fields must not be read as calendar events or lists
                CoreMsg::Reply { ok, body, id } if self.chat_reqs.contains_key(id) => {
                    let kind = self.chat_reqs.remove(id).unwrap_or_default();
                    self.island.chat_reply(&kind, *ok, body);
                }
                CoreMsg::Reply { ok: true, body, id } => {
                    self.menu_writes.remove(id);
                    if let Some(v) = body.get("agents") { self.island.ai_agents = v.clone(); }
                    if let Some(v) = body.get("team") { self.island.team = v.clone(); }
                    if let Some(v) = body.get("skills") { self.island.skills = v.clone(); }
                    if let Some(v) = body.get("board") { self.island.board = v.clone(); }
                    if let Some(v) = body.get("projects") { self.island.projects = v.clone(); }
                    if let Some(v) = body.get("keys") { self.island.keys = v.clone(); }
                    if let Some(v) = body.get("apiKeys") { self.island.api_keys = v.clone(); }
                    if let Some(v) = body.get("api") { self.island.api = v.clone(); }
                    // a new workflow API key: this reply is the only time it exists outside kaito-agents
                    if let Some(k) = body.get("created").and_then(|c| c["key"].as_str()) {
                        clipboard::set(k);
                        crate::menu::ui::toast("API key copied. Paste it into your workflow now: Kaito does not show it again.");
                    }
                    if let Some(items) = body.get("items") { self.island.set_tasks_from_core(items); }
                    if let Some(ev) = body.get("events") {
                        if self.island.set_events(ev, crate::calendar::wall_ms()) { let now = self.now(); self.notch.wake(now); }
                    }
                    if let Some(acc) = body.get("accounts") { self.island.set_accounts(acc); }
                    if let Some(l) = body.get("limits") { self.island.limits = crate::limits::parse(l); }
                    if let Some(l) = body.get("aiSessions") { let now = self.now(); if self.island.apply_sessions(l, now) { self.notch.wake(now); } }
                    if let Some(a) = body.get("approvals") { self.island.set_approvals(a); }
                    if let Some(ai) = body.get("ai").and_then(|v| v.as_bool()) { self.island.set_ai(ai); }
                    if body.get("account").is_some() && std::mem::take(&mut self.ics_pending) {
                        let now = self.now();
                        if self.island.toast(crate::ui::island::TopKind::Done, "Calendar added", 3000, None, now) { self.notch.wake(now); }
                        self.island.request_calendar(crate::calendar::wall_ms());
                    }
                }
                CoreMsg::Reply { ok: false, id, body } => {
                    eprintln!("kaito-core refused {id}: {body}");
                    if self.menu_writes.remove(id) {
                        let why = crate::menu::ai::refusal(body.as_str().unwrap_or_default());
                        // a task added on the notch: the menu may not be open
                        if crate::menu::ui::is_open() { crate::menu::ui::toast(&why); }
                        else { let now = self.now(); if self.island.toast(crate::ui::island::TopKind::Low, &why, 4000, None, now) { self.notch.wake(now); } }
                    }
                    // ponytail: replies are not matched to requests by id; the one ICS add in flight owns the next refusal
                    if std::mem::take(&mut self.ics_pending) {
                        let now = self.now();
                        if self.island.toast(crate::ui::island::TopKind::Low, "Kaito could not add that calendar", 4000, None, now) { self.notch.wake(now); }
                    }
                }
                CoreMsg::Event { name, data } => match name.as_str() {
                    "agents.online" => {
                        self.island.ai_sessions = None; // its first list raises nothing
                        self.island.thread.restarted();
                        for kind in ["approval.list", "agents.list", "projects.list", "projects.keys.list", "chat.latest", "agents.skills", "agents.board"] { self.island.core_out.push((kind.into(), serde_json::json!({}))); }
                    }
                    "sessions.changed" => if let Some(l) = data.get("aiSessions") { let now = self.now(); if self.island.apply_sessions(l, now) { self.notch.wake(now); } },
                    "team.changed" => { self.island.ai_agents = data["agents"].clone(); self.island.team = data["team"].clone(); }
                    "board.changed" => self.island.board = data["board"].clone(),
                    "keys.changed" => if let Some(k) = data.get("keys") { self.island.keys = k.clone(); },
                    "tasks.changed" => self.island.core_out.push(("tasks.list".into(), serde_json::json!({}))),
                    "calendar.changed" => self.island.request_calendar(crate::calendar::wall_ms()),
                    "ai.limits.changed" => if let Some(l) = data.get("limits") { self.island.limits = crate::limits::parse(l); },
                    "settings.changed" => if let Some(ai) = data.get("ai").and_then(|v| v.as_bool()) {
                        self.island.set_ai(ai);
                        // AI off = v1 weight: no web view left running
                        if !ai { slint::Timer::single_shot(std::time::Duration::ZERO, crate::chat::close); }
                        // kaito-agents starts a moment later; its pending approvals (after a restart) arrive with this
                        if ai { self.island.core_out.push(("approval.list".into(), serde_json::json!({}))); }
                    },
                    "approval.request" => if self.island.apply_approval(data) { let now = self.now(); self.over_full_screen(); self.notch.call(now); },
                    "approval.cleared" => if let Some(id) = data.get("id").and_then(|v| v.as_str()) { self.island.clear_approval(id) },
                    "chat.user" | "chat.delta" | "chat.assistant" | "chat.error" => self.island.chat_event(name, data),
                    "chat.step" => { self.island.apply_step(data); self.island.chat_event(name, data); }
                    "chat.done" => { self.island.chat_event(name, data); let now = self.now(); if self.island.apply_done(data, now) { self.notch.wake(now); } }
                    _ => {}
                },
            }
        }
        self.relayout();
        self.schedule();
        self.redraw();
    }
}

/// Quit Kaito: everything disappears at once, then kaito-core is asked to stop its agents and itself, and Kaito goes last.
/// So a Kaito opened right after never finds a core that is about to end.
fn quit() {
    // outside the menu's own callback, which called this
    slint::Timer::single_shot(std::time::Duration::ZERO, || {
        crate::menu::ui::close();
        let online = with(|a| { a.quitting = true; a.island.live == Some(true) }).unwrap_or(false);
        if !online { end(); }
        update(|_, i, _| { i.core_out.push(("core.quit".into(), serde_json::json!({}))); String::new() });
        // kaito-core gives its agents 5 s
        slint::Timer::single_shot(std::time::Duration::from_secs(7), || end());
    });
}

fn end() -> ! {
    #[cfg(target_os = "macos")]
    signals::stop();
    crate::update::hand_over();
    std::process::exit(0)
}

/// The chat is a page of the menu window.
fn open_chat(o: &ChatOpen) {
    crate::menu::ui::ask_chat(o.ask.clone(), o.chat.clone());
    with(|a| a.open_menu());
}

/// Change the notch from outside the window procedure (the dev panel), then lay out, redraw and re-arm timers.
pub fn update(f: impl FnOnce(&mut Notch, &mut Island, u64) -> String) -> String {
    with(|a| {
        let now = a.now();
        let out = f(&mut a.notch, &mut a.island, now);
        a.relayout();
        a.schedule();
        a.redraw();
        out
    }).unwrap_or_default()
}

fn create_windows(on_event: Box<dyn FnMut(Event)>) -> Result<(), String> {
    let (win, blob) = sys::create()?;
    let display = sys::display();
    let start = Instant::now();
    let mut notch = Notch::new(display.screen, 0);
    notch.reduced = sys::reduced_motion();
    notch.set_camera(display.camera, 0);
    let prefs = settings_local::path();
    notch.long_press = settings_local::long_press(&prefs);
    notch.eyes = settings_local::camera_eyes(&prefs);
    let saved_edge = settings_local::edge(&prefs).unwrap_or(crate::ink::Edge::Top);
    notch.move_to(saved_edge, 0);
    let mut isl = Island::sample();
    // no AI layer yet: the artifact's demo approval ("Builder needs you") and demo agents must not reach the real app
    isl.s.apps.clear();
    isl.s.agents.clear();
    isl.clock = clock();
    APP.with(|a| *a.borrow_mut() = Some(App {
        notch, island: isl, display, win, blob, start, last_frame: start,
        frame_on: false, tracking: false, pressed: None, cursor_last: sys::cursor(), moved_at: 0, pose: EyePose::default(),
        was_open: false, full: false, on_event, core: None, signals: None, lyrics: None, github: None, sampler: Default::default(), saved_edge, ics_pending: false, menu_writes: Default::default(), chat_reqs: Default::default(), quitting: false,
    }));
    sys::set_timer(TIMER_GAME, 2000);
    sys::started();
    with(|a| { a.relayout(); a.redraw(); a.schedule(); });
    Ok(())
}

/// What the system's events do. `win` and `mac` call these; none of them asks which system it is.
impl App {
    fn mouse_down(&mut self) {
        let (x, y) = self.cursor();
        let now = self.now();
        self.pressed = self.control_at(x, y);
        if !matches!(self.pressed, Some(Hit::Input(_))) && self.island.focus.is_some() && self.pressed.is_some() {
            // pressing another control keeps the text but leaves the field
            self.island.focus = None;
        }
        self.notch.pointer_down(x, y, self.pressed.is_some(), now);
        self.schedule();
    }

    fn mouse_move(&mut self) -> Pointer {
        let (x, y) = self.cursor();
        let now = self.now();
        if !self.tracking {
            self.tracking = true;
            self.notch.hover(true, now);
        }
        let p = match self.control_at(x, y) { None | Some(Hit::Thread) => Pointer::Arrow, Some(Hit::Input(_)) => Pointer::Text, _ => Pointer::Hand };
        self.notch.pointer_move(x, y, now);
        self.schedule();
        p
    }

    fn mouse_leave(&mut self) {
        self.tracking = false;
        let now = self.now();
        self.notch.hover(false, now);
        self.schedule();
    }

    fn mouse_up(&mut self) {
        let before = self.notch.state();
        let (x, y) = self.cursor();
        let now = self.now();
        self.notch.pointer_up(now);
        if let Some(h) = self.pressed.take() {
            if self.control_at(x, y) == Some(h) {
                let act = self.island.click(h, x, now);
                self.act(act);
            }
        }
        self.focus_if_open(before);
        self.schedule();
        self.redraw();
    }

    fn capture_lost(&mut self) {
        let now = self.now();
        self.notch.capture_lost(now);
        self.schedule();
    }

    fn double_click(&mut self) {
        let (x, y) = self.cursor();
        let now = self.now();
        let on = self.control_at(x, y).is_some();
        self.notch.double_click(on, now);
        self.schedule();
    }

    fn right_click(&mut self) { self.notch.key(Key::MenuKey, self.now()); self.schedule(); }

    /// `dy` in DIP, positive = towards older messages.
    fn wheel(&mut self, dy: f32) {
        if self.notch.state() != State::Open || self.island.tab != Tab::Chat { return; }
        let (x, y) = self.cursor();
        let now = self.now();
        self.notch.pointer_move(x, y, now); // reading is using: it does not idle shut
        self.island.thread.scroll_by(dy);
        self.schedule();
        self.redraw();
    }

    /// Another window took the keyboard.
    fn deactivated(&mut self) {
        let now = self.now();
        self.island.focus = None;
        self.notch.outside_press(now);
        self.schedule();
        self.redraw();
    }

    fn text(&mut self, s: &str) {
        let Some(id) = self.island.focus else { return };
        self.island.input_mut(id).insert(s);
        self.redraw();
    }

    fn key_down(&mut self, key: Press, m: Mods) {
        if let Some(id) = self.island.focus {
            if self.field_key(id, key, m) { self.schedule(); self.redraw(); return; }
        }
        let key = match key {
            Press::Esc => Key::Esc,
            Press::Enter => Key::Enter,
            Press::F10 if m.shift => Key::ShiftF10,
            Press::Menu => Key::MenuKey,
            _ => return,
        };
        let before = self.notch.state();
        let now = self.now();
        self.notch.key(key, now);
        self.focus_if_open(before);
        self.schedule();
    }

    /// Files come over the island; false when it cannot take them now.
    fn drag_enter(&mut self) -> bool {
        let now = self.now();
        if !self.island.drag_enter() { return false; }
        if self.notch.state() != State::Open { self.notch.set(State::Open, now); self.island.on_open(); }
        self.refresh();
        true
    }

    /// Is the pointer (stage DIP) over a place that takes the files?
    fn drag_over(&mut self, x: f32, y: f32) -> bool {
        let before = self.island.hot;
        let z = self.island.drag_over(x, y);
        if z != before { self.redraw(); }
        self.island.s.dropping && z.is_some()
    }

    fn drag_leave(&mut self) { self.island.drag_leave(); self.refresh(); }

    fn drop_files(&mut self, x: f32, y: f32, files: Vec<std::path::PathBuf>) -> bool {
        let now = self.now();
        let z = self.island.drag_over(x, y);
        match z {
            Some(z) if !files.is_empty() => { self.island.drop_files(z, files, now); if self.island.focus.is_some() { sys::focus(); } }
            _ => self.island.drag_leave(),
        }
        self.refresh();
        z.is_some()
    }

    fn refresh(&mut self) { self.relayout(); self.schedule(); self.redraw(); }

    /// Ctrl+Alt+K (Ctrl+Option+K on the Mac); a second press puts it away again.
    fn hotkey(&mut self) {
        let now = self.now();
        self.over_full_screen();
        let typing = self.notch.state() == State::Open && self.island.focus == Some(InputId::Ask);
        self.notch.key(if typing { Key::Esc } else { Key::CtrlAltK }, now);
        if self.notch.state() == State::Open { sys::focus(); } // also when it was open already
        self.schedule();
        self.redraw();
    }

    /// Mac users work full screen all day: there the shortcut and approvals bring a hidden Kaito back.
    fn over_full_screen(&mut self) {
        if MAC && self.notch.game == Some(GameMode::Hide) { self.notch.game = None; self.island.s.game = None; }
    }

    fn display_changed(&mut self) {
        self.display = sys::display();
        self.notch.reduced = sys::reduced_motion();
        let now = self.now();
        self.notch.set_screen(self.display.screen, now);
        self.notch.set_camera(self.display.camera, now);
        self.relayout();
        self.schedule();
    }

    fn power_changed(&mut self) { self.signal(Signal::Battery(signals::battery::read())); self.relayout(); self.schedule(); self.redraw(); }

    fn timer(&mut self, id: usize) {
        match id {
            TIMER_FRAME => self.frame(),
            TIMER_SECOND => {
                let now = self.now();
                if self.island.second(now) { self.notch.wake(now); }
                if self.island.refresh_meeting(crate::calendar::wall_ms()) { self.notch.wake(now); }
                self.island.clock = clock();
                sys::kill_timer(TIMER_SECOND);
                self.relayout();
                self.schedule();
                self.redraw();
            }
            TIMER_BLINK => {
                sys::kill_timer(TIMER_BLINK);
                self.schedule();
            }
            TIMER_LOOK => self.look(),
            TIMER_GAME => {
                let now = self.now();
                let on = crate::system::full_screen();
                // asked for over a full-screen app and put away again: hide once more
                let done = on && self.full && self.notch.game.is_none() && !self.notch.calm && matches!(self.notch.state(), State::Bump | State::Rest);
                if on != self.full || done {
                    self.full = on;
                    self.notch.game = on.then(|| settings_local::game(&settings_local::path()));
                    // in a real camera notch there is nothing to hide: it rests there
                    self.notch.calm = MAC && on && self.notch.cam().is_some() && self.notch.game == Some(GameMode::Hide);
                    if self.notch.calm { self.notch.game = None; self.notch.set(State::Rest, now); }
                    self.island.s.game = self.notch.game;
                    if self.notch.game.is_some() { self.notch.set(State::Pill, now); }
                    self.relayout();
                    self.schedule();
                    self.redraw();
                }
                if self.notch.game == Some(GameMode::Stats) {
                    let s = self.sampler.read();
                    self.island.s.stats = (s.cpu.round() as u8, s.gpu.unwrap_or(0.0).round() as u8, s.ram_used_gb);
                    self.relayout();
                    self.redraw();
                }
            }
            TIMER_MEET => {
                sys::kill_timer(TIMER_MEET);
                let (now, wall) = (self.now(), crate::calendar::wall_ms());
                if self.island.refresh_meeting(wall) { self.notch.wake(now); }
                self.island.request_calendar(wall);
                self.relayout();
                self.schedule();
                self.redraw();
            }
            TIMER_LYRIC => {
                sys::kill_timer(TIMER_LYRIC);
                self.relayout();
                self.schedule();
                self.redraw();
            }
            _ => {
                let now = self.now();
                self.notch.timer(now);
                self.schedule();
            }
        }
    }
}
