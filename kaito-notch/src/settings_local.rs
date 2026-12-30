//! Utility-only settings in %APPDATA%\Kaito\notch.json (kaito-core keeps the shared ones).
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub fn path() -> PathBuf {
    crate::paths::data().join("notch.json")
}

/// One key; None = never set (or no file).
pub fn get(p: &Path, key: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()?;
    v.get(key).cloned()
}

/// Keeps any other keys in the file.
pub fn set(p: &Path, key: &str, val: Value) -> std::io::Result<()> {
    let mut v: Value = std::fs::read_to_string(p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}));
    if !v.is_object() { v = json!({}); }
    v[key] = val;
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    std::fs::write(p, serde_json::to_string_pretty(&v)?)
}

/// None = not asked yet.
pub fn lyrics(p: &Path) -> Option<bool> { get(p, "lyrics")?.as_bool() }
pub fn set_lyrics(p: &Path, on: bool) -> std::io::Result<()> { set(p, "lyrics", json!(on)) }

pub const EDGES: [(crate::ink::Edge, &str); 4] =
    [(crate::ink::Edge::Top, "top"), (crate::ink::Edge::Bottom, "bottom"), (crate::ink::Edge::Left, "left"), (crate::ink::Edge::Right, "right")];

/// Menu hold time in ms; "longPress": 0 = off. Default 500.
pub fn long_press(p: &Path) -> Option<u64> {
    match get(p, "longPress").and_then(|v| v.as_u64()) { Some(0) => None, Some(ms) => Some(ms), None => Some(500) }
}
/// The watched GitHub repository, "owner/name"; None = off.
pub fn github(p: &Path) -> Option<String> { crate::github::parse_repo(get(p, "github")?.as_str()?).ok()? }
pub fn edge(p: &Path) -> Option<crate::ink::Edge> {
    let v = get(p, "edge")?;
    EDGES.iter().find(|(_, id)| v.as_str() == Some(id)).map(|(e, _)| *e)
}
/// Kaito's eyes stay beside the camera notch. Default on.
pub fn camera_eyes(p: &Path) -> bool { get(p, "cameraEyes").and_then(|v| v.as_bool()).unwrap_or(true) }
/// The two-note sounds when AI work ends or needs you. Default on.
pub fn sounds(p: &Path) -> bool { get(p, "sounds").and_then(|v| v.as_bool()).unwrap_or(true) }
/// Asks GitHub once a day for a newer Kaito. Default on.
pub fn auto_update(p: &Path) -> bool { get(p, "autoUpdate").and_then(|v| v.as_bool()).unwrap_or(true) }
/// What a full-screen app does to Kaito: "stats" shows CPU/GPU/RAM, anything else hides it.
pub fn game(p: &Path) -> crate::notch::GameMode {
    if get(p, "game").and_then(|v| v.as_str().map(str::to_owned)).as_deref() == Some("stats") { crate::notch::GameMode::Stats } else { crate::notch::GameMode::Hide }
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip_keeps_other_keys() {
        let p = std::env::temp_dir().join(format!("kaito-notch-{}.json", std::process::id()));
        std::fs::write(&p, r#"{"other": 1}"#).unwrap();
        assert_eq!(super::lyrics(&p), None);
        super::set_lyrics(&p, true).unwrap();
        assert_eq!(super::lyrics(&p), Some(true));
        assert!(std::fs::read_to_string(&p).unwrap().contains("other"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn notch_prefs_default_and_parse() {
        let p = std::env::temp_dir().join(format!("kaito-notch-prefs-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&p);
        assert_eq!(super::long_press(&p), Some(500));
        assert_eq!(super::edge(&p), None);
        assert!(super::camera_eyes(&p));
        assert!(super::sounds(&p));
        assert_eq!(super::game(&p), crate::notch::GameMode::Hide);
        super::set(&p, "longPress", serde_json::json!(0)).unwrap();
        super::set(&p, "cameraEyes", serde_json::json!(false)).unwrap();
        assert!(!super::camera_eyes(&p));
        super::set(&p, "edge", serde_json::json!("left")).unwrap();
        super::set(&p, "game", serde_json::json!("stats")).unwrap();
        assert_eq!(super::long_press(&p), None);
        assert_eq!(super::edge(&p), Some(crate::ink::Edge::Left));
        assert_eq!(super::game(&p), crate::notch::GameMode::Stats);
        let _ = std::fs::remove_file(&p);
    }
}
