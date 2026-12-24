//! Win32 host: the island and blob windows, input, timers. Shape behaviour lives in `Notch`, content in
//! `Island`; this file only turns Windows messages into their calls and redraws while something moves.
pub mod clipboard;
mod dev_panel;
mod drop;
pub mod layered;
pub mod screen;

use crate::ink::{Edge, State};
use crate::notch::{Event, GameMode, Key, Notch, RectF};
use crate::ui::eyes::{look, EyePose};
use crate::ui::island::{Action, ChatOpen, Hit, InputId, Island, Show, Tab};
use layered::Layered;
use screen::Display;
use crate::core_client::{self, CoreHandle, CoreMsg};
use crate::signals::{self, Signal, SignalsHandle};
use crate::{lyrics, settings_local};
use std::{cell::RefCell, collections::VecDeque, sync::Mutex, time::Instant};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
    },
};

const TIMER_FRAME: usize = 1;
const TIMER_DEADLINE: usize = 2;
const TIMER_SECOND: usize = 3;
const TIMER_BLINK: usize = 4;
const TIMER_LOOK: usize = 5;
const TIMER_LYRIC: usize = 6;
const TIMER_MEET: usize = 7;
/// Every 2 s: is a full-screen app running (game mode), and its stats line.
const TIMER_GAME: usize = 8;
const HOTKEY_TELL: i32 = 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Room around the island for flares (14 × 1.9) and the belly (14).
const PAD: f32 = 32.0;

struct App {
    notch: Notch,
    island: Island,
    display: Display,
    win: Layered,
    blob: Layered,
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
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

fn clock() -> String {
    let t = unsafe { GetLocalTime() };
    // toLocaleTimeString([], {hour:'numeric', minute:'2-digit'}) in en-US
    let h = match t.wHour % 12 { 0 => 12, h => h };
    format!("{h}:{:02} {}", t.wMinute, if t.wHour < 12 { "AM" } else { "PM" })
}

impl App {
    fn now(&self) -> u64 { self.start.elapsed().as_millis() as u64 }
    fn hwnd(&self) -> HWND { self.win.hwnd }

    fn cursor_px() -> (i32, i32) {
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        (p.x, p.y)
    }

