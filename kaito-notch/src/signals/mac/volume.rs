//! Volume, mute and the list of outputs, from Core Audio.
use super::super::Output;
use objc2::rc::Retained;
use objc2_foundation::NSString;
use std::ffi::c_void;

#[repr(C)]
pub struct Address { selector: u32, scope: u32, element: u32 }
type Listener = extern "C" fn(u32, u32, *const Address, *mut c_void) -> i32;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(id: u32, a: *const Address, qualifier: u32, q: *const c_void, size: *mut u32) -> i32;
    fn AudioObjectGetPropertyData(id: u32, a: *const Address, qualifier: u32, q: *const c_void, size: *mut u32, out: *mut c_void) -> i32;
    fn AudioObjectSetPropertyData(id: u32, a: *const Address, qualifier: u32, q: *const c_void, size: u32, data: *const c_void) -> i32;
    fn AudioObjectAddPropertyListener(id: u32, a: *const Address, f: Listener, data: *mut c_void) -> i32;
    fn AudioObjectRemovePropertyListener(id: u32, a: *const Address, f: Listener, data: *mut c_void) -> i32;
}

const fn code(s: &[u8; 4]) -> u32 { u32::from_be_bytes(*s) }
const SYSTEM: u32 = 1;
const fn global(selector: &[u8; 4]) -> Address { Address { selector: code(selector), scope: code(b"glob"), element: 0 } }
const fn output(selector: &[u8; 4]) -> Address { Address { selector: code(selector), scope: code(b"outp"), element: 0 } }
/// The slider in the menu bar: one value also for outputs that only have left and right.
const VOLUME: Address = output(b"vmvc");
const MUTE: Address = output(b"mute");
const DEFAULT: Address = global(b"dOut");
const DEVICES: Address = global(b"dev#");

/// `T` is a plain number, or a pointer Core Audio fills in.
fn get<T: Copy + Default>(id: u32, a: &Address) -> Option<T> {
    let (mut v, mut n) = (T::default(), size_of::<T>() as u32);
    (unsafe { AudioObjectGetPropertyData(id, a, 0, std::ptr::null(), &mut n, (&raw mut v).cast()) } == 0 && n as usize == size_of::<T>()).then_some(v)
}

fn set<T>(id: u32, a: &Address, v: T) -> bool { unsafe { AudioObjectSetPropertyData(id, a, 0, std::ptr::null(), size_of::<T>() as u32, (&raw const v).cast()) == 0 } }

fn size(id: u32, a: &Address) -> u32 {
    let mut n = 0;
    if unsafe { AudioObjectGetPropertyDataSize(id, a, 0, std::ptr::null(), &mut n) } == 0 { n } else { 0 }
}

fn text(id: u32, selector: &[u8; 4]) -> Option<String> {
    let s: usize = get(id, &global(selector))?;
    // a CFString we own, which is an NSString
    unsafe { Retained::from_raw(s as *mut NSString) }.map(|s| s.to_string())
}

/// The output in use, or None without one.
pub fn current() -> Option<u32> { get(SYSTEM, &DEFAULT).filter(|d| *d != 0) }

/// (level 0..=100, muted). None for outputs whose volume the Mac does not control, such as many HDMI screens.
pub fn read(id: u32) -> Option<(u8, bool)> {
    let v: f32 = get(id, &VOLUME)?;
    Some(((v * 100.0).round().clamp(0.0, 100.0) as u8, get(id, &MUTE) == Some(1u32)))
}

/// Raising the volume also ends mute, as the keys do.
pub fn set_level(id: u32, level: u8) {
    set(id, &VOLUME, level.min(100) as f32 / 100.0);
    if level > 0 && get(id, &MUTE) == Some(1u32) { set(id, &MUTE, 0u32); }
}

pub fn outputs() -> Vec<Output> {
    let mut ids = vec![0u32; size(SYSTEM, &DEVICES) as usize / 4];
    let mut n = (ids.len() * 4) as u32;
    if unsafe { AudioObjectGetPropertyData(SYSTEM, &DEVICES, 0, std::ptr::null(), &mut n, ids.as_mut_ptr().cast()) } != 0 { return Vec::new(); }
    ids.truncate(n as usize / 4);
    let now = current();
    // microphones have no output streams
    ids.into_iter().filter(|d| size(*d, &output(b"stm#")) > 0)
        .map(|d| Output { id: text(d, b"uid ").unwrap_or_default(), name: text(d, b"lnam").unwrap_or_else(|| "Output".into()), default: Some(d) == now }).collect()
}

/// `f` runs on a Core Audio thread with `data`, which must live as long as the app.
pub fn watch_devices(f: Listener, data: *mut c_void) { for a in [&DEFAULT, &DEVICES] { unsafe { AudioObjectAddPropertyListener(SYSTEM, a, f, data); } } }
pub fn watch_level(id: u32, f: Listener, data: *mut c_void) { for a in [&VOLUME, &MUTE] { unsafe { AudioObjectAddPropertyListener(id, a, f, data); } } }
pub fn unwatch_level(id: u32, f: Listener, data: *mut c_void) { for a in [&VOLUME, &MUTE] { unsafe { AudioObjectRemovePropertyListener(id, a, f, data); } } }
