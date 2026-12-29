//! Battery from IOKit's power sources, the ones the menu bar shows. `watch` reports changes, so nothing polls.
use super::Power;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_core_foundation::{kCFRunLoopCommonModes, CFRetained, CFRunLoop, CFRunLoopSource};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use std::{ffi::c_void, ptr::NonNull};

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> *mut AnyObject;
    fn IOPSCopyPowerSourcesList(info: *const AnyObject) -> *mut NSArray<AnyObject>;
    fn IOPSGetPowerSourceDescription(info: *const AnyObject, source: *const AnyObject) -> *const NSDictionary<NSString>;
    fn IOPSNotificationCreateRunLoopSource(f: extern "C" fn(*mut c_void), context: *mut c_void) -> *mut CFRunLoopSource;
}

/// None = a Mac without a battery. Mice and other accessories are power sources too, so only the built-in one counts.
pub fn read() -> Option<Power> {
    // the two "Copy" results are ours to release; the description belongs to `info`
    let info = unsafe { Retained::from_raw(IOPSCopyPowerSourcesInfo()) }?;
    let list = unsafe { Retained::from_raw(IOPSCopyPowerSourcesList(&*info)) }?;
    list.iter().find_map(|s| {
        let d = unsafe { IOPSGetPowerSourceDescription(&*info, &*s).as_ref() }?;
        let text = |k: &str| d.objectForKey(&NSString::from_str(k)).and_then(|v| v.downcast::<NSString>().ok()).map(|v| v.to_string());
        let num = |k: &str| d.objectForKey(&NSString::from_str(k)).and_then(|v| v.downcast::<NSNumber>().ok()).map(|v| v.as_i64());
        if text("Type")? != "InternalBattery" { return None; }
        let (now, max) = (num("Current Capacity")?, num("Max Capacity")?);
        if max <= 0 { return None; }
        Some(Power { percent: (now * 100 / max).clamp(0, 100) as u8, charging: num("Is Charging") == Some(1), on_ac: text("Power Source State")? == "AC Power" })
    })
}

/// Calls `f` on the main thread when the level, the charger or the time left changes.
pub fn watch(f: extern "C" fn(*mut c_void)) {
    let Some(src) = NonNull::new(unsafe { IOPSNotificationCreateRunLoopSource(f, std::ptr::null_mut()) }) else { return };
    let src: CFRetained<CFRunLoopSource> = unsafe { CFRetained::from_raw(src) };
    if let Some(main) = CFRunLoop::main() { main.add_source(Some(&src), unsafe { kCFRunLoopCommonModes }); }
}
