//! The menu window's Windows parts: no taskbar button, outside presses, the folder picker.
use super::ui::{close_soon, MenuWindow};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::WindowsAndMessaging::{
        CallNextHookEx, GetAncestor, GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId, SetWindowLongPtrW,
        SetWindowsHookExW, UnhookWindowsHookEx, WindowFromPoint, GA_ROOT, GWL_EXSTYLE, HHOOK, MSLLHOOKSTRUCT, WH_MOUSE_LL,
        WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WS_EX_TOOLWINDOW,
    },
};

/// Watches whether the menu is still the window in use.
pub struct Front { hwnd: Option<HWND>, hook: Option<HHOOK> }

impl Front {
    pub fn new(win: &MenuWindow) -> Self {
        let hwnd = hwnd_of(win);
        if let Some(h) = hwnd {
            // no taskbar button: the menu belongs to the notch
            unsafe { SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE) | WS_EX_TOOLWINDOW.0 as isize); }
        }
        // Windows often won't give the menu the foreground when the notch opens it, so the foreground check alone misses
        // outside presses: a low-level mouse hook (this thread's message loop) sees every press while the menu is open.
        Front { hwnd, hook: unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(outside_press), None, 0) }.ok() }
    }
    /// Is the menu in front? None = unknown.
    pub fn has(&self) -> Option<bool> { self.hwnd.map(|h| unsafe { GetForegroundWindow() } == h) }
    pub fn release(&mut self) { if let Some(h) = self.hook.take() { unsafe { let _ = UnhookWindowsHookEx(h); } } }
    /// Asks for a folder; None when cancelled. Run it after letting go of the menu's state: it blocks.
    pub fn picker(&self) -> impl FnOnce() -> Option<String> + use<> {
        use windows::Win32::{System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER}, UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_PICKFOLDERS, SIGDN_FILESYSPATH}};
        let owner = self.hwnd;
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
}

/// A press on a window of another process closes the menu. Kaito's own windows (notch, menu, chat, folder picker) don't.
unsafe extern "system" fn outside_press(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        let pt = unsafe { (*(l.0 as *const MSLLHOOKSTRUCT)).pt };
        let root = unsafe { GetAncestor(WindowFromPoint(pt), GA_ROOT) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(root, Some(&mut pid)) };
        if pid != std::process::id() { close_soon(); }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

fn hwnd_of(win: &MenuWindow) -> Option<HWND> {
    match win.window().window_handle().window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}