    /// Cursor in stage DIP.
    fn cursor(&self) -> (f32, f32) {
        let (x, y) = Self::cursor_px();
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
        if self.notch.game == Some(GameMode::Hide) { self.win.hide(); self.blob.hide(); return; }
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
        });
        match n.blob_geo() {
            Some(b) => self.blob.present(&d, b, |c| n.paint_blob(c, t)),
            None => self.blob.hide(),
        }
    }

    /// Content size feeds the shape (artifact measure()).
    fn relayout(&mut self) {
        let (w, h) = self.island.measure(self.notch.edge());
        self.notch.set_content_size(w, h);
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
                let id = c.request(&kind, data);
                if kind.ends_with(".save") || kind.ends_with(".remove") || kind == "keys.set" || kind.starts_with("projects.keys.") { self.menu_writes.insert(id); }
                else if kind.starts_with("chat.") { self.chat_reqs.insert(id, kind); }
            }
        }
        if let Some(o) = self.island.chat_out.take() {
            // outside this borrow of the app: creating the window sends messages that can reach the island
            slint::Timer::single_shot(std::time::Duration::ZERO, move || open_chat(&o));
        }
        self.notch.input_focused = self.island.focus.is_some();
        let (hwnd, now, show) = (self.hwnd(), self.now(), self.show());
        if !self.frame_on {
            self.frame_on = true;
            self.last_frame = Instant::now();
            unsafe { SetTimer(Some(hwnd), TIMER_FRAME, 16, None); }
        }
        unsafe {
            match self.notch.next_deadline() {
                Some(t) => { SetTimer(Some(hwnd), TIMER_DEADLINE, t.saturating_sub(now).max(1) as u32, None); }
                None => { let _ = KillTimer(Some(hwnd), TIMER_DEADLINE); }
            }
            if self.island.needs_seconds(show) { SetTimer(Some(hwnd), TIMER_SECOND, 1000 - (now % 1000) as u32, None); }
            if show.pill || show.open || show.bump {
                let next = (now / 5000) * 5000 + 4700;
                let next = if next <= now { next + 5000 } else { next };
                SetTimer(Some(hwnd), TIMER_BLINK, (next - now) as u32, None);
            }
            // one-shot at the next lyric line (pause or seek re-runs schedule through the media event)
            match self.island.next_lyric_in() {
                Some(ms) => { SetTimer(Some(hwnd), TIMER_LYRIC, ms as u32 + 15, None); }
                None => { let _ = KillTimer(Some(hwnd), TIMER_LYRIC); }
            }
            // one-shot when the next meeting countdown starts (capped at 1 h: the range is re-read then)
            match self.island.next_meeting_in(crate::calendar::wall_ms()) {
                Some(ms) => { SetTimer(Some(hwnd), TIMER_MEET, (ms as u32).max(1) + 15, None); }
                None => { let _ = KillTimer(Some(hwnd), TIMER_MEET); }
            }
            if show.bump { SetTimer(Some(hwnd), TIMER_LOOK, 66, None); } else { let _ = KillTimer(Some(hwnd), TIMER_LOOK); }
        }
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
        let moving = self.notch.tick(now, dt);
        let fading = self.island.animate(self.show(), dt, self.notch.reduced);
        let anim = !self.notch.reduced && self.island.animating(self.show(), now);
        self.redraw();
        if !(moving || fading || anim) {
            self.frame_on = false;
            unsafe { let _ = KillTimer(Some(self.hwnd()), TIMER_FRAME); }
        }
    }

    /// Bump eyes: poll the global cursor (the artifact listens to mousemove on the whole page).
    fn look(&mut self) {
        let now = self.now();
        let px = Self::cursor_px();
        if px != self.cursor_last { self.cursor_last = px; self.moved_at = now; }
        let g = self.notch.island_geo();
        let pose = look(Some(self.cursor()), (g.x + g.w / 2.0, g.y + g.h / 2.0), self.notch.edge().is_side(), now, self.moved_at, self.notch.hovering());
        if pose != self.pose { self.pose = pose; self.redraw(); }
    }

    /// The open island takes focus so typing, Esc and Enter work and a press elsewhere reads as "outside".
    fn focus_if_open(&self, before: State) {
        if self.notch.state() == State::Open && before != State::Open {
            unsafe { let _ = SetForegroundWindow(self.hwnd()); }
        }
    }

    fn act(&mut self, a: Action) {
        match a {
            Action::None => {}
            Action::Relayout => self.relayout(),
            Action::OpenMenu => { self.open_menu(); (self.on_event)(Event::OpenMenu) }
            Action::OpenMenuPage(id) => { crate::menu::ui::set_page(id); self.open_menu(); (self.on_event)(Event::OpenMenu) }
            Action::Focus(_) => { self.relayout(); unsafe { let _ = SetForegroundWindow(self.hwnd()); } }
            Action::OpenUrl(u) => {
                // only web links from calendar data are opened
                if u.starts_with("https://") {
                    let w: Vec<u16> = u.encode_utf16().chain([0]).collect();
                    unsafe { ShellExecuteW(None, w!("open"), windows::core::PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL); }
                }
                self.relayout();
            }
        }
    }

    /// Keys while a text field has focus. Returns false for keys the shape should get (Esc).
    fn field_key(&mut self, id: InputId, vk: VIRTUAL_KEY) -> bool {
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let hwnd = self.hwnd();
        let now = self.now();
        let chat = self.island.tab == Tab::Chat;
        let t = self.island.input_mut(id);
        match vk {
            VK_ESCAPE if id == InputId::AddTask => { self.island.focus = None; self.island.add_open = false; return true; }
            VK_ESCAPE => { self.island.focus = None; return false; } // closes the island; the text stays
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT if chat => {
                self.island.thread.scroll_by(match vk { VK_UP => 34.0, VK_DOWN => -34.0, VK_PRIOR => 150.0, _ => -150.0 });
            }
            VK_RETURN => { self.island.submit(id, now); self.relayout(); }
            VK_BACK => t.backspace(),
            VK_DELETE => t.delete(),
            VK_LEFT if ctrl => t.word_left(shift),
            VK_RIGHT if ctrl => t.word_right(shift),
            VK_LEFT => t.left(shift),
            VK_RIGHT => t.right(shift),
            VK_HOME => t.home_select(shift),
            VK_END => t.end_select(shift),
            _ if ctrl && vk.0 == 'A' as u16 => t.select_all(),
            _ if ctrl && vk.0 == 'C' as u16 => clipboard::set(hwnd, &t.copy()),
            _ if ctrl && vk.0 == 'X' as u16 => { let s = t.cut(); clipboard::set(hwnd, &s); }
            _ if ctrl && vk.0 == 'V' as u16 => t.paste(&clipboard::get(hwnd)),
            _ if ctrl && vk.0 == 'Z' as u16 => t.undo(),
            _ => return false,
        }
        true
    }
}

