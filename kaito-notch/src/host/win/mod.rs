//! Win32: the island and blob windows, their messages, timers and the clipboard.
pub mod clipboard;
mod drop;
mod layered;
mod screen;

pub use layered::Layered as Surface;
pub use screen::{primary as display, reduced_motion};

use super::{with, Mods, Pointer, Press, Wake, APP};
use crate::ink::State;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const HOTKEY_TELL: i32 = 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_SIGNALS: u32 = WM_APP + 1;
/// A WM_ACTIVATE(inactive) that arrived while a handler held APP, replayed once that handler returns.
const WM_DEACTIVATED: u32 = WM_APP + 2;

/// The island window (an HWND), for timers, focus, the clipboard and wake-ups from other threads.
static ISLAND: AtomicIsize = AtomicIsize::new(0);
fn hwnd() -> HWND { HWND(ISLAND.load(Ordering::Relaxed) as *mut _) }

/// False when another Kaito runs in this session. The mutex handle lives until exit.
pub fn single_instance() -> bool {
    match unsafe { CreateMutexW(None, true, w!("Local\\Kaito.Notch")) } {
        Ok(_) => (unsafe { GetLastError() }) != ERROR_ALREADY_EXISTS,
        Err(e) => { eprintln!("single instance: {e}"); false }
    }
}

pub fn backend() -> slint::BackendSelector { slint::BackendSelector::new().backend_name("winit".into()) }

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe { let _ = GetCursorPos(&mut p); }
    (p.x, p.y)
}

/// Local (hour 0..24, minute).
pub fn clock_now() -> (u16, u16) { let t = unsafe { GetLocalTime() }; (t.wHour, t.wMinute) }

/// Repeats every `ms` until killed; setting it again restarts it.
pub fn set_timer(id: usize, ms: u32) { unsafe { SetTimer(Some(hwnd()), id, ms, None); } }
pub fn kill_timer(id: usize) { unsafe { let _ = KillTimer(Some(hwnd()), id); } }

/// Keyboard focus to the island.
pub fn focus() { unsafe { let _ = SetForegroundWindow(hwnd()); } }

/// From any thread: the UI thread picks up what is queued.
pub(super) fn wake(w: Wake) {
    let msg = match w { Wake::Core => WM_APP, Wake::Signals => WM_SIGNALS };
    unsafe { let _ = PostMessageW(Some(hwnd()), msg, WPARAM(0), LPARAM(0)); }
}

fn window(class: windows::core::PCWSTR, title: windows::core::PCWSTR) -> windows::core::Result<HWND> {
    unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class, title, WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None)?.into()), None,
        )
    }
}

/// The island and blob windows.
pub fn create() -> Result<(Surface, Surface), String> {
    let make = || -> windows::core::Result<(HWND, HWND)> {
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
        }
        Ok((window(w!("KaitoIsland"), w!("Kaito"))?, window(w!("KaitoIsland"), w!("Kaito blob"))?))
    };
    let (island, blob) = make().map_err(|e| e.to_string())?;
    ISLAND.store(island.0 as isize, Ordering::Relaxed);
    Ok((Surface::new(island), Surface::new(blob)))
}

/// Once the app exists: dropped files and the global shortcut.
pub fn started() {
    drop::register(hwnd());
    if let Err(e) = unsafe { RegisterHotKey(Some(hwnd()), HOTKEY_TELL, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'K' as u32) } {
        // ponytail: logged only; a settings page to pick another key comes with the menu (Task 11)
        eprintln!("Ctrl+Alt+K not available (another app holds it?): {e}");
    }
}

fn press(vk: VIRTUAL_KEY) -> Option<Press> {
    Some(match vk {
        VK_ESCAPE => Press::Esc, VK_RETURN => Press::Enter, VK_BACK => Press::Back, VK_DELETE => Press::Delete,
        VK_LEFT => Press::Left, VK_RIGHT => Press::Right, VK_UP => Press::Up, VK_DOWN => Press::Down,
        VK_PRIOR => Press::PageUp, VK_NEXT => Press::PageDown, VK_HOME => Press::Home, VK_END => Press::End,
        VK_F10 => Press::F10, VK_APPS => Press::Menu,
        VIRTUAL_KEY(c @ 0x41..=0x5A) => Press::Letter(c as u8 as char),
        _ => return None,
    })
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
        WM_LBUTTONDOWN => with(|a| { unsafe { SetCapture(hwnd); } a.mouse_down(); }),
        WM_MOUSEMOVE => with(|a| {
            if !a.tracking {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe { let _ = TrackMouseEvent(&mut t); }
            }
            let cur = match a.mouse_move() { Pointer::Arrow => IDC_ARROW, Pointer::Text => IDC_IBEAM, Pointer::Hand => IDC_HAND };
            unsafe { if let Ok(c) = LoadCursorW(None, cur) { SetCursor(Some(c)); } }
        }),
        WM_MOUSEWHEEL => with(|a| a.wheel((wp.0 >> 16) as u16 as i16 as f32 / 120.0 * 51.0)),
        WM_SETCURSOR => Some(()),
        WM_MOUSELEAVE => with(|a| a.mouse_leave()),
        WM_LBUTTONUP => with(|a| { unsafe { let _ = ReleaseCapture(); } a.mouse_up(); }),
        WM_CAPTURECHANGED => with(|a| if HWND(lp.0 as _) != hwnd { a.capture_lost(); }),
        WM_LBUTTONDBLCLK => with(|a| a.double_click()),
        WM_RBUTTONUP => with(|a| a.right_click()),
        WM_ACTIVATE | WM_DEACTIVATED => with(|a| if msg == WM_DEACTIVATED || (wp.0 & 0xffff) as u32 == WA_INACTIVE { a.deactivated(); }),
        WM_CHAR => with(|a| {
            if a.island.focus.is_none() { return; }
            let c = wp.0 as u32;
            // control characters (Ctrl+letters, Backspace, Enter, Esc) arrive as WM_KEYDOWN
            if c < 0x20 || c == 0x7f { return; }
            if let Some(ch) = char::from_u32(c) {
                a.text(&ch.to_string());
            } else if (0xD800..0xDC00).contains(&c) {
                // ponytail: surrogate pairs (emoji panel) arrive as two WM_CHARs; hold the high half on the input
                HIGH.with(|h| h.set(c as u16));
            } else if (0xDC00..0xE000).contains(&c) {
                let hi = HIGH.with(|h| h.replace(0));
                a.text(&String::from_utf16_lossy(&[hi, c as u16]));
            }
        }),
        WM_KEYDOWN | WM_SYSKEYDOWN => with(|a| {
            let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
            let ctrl = held(VK_CONTROL);
            if let Some(p) = press(VIRTUAL_KEY(wp.0 as u16)) { a.key_down(p, Mods { cmd: ctrl, shift: held(VK_SHIFT), word: ctrl }); }
        }),
        WM_HOTKEY if wp.0 as i32 == HOTKEY_TELL => with(|a| a.hotkey()),
        WM_TIMER => with(|a| a.timer(wp.0)),
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => with(|a| a.display_changed()),
        WM_APP => with(|a| a.core_msgs()),
        WM_SIGNALS => with(|a| a.signal_msgs()),
        // PBT_APMPOWERSTATUSCHANGE: AC plugged/unplugged or a battery step
        WM_POWERBROADCAST if wp.0 == 0xA => with(|a| a.power_changed()),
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
