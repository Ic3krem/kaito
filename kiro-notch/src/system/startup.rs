//! "Start Kiro when Windows starts": one value under HKCU\...\Run, the same place Task Manager's Startup apps lists.
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Kiro");

pub fn enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

/// What sign-in runs: the repo's start-kiro.ps1 (starts kiro-core, then this app) when it sits above the exe, else this exe.
pub fn command(exe: &std::path::Path) -> String {
    match exe.ancestors().map(|d| d.join("tools").join("start-kiro.ps1")).find(|p| p.is_file()) {
        Some(ps) => format!(r#"powershell.exe -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File "{}""#, ps.display()),
        None => format!(r#""{}""#, exe.display()),
    }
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
    fn command_prefers_the_start_script() {
        let exe = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("release").join("kiro-utility.exe");
        assert!(super::command(&exe).contains(r"tools\start-kiro.ps1"));
        assert_eq!(super::command(std::path::Path::new(r"C:\nowhere\k.exe")), r#""C:\nowhere\k.exe""#);
    }
}
