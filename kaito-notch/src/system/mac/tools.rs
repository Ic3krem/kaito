//! Capture tools: the Mac's own Screenshot app takes pictures and recordings.
pub const SCREENSHOT: &str = "/System/Applications/Utilities/Screenshot.app";
pub const RECORD: &str = SCREENSHOT;
pub const BT_SETTINGS: &str = "x-apple.systempreferences:com.apple.BluetoothSettings";

/// Fixed targets above only; never user text.
pub fn open(target: &str) -> Result<(), String> {
    if super::shell(target.as_ref()) { Ok(()) } else { Err("macOS could not open Screenshot".into()) }
}

/// Needs the screen recording permission, so not in the first Mac version.
pub fn colour_under_cursor() -> Option<String> { None }
