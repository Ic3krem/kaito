//! "Start Kaito when Windows starts": one value under HKCU\...\Run, the same place Task Manager's Startup apps lists.
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Kaito");

pub fn enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

/// What sign-in runs: this exe. It starts Kaito.Core itself (see `ensure_core`), so no script or console is involved.
pub fn command(exe: &std::path::Path) -> String { format!(r#""{}""#, exe.display()) }

/// Kaito.Core beside the exe (installed / release folder) or the repo's out\core-pub above it, with agents\index.js the same way.
fn find(exe: &std::path::Path, beside: &str, repo: &str) -> Option<std::path::PathBuf> {
    let d = exe.parent()?;
    std::iter::once(d.join(beside)).chain(d.ancestors().map(|a| a.join(repo))).find(|p| p.is_file())
}

/// Start Kaito.Core with no window unless one already answers on the port in core.json.
/// CREATE_NO_WINDOW gives core (and the Node it starts) a hidden console, so nothing pops a terminal.
pub fn ensure_core(core_json: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let alive = crate::core_client::read_core_json(core_json).is_some_and(|i|
        std::net::TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, i.port).into(), std::time::Duration::from_millis(300)).is_ok());
    if alive { return; }
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(core) = find(&exe, "Kaito.Core.exe", r"out\core-pub\Kaito.Core.exe") else { return eprintln!("Kaito.Core.exe not found") };
    let mut cmd = std::process::Command::new(core);
    if let Some(agents) = find(&exe, r"agents\index.js", r"agents\index.js") { cmd.arg("--agents").arg(agents); }
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if let Err(e) = cmd.creation_flags(CREATE_NO_WINDOW).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null()).spawn() { eprintln!("could not start Kaito.Core: {e}"); }
}

pub fn set(on: bool) -> Result<(), String> {
    let r = unsafe {
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let cmd: Vec<u16> = command(&exe).encode_utf16().chain([0]).collect();
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(cmd.as_ptr().cast()), (cmd.len() * 2) as u32)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if r.is_ok() || !on && r == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(HSTRING::from(r.to_hresult().message()).to_string()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn command_is_the_exe_itself() {
        assert_eq!(super::command(std::path::Path::new(r"C:\nowhere\k.exe")), r#""C:\nowhere\k.exe""#);
    }

    #[test]
    fn finds_core_in_the_repo_build() {
        let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("release").join("kaito.exe");
        assert!(super::find(&exe, "nope.exe", r"agents\index.js").is_some_and(|p| p.ends_with(r"agents\index.js")));
    }
}
