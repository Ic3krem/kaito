//! "Open Kaito at login": the app's own entry under System Settings, General, Login Items. Also starts Kaito.Core.
use objc2::{msg_send, rc::Retained, runtime::{AnyClass, AnyObject}};
use objc2_foundation::NSError;
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering}, Mutex}, time::{Duration, Instant}};

#[link(name = "ServiceManagement", kind = "framework")]
unsafe extern "C" {}

fn service() -> Option<Retained<AnyObject>> { let c = AnyClass::get(c"SMAppService")?; unsafe { msg_send![c, mainAppService] } }

/// What macOS last said. It can take seconds to answer, so the window never waits for it.
static ON: AtomicBool = AtomicBool::new(false);

/// The last answer; asks again in the background, and the menu shows the new one at its next refresh.
pub fn enabled() -> bool {
    static ASKING: AtomicBool = AtomicBool::new(false);
    static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
    let due = ASKED.lock().unwrap().is_none_or(|t| t.elapsed() > Duration::from_secs(5));
    if due && !ASKING.swap(true, Ordering::Relaxed) {
        std::thread::spawn(|| {
            ON.store(status(), Ordering::Relaxed);
            *ASKED.lock().unwrap() = Some(Instant::now());
            ASKING.store(false, Ordering::Relaxed);
        });
    }
    ON.load(Ordering::Relaxed)
}

fn status() -> bool {
    const ENABLED: isize = 1;
    service().is_some_and(|s| { let v: isize = unsafe { msg_send![&*s, status] }; v == ENABLED })
}

pub fn set(on: bool) -> Result<(), String> {
    let s = service().ok_or("macOS has no login items")?;
    let r: Result<(), Retained<NSError>> = if on { unsafe { msg_send![&*s, registerAndReturnError: _] } } else { unsafe { msg_send![&*s, unregisterAndReturnError: _] } };
    r.map_err(|e| e.localizedDescription().to_string())?;
    ON.store(status(), Ordering::Relaxed); // the user just clicked: waiting is fine, and approval may still be needed
    Ok(())
}

/// Kaito.Core, agents/index.js and the music helper: in the app's Resources, beside the binary, or in the repo above it.
pub fn find(exe: &Path, name: &str, repo: &str) -> Option<PathBuf> {
    let d = exe.parent()?;
    [d.join("../Resources").join(name), d.join(name)].into_iter().chain(d.ancestors().map(|a| a.join(repo))).find(|p| p.is_file())
}

/// Start Kaito.Core unless one already answers on the port in core.json.
pub fn ensure_core(core_json: &Path) {
    enabled(); // ask early, so the menu already knows
    use std::process::{Command, Stdio};
    let alive = crate::core_client::read_core_json(core_json).is_some_and(|i|
        std::net::TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, i.port).into(), std::time::Duration::from_millis(300)).is_ok());
    if alive { return; }
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(core) = find(&exe, "Kaito.Core", "out/core-pub/Kaito.Core") else { return eprintln!("Kaito.Core not found") };
    let mut cmd = Command::new(core);
    if let Some(agents) = find(&exe, "agents/index.js", "agents/index.js") { cmd.arg("--agents").arg(agents); }
    if let Err(e) = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() { eprintln!("could not start Kaito.Core: {e}"); }
}
