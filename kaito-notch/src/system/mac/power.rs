//! Lock, sleep, restart, shut down. The menu asks first; these act at once.
use super::Action;
use std::process::Command;

/// Err = text for a toast.
pub fn run(a: Action) -> Result<(), String> {
    let events = |what: &str| Command::new("osascript").args(["-e", &format!("tell application \"System Events\" to {what}")]).spawn().map(drop).map_err(|e| e.to_string());
    match a {
        Action::Lock => lock(),
        Action::Sleep => Command::new("pmset").arg("sleepnow").spawn().map(drop).map_err(|e| e.to_string()),
        // the same request as the Apple menu: apps may still ask about unsaved work
        Action::Restart => events("restart"),
        Action::ShutDown => events("shut down"),
    }
}

/// What Ctrl+Command+Q calls. Private, so it is looked up at run time and may be missing.
fn lock() -> Result<(), String> {
    unsafe {
        let lib = libc::dlopen(c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login".as_ptr(), libc::RTLD_LAZY);
        let f = if lib.is_null() { lib } else { libc::dlsym(lib, c"SACLockScreenImmediate".as_ptr()) };
        if f.is_null() { return Err("macOS did not lock the screen".into()); }
        std::mem::transmute::<*mut libc::c_void, extern "C" fn() -> i32>(f)();
    }
    Ok(())
}
