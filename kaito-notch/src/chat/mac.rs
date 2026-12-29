//! ponytail: the chat window (WKWebView) comes after the island and the menu; until then the island says so.
use crate::core_client::CoreInfo;

pub fn is_open() -> bool { false }
pub fn open(_: &CoreInfo, _: &str, _: Option<&str>) -> Result<(), String> { Err("not in the Mac version yet".into()) }
pub fn close() {}
