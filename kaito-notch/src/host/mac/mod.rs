//! AppKit: one clear panel over the whole screen that holds the island and blob pictures, plus input, timers and the
//! clipboard. The panel takes the mouse only while the pointer is on a painted pixel, so everything else stays usable.
pub mod clipboard;
mod hotkey;
mod surface;
mod view;

pub use surface::Surface;

use super::{with, App, Display, Pointer, Wake, APP};
use crate::notch::{RectF, Screen};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::{define_class, msg_send, rc::Retained, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSNotification, NSNotificationName, NSObjectProtocol, NSRect, NSRunLoop, NSRunLoopCommonModes, NSTimer};
use objc2_quartz_core::CALayer;
use std::{cell::{Cell, RefCell}, collections::HashMap, ptr::NonNull};

thread_local! {
    static PANEL: RefCell<Option<Retained<Panel>>> = const { RefCell::new(None) };
    static TIMERS: RefCell<HashMap<usize, Retained<NSTimer>>> = RefCell::new(HashMap::new());
    /// A button went down on the island and is still held: moves belong to it wherever the pointer goes.
    static HELD: Cell<bool> = const { Cell::new(false) };
}

fn main_thread() -> MainThreadMarker { MainThreadMarker::new().expect("AppKit runs on the main thread") }

/// `f` on the app, or None while the app is already handling something (AppKit calls back from inside our own calls).
fn free<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    if APP.with(|a| a.try_borrow_mut().is_err()) { None } else { with(f) }
}

/// Like `free`, but tried again on the next loop pass instead of dropped.
fn later(f: fn(&mut App)) {
    if free(f).is_none() && APP.with(|a| a.try_borrow().is_err()) { DispatchQueue::main().exec_async(move || later(f)); }
}

/// False when another Kaito runs for this user. The lock lives until exit.
pub fn single_instance() -> bool {
    use std::os::fd::IntoRawFd;
    let dir = crate::paths::data();
    let _ = std::fs::create_dir_all(&dir);
    match std::fs::File::create(dir.join("notch.lock")) {
        Ok(f) => unsafe { libc::flock(f.into_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 },
        Err(e) => { eprintln!("single instance: {e}"); false }
    }
}

/// The screen Kaito lives on: the one with a camera notch, else the one with the menu bar.
fn ns_screen() -> Option<Retained<NSScreen>> {
    let all = NSScreen::screens(main_thread());
    all.iter().find(|s| camera(s).is_some()).or_else(|| all.firstObject())
}

/// The camera notch of a screen, from the menu bar strips macOS leaves free beside it.
fn camera(s: &NSScreen) -> Option<RectF> {
    let f = s.frame();
    // an empty strip means there is none
    let strip = |r: NSRect| (r.size.width > 0.0).then_some(((r.origin.x - f.origin.x) as f32, r.size.width as f32));
    crate::camera::from_screen(f.size.width as f32, s.safeAreaInsets().top as f32, strip(s.auxiliaryTopLeftArea()), strip(s.auxiliaryTopRightArea()))
}

/// AppKit measures from the bottom left of the first screen; Kaito from its top left.
fn first_screen_height() -> f64 { NSScreen::screens(main_thread()).firstObject().map_or(0.0, |s| s.frame().size.height) }

pub fn display() -> Display {
    let Some(s) = ns_screen() else { return Display { screen: Screen { w: 1440.0, h: 900.0, taskbar: 0.0 }, origin: (0, 0), scale: 2.0, camera: None, fake: false } };
    let (f, v, scale) = (s.frame(), s.visibleFrame(), s.backingScaleFactor());
    let top = first_screen_height() - (f.origin.y + f.size.height);
    let pretend = std::env::var("KAITO_FAKE_NOTCH").ok().and_then(|v| crate::camera::fake(&v, f.size.width as f32));
    Display {
        camera: pretend.or_else(|| camera(&s)),
        fake: pretend.is_some(),
        screen: Screen { w: f.size.width as f32, h: f.size.height as f32, taskbar: (v.origin.y - f.origin.y).max(0.0) as f32 },
        origin: ((f.origin.x * scale) as i32, (top * scale) as i32),
        scale: scale as f32,
    }
}

/// System Settings, Accessibility, "Reduce motion".
pub fn reduced_motion() -> bool { NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() }

/// No Dock icon, and starting Kaito leaves the app in use alone.
pub fn backend() -> slint::BackendSelector {
    use slint::winit_030::{winit::{event_loop::EventLoop, platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS}}};
    let mut b = EventLoop::with_user_event();
    b.with_activation_policy(ActivationPolicy::Accessory).with_activate_ignoring_other_apps(false);
    slint::BackendSelector::new().backend_name("winit".into()).with_winit_event_loop_builder(b)
}

/// Pointer in pixels from the top left, as `Display::origin` counts them.
pub fn cursor() -> (i32, i32) {
    let (p, scale) = (NSEvent::mouseLocation(), ns_screen().map_or(2.0, |s| s.backingScaleFactor()));
    ((p.x * scale) as i32, ((first_screen_height() - p.y) * scale) as i32)
}

/// Local (hour 0..24, minute).
pub fn clock_now() -> (u16, u16) {
    let m = crate::calendar::local_ms(crate::calendar::wall_ms()).rem_euclid(86_400_000) / 60_000;
    ((m / 60) as u16, (m % 60) as u16)
}