fn create(class: windows::core::PCWSTR, title: windows::core::PCWSTR) -> windows::core::Result<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class, title, WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None)?.into()), None,
        )
    }
}

/// Create the windows and run the message loop. `on_event` receives menu/focus requests.
/// With `dev`, the artifact's control bar opens too and Slint's loop pumps the thread (our windows included).
pub fn run(on_event: Box<dyn FnMut(Event)>, dev: bool) -> windows::core::Result<()> {
    // Skia on the CPU: the GPU path costs ~200 MB private bytes per open menu (Task 13 measurement), the CPU path ~2 MB.
    // SLINT_BACKEND still overrides it for comparisons.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        if let Err(e) = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("skia-software".into()).select() { eprintln!("slint backend: {e}"); }
    }
    create_windows(on_event)?;
    start_core();
    start_signals();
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
        remove_event: Box::new(|id| { update(|_, i, _| { i.remove_event(&id); String::new() }); }),
        media: Box::new(|hit| { update(|_, i, now| { i.click(hit, 0.0, now); String::new() }); }),
        set_volume: Box::new(|v| {
            // the island's own volume hit: x along a 0..100 wide bar
            update(|_, i, now| { i.click(Hit::Vol(RectF { x: 0.0, y: 0.0, w: 100.0, h: 1.0 }), v as f32, now); String::new() });
        }),
        set_output: Box::new(|idx| { update(|_, i, _| { i.set_output(idx); String::new() }); }),
        refresh_limits: Box::new(|id| { update(|_, i, _| { i.refresh_limits(id.as_deref()); String::new() }); }),
        core: Box::new(|kind, data| { let kind = kind.to_string(); update(move |_, i, _| { i.core_out.push((kind, data)); String::new() }); }),
        chat: Box::new(|text| { update(|_, i, _| { i.chat_out = Some(ChatOpen { ask: text, chat: None }); String::new() }); }),
        decide: Box::new(|ok| { update(|_, i, now| { i.click(if ok { Hit::Allow } else { Hit::Deny }, 0.0, now); String::new() }); }),
        closed: Box::new(|| {}),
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
                            Some(hex) => { with(|a| clipboard::set(a.hwnd(), &hex)); format!("{hex} copied") }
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
    if let Some(s) = arg("--close-menu-at") { slint::Timer::single_shot(std::time::Duration::from_secs(s), crate::menu::ui::close); }
    // Slint's loop pumps the whole thread (our Win32 windows included), so the menu can open at any time.
    let _panel = dev.then(dev_panel::open);
    slint::run_event_loop_until_quit().expect("event loop");
    Ok(())
}

/// Signals from the media/volume thread, handed over with `WM_APP + 1`.
static SIGNALS: Mutex<VecDeque<Signal>> = Mutex::new(VecDeque::new());
const WM_SIGNALS: u32 = WM_APP + 1;
/// A WM_ACTIVATE(inactive) that arrived while a handler held APP, replayed once that handler returns.
const WM_DEACTIVATED: u32 = WM_APP + 2;

