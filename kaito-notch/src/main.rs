// Release builds are a GUI program: no console window. Logs still reach a redirected stderr.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Kaito: the notch (island) app and its menu, the native port of the original HTML prototype.
// Flags: --dev (the artifact's control bar), --open-menu-at N / --close-menu-at N (seconds; measurement runs).
fn main() -> windows::core::Result<()> {
    // --dev opens the artifact's control bar beside the notch
    let dev = std::env::args().any(|a| a == "--dev");
    // one notch per session: the shortcut or sign-in starting a second copy just exits (the handle lives until exit)
    let _one = unsafe { windows::Win32::System::Threading::CreateMutexW(None, true, windows::core::w!("Local\\Kaito.Notch")) }?;
    if unsafe { windows::Win32::Foundation::GetLastError() } == windows::Win32::Foundation::ERROR_ALREADY_EXISTS { return Ok(()); }
    // a GUI release has no console, so a panic (panic=abort) would vanish without a trace: append it to crash.log
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("{} {info}\n{}\n", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            std::backtrace::Backtrace::force_capture());
        eprint!("{msg}");
        if let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Kaito")) {
            let _ = std::fs::create_dir_all(&dir);
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("crash.log")) { let _ = f.write_all(msg.as_bytes()); }
        }
    }));
    kaito_notch::host::run(Box::new(|e| eprintln!("event: {e:?}")), dev)
}
