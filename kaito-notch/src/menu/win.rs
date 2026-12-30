//! The menu window's Windows parts: coming to the front and the folder picker.
use super::ui::MenuWindow;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use windows::Win32::{Foundation::HWND, Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE}, UI::WindowsAndMessaging::SetForegroundWindow};

pub fn front(win: &MenuWindow) {
    let Some(h) = hwnd_of(win) else { return };
    let dark = 1i32; // Kaito is always dark: so is its title bar
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4);
        let _ = SetForegroundWindow(h);
    }
}

pub fn closed() {}

/// Part of a window there would be on a screen (one may have been unplugged).
pub fn on_screen(p: slint::PhysicalPosition, s: slint::PhysicalSize) -> bool {
    use windows::Win32::{Foundation::RECT, Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL}};
    // its title bar, without the ends: enough to take hold of
    let r = RECT { left: p.x + 60, top: p.y, right: p.x + (s.width as i32 - 60).max(61), bottom: p.y + 30 };
    !unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONULL) }.is_invalid()
}

/// Asks for a folder; None when cancelled. Run it after letting go of the menu's state: it blocks.
pub fn picker(win: &MenuWindow) -> impl FnOnce() -> Option<String> + use<> {
    use windows::Win32::{System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER}, UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_PICKFOLDERS, SIGDN_FILESYSPATH}};
    let owner = hwnd_of(win);
    move || unsafe {
        let d = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS).ok()?;
        d.Show(owner).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

fn hwnd_of(win: &MenuWindow) -> Option<HWND> {
    match win.window().window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}
