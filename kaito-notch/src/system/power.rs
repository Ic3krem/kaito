//! Lock, sleep, restart, shut down. The menu asks first; these act at once.
use super::Action;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;

/// Err = text for a toast.
pub fn run(a: Action) -> Result<(), String> {
    match a {
        Action::Lock => unsafe { LockWorkStation() }.map_err(|e| e.message()),
        // hibernate=false, force=false: apps may still block sleep, as with Start → Sleep
        Action::Sleep => if unsafe { SetSuspendState(false, false, false) } { Ok(()) } else { Err("Windows did not go to sleep".into()) },
        // shutdown.exe holds the shutdown privilege for us; /t 0 = now, apps get the normal close request
        Action::Restart | Action::ShutDown => {
            let flag = if a == Action::Restart { "/r" } else { "/s" };
            std::process::Command::new("shutdown").args([flag, "/t", "0"]).spawn().map(drop).map_err(|e| e.to_string())
        }
    }
}