/// Repeats every `ms` until killed; setting it again restarts it.
pub fn set_timer(id: usize, ms: u32) {
    kill_timer(id);
    let tick = RcBlock::new(move |_: NonNull<NSTimer>| {
        free(|a| a.timer(id));
        point(); // the shape may have moved under a pointer that did not
    });
    let t = unsafe { NSTimer::timerWithTimeInterval_repeats_block(ms as f64 / 1000.0, true, &tick) };
    // common modes: also while a menu is open or something is dragged
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes); }
    TIMERS.with(|x| x.borrow_mut().insert(id, t));
}

pub fn kill_timer(id: usize) { if let Some(t) = TIMERS.with(|x| x.borrow_mut().remove(&id)) { t.invalidate(); } }

/// Keyboard focus to the island, without making Kaito the active app.
pub fn focus() { if let Some(p) = PANEL.with(|p| p.borrow().clone()) { p.makeKeyAndOrderFront(None); } }

/// From any thread: the main thread picks up what is queued.
pub(super) fn wake(w: Wake) {
    DispatchQueue::main().exec_async(move || later(match w { Wake::Core => App::core_msgs, Wake::Signals => App::signal_msgs }));
}

define_class!(
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "KaitoPanel"]
    struct Panel;

    impl Panel {
        /// A click on the resting island must not take the keyboard from the app in use.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool { free(|a| a.notch.state() == crate::ink::State::Open).unwrap_or(true) }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key(&self) {
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
            later(App::deactivated);
        }

        /// AppKit keeps windows below the menu bar; Kaito lives on it.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain(&self, r: NSRect, _: Option<&NSScreen>) -> NSRect { r }
    }

    unsafe impl NSObjectProtocol for Panel {}
);

/// The panel with its two pictures: island above, blob below.
pub fn create() -> Result<(Surface, Surface), String> {
    let mtm = main_thread();
    let frame = ns_screen().ok_or("no screen")?.frame();
    let panel: Retained<Panel> = unsafe {
        msg_send![super(Panel::alloc(mtm).set_ivars(())), initWithContentRect: frame,
            styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel, backing: NSBackingStoreType::Buffered, defer: false]
    };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setHidesOnDeactivate(false);
    panel.setIgnoresMouseEvents(true);
    unsafe { panel.setReleasedWhenClosed(false); }
    panel.setLevel(NSStatusWindowLevel + 2); // over the menu bar (24) and its icons (25)
    panel.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle);
    let view = view::Stage::new(mtm, frame.size);
    let root = CALayer::new();
    view.setLayer(Some(&root));
    view.setWantsLayer(true);
    let (blob, island) = (Surface::new(&root), Surface::new(&root));
    panel.setContentView(Some(&view));
    PANEL.with(|p| *p.borrow_mut() = Some(panel));
    Ok((island, blob))
}

/// Once the app exists: show the panel, watch the pointer and the screens, take the global shortcut.
pub fn started() {
    if let Some(p) = PANEL.with(|p| p.borrow().clone()) { p.orderFrontRegardless(); }
    // moves over other apps reach only a global monitor; over the panel they reach the view
    let moved = RcBlock::new(|_: NonNull<NSEvent>| point());
    let mask = NSEventMask::MouseMoved | NSEventMask::LeftMouseDragged | NSEventMask::RightMouseDragged;
    // kept for the life of the app
    std::mem::forget(NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &moved));
    let local = NSWorkspace::sharedWorkspace().notificationCenter();
    unsafe {
        observe(&objc2_foundation::NSNotificationCenter::defaultCenter(), NSApplicationDidChangeScreenParametersNotification);
        observe(&local, NSWorkspaceDidWakeNotification);
    }
    hotkey::register();
    extern "C" fn power(_: *mut std::ffi::c_void) { later(App::power_changed); }
    crate::signals::battery::watch(power);
}

/// Screens changed, or the Mac woke up (a lid may have closed meanwhile).
fn observe(center: &objc2_foundation::NSNotificationCenter, name: &NSNotificationName) {
    let b = RcBlock::new(|_: NonNull<NSNotification>| {
        if let (Some(p), Some(s)) = (PANEL.with(|p| p.borrow().clone()), ns_screen()) { p.setFrame_display(s.frame(), true); }
        later(App::display_changed);
    });
    std::mem::forget(unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &b) });
}

/// The pointer moved, or the shape did: take the mouse only on a painted pixel, and tell the app.
fn point() {
    let held = HELD.with(|h| h.get());
    let on = free(|a| {
        let at = cursor();
        let on = held || a.win.painted(at) || a.blob.painted(at);
        if on { return Some((true, a.cursor_last != at || !a.tracking)); }
        if a.tracking { a.mouse_leave(); }
        Some((false, false))
    }).flatten();
    let Some((on, moved)) = on else { return };
    if let Some(p) = PANEL.with(|p| p.borrow().clone()) { if p.ignoresMouseEvents() == on { p.setIgnoresMouseEvents(!on); } }
    if on && moved {
        match free(|a| a.mouse_move()) {
            Some(Pointer::Text) => NSCursor::IBeamCursor().set(),
            Some(Pointer::Hand) => NSCursor::pointingHandCursor().set(),
            Some(Pointer::Arrow) => NSCursor::arrowCursor().set(),
            None => {}
        }
    }
}
