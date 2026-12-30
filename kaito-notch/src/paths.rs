//! Where Kaito keeps its files. `APPDATA` / `LOCALAPPDATA` win when set (always on Windows; test isolation on the Mac),
//! the same rule as Kaito.Core's CorePaths.
use std::path::PathBuf;

fn base(var: &str, _mac: &str) -> PathBuf {
    if let Some(d) = std::env::var_os(var).filter(|d| !d.is_empty()) { return PathBuf::from(d).join("Kaito"); }
    #[cfg(target_os = "macos")]
    return PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(_mac).join("Kaito");
    #[cfg(not(target_os = "macos"))]
    PathBuf::from("Kaito")
}

/// Settings, core.json, the brain: %APPDATA%\Kaito, or ~/Library/Application Support/Kaito.
pub fn data() -> PathBuf { base("APPDATA", "Library/Application Support") }
/// Things that can be made again, and crash.log: %LOCALAPPDATA%\Kaito, or ~/Library/Caches/Kaito.
pub fn cache() -> PathBuf { base("LOCALAPPDATA", "Library/Caches") }
