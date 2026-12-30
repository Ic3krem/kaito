//! Ctrl+Option+K from any app. Carbon's hot keys are the one system call for this that needs no permission.
use super::{later, App};
use std::ffi::c_void;

#[repr(C)]
struct EventTypeSpec { class: u32, kind: u32 }
#[repr(C)]
struct EventHotKeyId { signature: u32, id: u32 }

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(target: *mut c_void, f: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32, n: usize, types: *const EventTypeSpec, data: *mut c_void, out: *mut *mut c_void) -> i32;
    fn RegisterEventHotKey(key: u32, mods: u32, id: EventHotKeyId, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
}

const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const CONTROL: u32 = 0x1000;
const OPTION: u32 = 0x0800;
const KEY_K: u32 = 40;

extern "C" fn pressed(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 { later(App::hotkey); 0 }

pub fn register() {
    let mut key = std::ptr::null_mut();
    let r = unsafe {
        let target = GetApplicationEventTarget();
        InstallEventHandler(target, pressed, 1, &EventTypeSpec { class: KEYBOARD, kind: HOT_KEY_PRESSED }, std::ptr::null_mut(), std::ptr::null_mut());
        RegisterEventHotKey(KEY_K, CONTROL | OPTION, EventHotKeyId { signature: u32::from_be_bytes(*b"KAIT"), id: 1 }, target, 0, &mut key)
    };
    if r != 0 { eprintln!("Ctrl+Option+K not available (another app holds it?): {r}"); }
}
