//! The menu window's Mac parts: Kaito is an ordinary app (Dock, Cmd-Tab) while the window is open, and the folder picker.
use super::ui::MenuWindow;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSAppearance, NSAppearanceNameDarkAqua, NSApplication, NSApplicationActivationPolicy, NSModalResponseOK, NSOpenPanel};

/// The notch never makes Kaito the active app, so the window has to: it needs the keyboard.
pub fn front(_: &MenuWindow) {
    let Some(m) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(m);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    app.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref()); // Kaito is always dark: so is its title bar
    #[allow(deprecated)] // the new call only asks nicely, and only exists since macOS 14
    app.activateIgnoringOtherApps(true);
}

/// Back to a notch without a Dock icon.
pub fn closed() {
    if let Some(m) = MainThreadMarker::new() { NSApplication::sharedApplication(m).setActivationPolicy(NSApplicationActivationPolicy::Accessory); }
}

/// macOS moves a window that would be off every screen by itself.
pub fn on_screen(_: slint::PhysicalPosition, _: slint::PhysicalSize) -> bool { true }

/// Asks for a folder; None when cancelled. Run it after letting go of the menu's state: it blocks.
pub fn picker(_: &MenuWindow) -> impl FnOnce() -> Option<String> + use<> {
    || {
        let p = NSOpenPanel::openPanel(MainThreadMarker::new()?);
        p.setCanChooseDirectories(true);
        p.setCanChooseFiles(false);
        if p.runModal() != NSModalResponseOK { return None; }
        Some(p.URL()?.path()?.to_string())
    }
}
