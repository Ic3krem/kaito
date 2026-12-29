//! The menu window's Mac parts: is it still in front, and the folder picker.
use super::ui::MenuWindow;
use objc2::{rc::Retained, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSModalResponseOK, NSOpenPanel, NSView, NSWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;

/// Watches whether the menu is still the window in use.
pub struct Front { win: Option<Retained<NSWindow>> }

impl Front {
    pub fn new(win: &MenuWindow) -> Self {
        // the notch never makes Kaito the active app, so the menu has to: it needs the keyboard
        if let Some(m) = MainThreadMarker::new() { #[allow(deprecated)] NSApplication::sharedApplication(m).activateIgnoringOtherApps(true); }
        Front { win: ns_window(win) }
    }
    /// Is the menu in front? None = unknown.
    pub fn has(&self) -> Option<bool> { self.win.as_ref().map(|w| w.isKeyWindow()) }
    pub fn release(&mut self) {}
    /// Asks for a folder; None when cancelled. Run it after letting go of the menu's state: it blocks.
    pub fn picker(&self) -> impl FnOnce() -> Option<String> + use<> {
        || {
            let p = NSOpenPanel::openPanel(MainThreadMarker::new()?);
            p.setCanChooseDirectories(true);
            p.setCanChooseFiles(false);
            if p.runModal() != NSModalResponseOK { return None; }
            Some(p.URL()?.path()?.to_string())
        }
    }
}

fn ns_window(win: &MenuWindow) -> Option<Retained<NSWindow>> {
    match win.window().window_handle().window_handle().ok()?.as_raw() {
        // the view belongs to the live Slint window
        RawWindowHandle::AppKit(h) => unsafe { h.ns_view.cast::<NSView>().as_ref() }.window(),
        _ => None,
    }
}