fn start_signals() {
    let Some(hwnd) = with(|a| a.hwnd().0 as isize) else { return };
    let h = signals::start(move |s| {
        SIGNALS.lock().unwrap().push_back(s);
        unsafe { let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_SIGNALS, WPARAM(0), LPARAM(0)); }
    });
    let l = lyrics::start(move |key, l| {
        SIGNALS.lock().unwrap().push_back(Signal::Lyrics(key, l));
        unsafe { let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_SIGNALS, WPARAM(0), LPARAM(0)); }
    });
    let g = crate::github::start(move |u| {
        SIGNALS.lock().unwrap().push_back(Signal::Github(u));
        unsafe { let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_SIGNALS, WPARAM(0), LPARAM(0)); }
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

/// Messages from the kaito-core client thread, handed over with `WM_APP`.
static INBOX: Mutex<VecDeque<CoreMsg>> = Mutex::new(VecDeque::new());

fn start_core() {
    let Some(hwnd) = with(|a| a.hwnd().0 as isize) else { return };
    let json = core_client::default_core_json();
    crate::system::startup::ensure_core(&json);
    let core = core_client::start(json, move |m| {
        INBOX.lock().unwrap().push_back(m);
        unsafe { let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_APP, WPARAM(0), LPARAM(0)); }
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
                    self.island.live = Some(*on);
                    if !on { self.island.core_out.clear(); self.chat_reqs.clear(); self.island.thread.lost(); }
                    self.island.request_calendar(crate::calendar::wall_ms());
                    if *on {
                        self.island.core_out.push(("ai.limits".into(), serde_json::json!({})));
                        // ai_off replies while AI is off: harmless; agents.online repeats these once kaito-agents is up
                        for kind in ["approval.list", "agents.list", "projects.list", "projects.keys.list", "keys.status", "chat.latest"] { self.island.core_out.push((kind.into(), serde_json::json!({}))); }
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
                    if let Some(v) = body.get("projects") { self.island.projects = v.clone(); }
                    if let Some(v) = body.get("keys") { self.island.keys = v.clone(); }
                    if let Some(v) = body.get("apiKeys") { self.island.api_keys = v.clone(); }
                    if let Some(v) = body.get("api") { self.island.api = v.clone(); }
                    // a new workflow API key: this reply is the only time it exists outside kaito-agents
                    if let Some(k) = body.get("created").and_then(|c| c["key"].as_str()) {
                        clipboard::set(self.hwnd(), k);
                        crate::menu::ui::toast("API key copied. Paste it into your workflow now: Kaito does not show it again.");
                    }
                    if let Some(items) = body.get("items") { self.island.set_tasks_from_core(items); }
                    if let Some(ev) = body.get("events") {
                        if self.island.set_events(ev, crate::calendar::wall_ms()) { let now = self.now(); self.notch.wake(now); }
                    }
                    if let Some(acc) = body.get("accounts") { self.island.set_accounts(acc); }
                    if let Some(l) = body.get("limits") { self.island.limits = crate::limits::parse(l); }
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
                    if self.menu_writes.remove(id) { crate::menu::ui::toast(&crate::menu::ai::refusal(body.as_str().unwrap_or_default())); }
                    // ponytail: replies are not matched to requests by id; the one ICS add in flight owns the next refusal
                    if std::mem::take(&mut self.ics_pending) {
                        let now = self.now();
                        if self.island.toast(crate::ui::island::TopKind::Low, "Kaito could not add that calendar", 4000, None, now) { self.notch.wake(now); }
                    }
                }
                CoreMsg::Event { name, data } => match name.as_str() {
                    "agents.online" => {
                        self.island.thread.restarted();
                        for kind in ["approval.list", "agents.list", "projects.list", "projects.keys.list", "chat.latest"] { self.island.core_out.push((kind.into(), serde_json::json!({}))); }
                    }
                    "keys.changed" => if let Some(k) = data.get("keys") { self.island.keys = k.clone(); },
                    "tasks.changed" => self.island.core_out.push(("tasks.list".into(), serde_json::json!({}))),
                    "calendar.changed" => self.island.request_calendar(crate::calendar::wall_ms()),
                    "ai.limits.changed" => if let Some(l) = data.get("limits") { self.island.limits = crate::limits::parse(l); },
                    "settings.changed" => if let Some(ai) = data.get("ai").and_then(|v| v.as_bool()) {
                        self.island.set_ai(ai);
                        // AI off = v1 weight: no WebView2 left running
                        if !ai { slint::Timer::single_shot(std::time::Duration::ZERO, crate::chat::close); }
                        // kaito-agents starts a moment later; its pending approvals (after a restart) arrive with this
                        if ai { self.island.core_out.push(("approval.list".into(), serde_json::json!({}))); }
                    },
                    "approval.request" => if self.island.apply_approval(data) { let now = self.now(); self.notch.wake(now); },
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

/// Change the notch from outside the window procedure (the dev panel), then lay out, redraw and re-arm timers.
fn open_chat(o: &ChatOpen) {
    let r = match core_client::read_core_json(&core_client::default_core_json()) {
        Some(core) => crate::chat::open(&core, &o.ask, o.chat.as_deref()),
        None => Err("Kaito core is not running".into()),
    };
    if let Err(e) = r { update(|_, i, now| { i.toast(crate::ui::island::TopKind::Low, &format!("Chat: {e}"), 4000, None, now); String::new() }); }
}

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

fn create_windows(on_event: Box<dyn FnMut(Event)>) -> windows::core::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(None)?;
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: inst.into(),
            lpszClassName: w!("KaitoIsland"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let island = create(w!("KaitoIsland"), w!("Kaito"))?;
        let blob = create(w!("KaitoIsland"), w!("Kaito blob"))?;
        let display = screen::primary();
        let start = Instant::now();
        let mut notch = Notch::new(display.screen, 0);
        notch.reduced = screen::reduced_motion();
        let prefs = settings_local::path();
        notch.long_press = settings_local::long_press(&prefs);
        let saved_edge = settings_local::edge(&prefs).unwrap_or(crate::ink::Edge::Top);
        notch.move_to(saved_edge, 0);
        let mut isl = Island::sample();
        // no AI layer yet: the artifact's demo approval ("Builder needs you") and demo agents must not reach the real app
        isl.s.apps.clear();
        isl.s.agents.clear();
        isl.clock = clock();
        APP.with(|a| *a.borrow_mut() = Some(App {
            notch, island: isl, display, win: Layered::new(island), blob: Layered::new(blob), start, last_frame: start,
            frame_on: false, tracking: false, pressed: None, cursor_last: App::cursor_px(), moved_at: 0, pose: EyePose::default(),
            was_open: false, on_event, core: None, signals: None, lyrics: None, github: None, sampler: Default::default(), saved_edge, ics_pending: false, menu_writes: Default::default(), chat_reqs: Default::default(),
        }));
        SetTimer(Some(island), TIMER_GAME, 2000, None);
        drop::register(island);
        if let Err(e) = RegisterHotKey(Some(island), HOTKEY_TELL, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'K' as u32) {
            // ponytail: logged only; a settings page to pick another key comes with the menu (Task 11)
            eprintln!("Ctrl+Alt+K not available (another app holds it?): {e}");
        }
        with(|a| { a.relayout(); a.redraw(); a.schedule(); });
    }
    Ok(())
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // A handler's own Win32 call (ReleaseCapture, SetCapture, SetForegroundWindow) sends a message straight back here
    // while APP is still borrowed. Our own capture change needs nothing; a deactivation is replayed afterwards.
    if APP.with(|a| a.try_borrow_mut().is_err()) {
        if msg == WM_ACTIVATE && (wp.0 & 0xffff) as u32 == WA_INACTIVE {
            unsafe { let _ = PostMessageW(Some(hwnd), WM_DEACTIVATED, WPARAM(0), LPARAM(0)); }
        }
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    let handled = match msg {
        WM_MOUSEACTIVATE => {
            let open = with(|a| a.notch.state() == State::Open).unwrap_or(false);
            return LRESULT(if open { MA_ACTIVATE } else { MA_NOACTIVATE } as isize);
        }
        WM_LBUTTONDOWN => with(|a| {
            unsafe { SetCapture(hwnd); }
            let (x, y) = a.cursor();
            let now = a.now();
            a.pressed = a.control_at(x, y);
            if !matches!(a.pressed, Some(Hit::Input(_))) && a.island.focus.is_some() && a.pressed.is_some() {
                // pressing another control keeps the text but leaves the field
                a.island.focus = None;
            }
            a.notch.pointer_down(x, y, a.pressed.is_some(), now);
            a.schedule();
        }),
        WM_MOUSEMOVE => with(|a| {
            let (x, y) = a.cursor();
            let now = a.now();
            if !a.tracking {
                a.tracking = true;
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe { let _ = TrackMouseEvent(&mut t); }
                a.notch.hover(true, now);
            }
            let cur = match a.control_at(x, y) { None | Some(Hit::Thread) => IDC_ARROW, Some(Hit::Input(_)) => IDC_IBEAM, _ => IDC_HAND };
            unsafe { if let Ok(c) = LoadCursorW(None, cur) { SetCursor(Some(c)); } }
            a.notch.pointer_move(x, y, now);
            a.schedule();
        }),
        WM_MOUSEWHEEL => with(|a| {
            if a.notch.state() != State::Open || a.island.tab != Tab::Chat { return; }
            let (x, y) = a.cursor();
            let now = a.now();
            a.notch.pointer_move(x, y, now); // reading is using: it does not idle shut
            a.island.thread.scroll_by((wp.0 >> 16) as u16 as i16 as f32 / 120.0 * 51.0);
            a.schedule();
            a.redraw();
        }),
        WM_SETCURSOR => Some(()),
        WM_MOUSELEAVE => with(|a| {
            a.tracking = false;
            let now = a.now();
            a.notch.hover(false, now);
            a.schedule();
        }),
        WM_LBUTTONUP => with(|a| {
            let before = a.notch.state();
            let (x, y) = a.cursor();
            let now = a.now();
            a.notch.pointer_up(now);
            unsafe { let _ = ReleaseCapture(); }
            if let Some(h) = a.pressed.take() {
                if a.control_at(x, y) == Some(h) {
                    let act = a.island.click(h, x, now);
                    a.act(act);
                }
            }
            a.focus_if_open(before);
            a.schedule();
            a.redraw();
        }),
        WM_CAPTURECHANGED => with(|a| {
            if HWND(lp.0 as _) != hwnd {
                let now = a.now();
                a.notch.capture_lost(now);
                a.schedule();
            }
        }),
        WM_LBUTTONDBLCLK => with(|a| {
            let (x, y) = a.cursor();
            let now = a.now();
            let on = a.control_at(x, y).is_some();
            a.notch.double_click(on, now);
            a.schedule();
        }),
        WM_RBUTTONUP => with(|a| { a.notch.key(Key::MenuKey, a.now()); a.schedule(); }),
        WM_ACTIVATE | WM_DEACTIVATED => with(|a| {
            if msg == WM_DEACTIVATED || (wp.0 & 0xffff) as u32 == WA_INACTIVE {
                let now = a.now();
                a.island.focus = None;
                a.notch.outside_press(now);
                a.schedule();
                a.redraw();
            }
        }),
        WM_CHAR => with(|a| {
            let Some(id) = a.island.focus else { return };
            let c = wp.0 as u32;
            // control characters (Ctrl+letters, Backspace, Enter, Esc) arrive as WM_KEYDOWN
            if c < 0x20 || c == 0x7f { return; }
            if let Some(ch) = char::from_u32(c) {
                a.island.input_mut(id).insert(&ch.to_string());
            } else if (0xD800..0xDC00).contains(&c) {
                // ponytail: surrogate pairs (emoji panel) arrive as two WM_CHARs; hold the high half on the input
                HIGH.with(|h| h.set(c as u16));
                return;
            } else if (0xDC00..0xE000).contains(&c) {
                let hi = HIGH.with(|h| h.replace(0));
                let s = String::from_utf16_lossy(&[hi, c as u16]);
                a.island.input_mut(id).insert(&s);
            }
            a.redraw();
        }),
        WM_KEYDOWN | WM_SYSKEYDOWN => with(|a| {
            let vk = VIRTUAL_KEY(wp.0 as u16);
            if let Some(id) = a.island.focus {
                if a.field_key(id, vk) { a.schedule(); a.redraw(); return; }
            }
            let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            let key = match vk {
                VK_ESCAPE => Some(Key::Esc),
                VK_RETURN => Some(Key::Enter),
                VK_F10 if shift => Some(Key::ShiftF10),
                VK_APPS => Some(Key::MenuKey),
                _ => None,
            };
            if let Some(k) = key {
                let before = a.notch.state();
                let now = a.now();
                a.notch.key(k, now);
                a.focus_if_open(before);
                a.schedule();
            }
        }),
        WM_HOTKEY if wp.0 as i32 == HOTKEY_TELL => with(|a| {
            let now = a.now();
            // a second press puts it away again
            let typing = a.notch.state() == State::Open && a.island.focus == Some(InputId::Ask);
            a.notch.key(if typing { Key::Esc } else { Key::CtrlAltK }, now);
            if a.notch.state() == State::Open { unsafe { let _ = SetForegroundWindow(hwnd); } } // also when it was open already
            a.schedule();
            a.redraw();
        }),
        WM_TIMER => with(|a| match wp.0 {
            TIMER_FRAME => a.frame(),
            TIMER_SECOND => {
                let now = a.now();
                a.island.second(now);
                if a.island.refresh_meeting(crate::calendar::wall_ms()) { a.notch.wake(now); }
                a.island.clock = clock();
                unsafe { let _ = KillTimer(Some(a.hwnd()), TIMER_SECOND); }
                a.relayout();
                a.schedule();
                a.redraw();
            }
            TIMER_BLINK => {
                unsafe { let _ = KillTimer(Some(a.hwnd()), TIMER_BLINK); }
                a.schedule();
            }
            TIMER_LOOK => a.look(),
            TIMER_GAME => {
                let now = a.now();
                let on = crate::system::full_screen();
                if on != a.notch.game.is_some() {
                    a.notch.game = on.then(|| settings_local::game(&settings_local::path()));
                    a.island.s.game = a.notch.game;
                    if on { a.notch.set(State::Pill, now); }
                    a.relayout();
                    a.schedule();
                    a.redraw();
                }
                if a.notch.game == Some(GameMode::Stats) {
                    let s = a.sampler.read();
                    a.island.s.stats = (s.cpu.round() as u8, s.gpu.unwrap_or(0.0).round() as u8, s.ram_used_gb);
                    a.relayout();
                    a.redraw();
                }
            }
            TIMER_MEET => {
                unsafe { let _ = KillTimer(Some(a.hwnd()), TIMER_MEET); }
                let (now, wall) = (a.now(), crate::calendar::wall_ms());
                if a.island.refresh_meeting(wall) { a.notch.wake(now); }
                a.island.request_calendar(wall);
                a.relayout();
                a.schedule();
                a.redraw();
            }
            TIMER_LYRIC => {
                unsafe { let _ = KillTimer(Some(a.hwnd()), TIMER_LYRIC); }
                a.relayout();
                a.schedule();
                a.redraw();
            }
            _ => {
                let now = a.now();
                a.notch.timer(now);
                a.schedule();
            }
        }),
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => with(|a| {
            a.display = screen::primary();
            a.notch.reduced = screen::reduced_motion();
            let now = a.now();
            a.notch.set_screen(a.display.screen, now);
            a.relayout();
            a.schedule();
        }),
        WM_APP => with(|a| a.core_msgs()),
        WM_SIGNALS => with(|a| a.signal_msgs()),
        // PBT_APMPOWERSTATUSCHANGE: AC plugged/unplugged or a battery step
        WM_POWERBROADCAST if wp.0 == 0xA => with(|a| { a.signal(Signal::Battery(signals::battery::read())); a.relayout(); a.schedule(); a.redraw(); }),
        WM_DESTROY => {
            if with(|a| a.win.hwnd == hwnd).unwrap_or(false) {
                unsafe { PostQuitMessage(0); }
                let _ = slint::quit_event_loop();
            }
            None
        }
        _ => None,
    };
    if handled.is_some() && msg != WM_DESTROY && msg != WM_SETTINGCHANGE && msg != WM_DPICHANGED && msg != WM_ACTIVATE {
        return LRESULT(if msg == WM_SETCURSOR { 1 } else { 0 });
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

thread_local! {
    static HIGH: std::cell::Cell<u16> = const { std::cell::Cell::new(0) };
}
