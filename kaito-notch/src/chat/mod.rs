//! The AI chat page: the page in the repo's `chat/` (shipped beside the app) in the system's own web view, laid over the menu
//! window (menu/ui.rs) and made only when that page is opened, so its memory is used only then. It talks
//! to kaito-core itself with the core token from the URL hash.
use std::path::PathBuf;

use crate::core_client::CoreInfo;

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod sys;
#[cfg(windows)]
#[path = "win.rs"]
mod sys;
pub use sys::{close, hide, open, place};

/// Where the web view sits in its window, in px from the top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

/// Must match kaito-core's CoreServer.ChatOrigin: the only browser origin core accepts.
const ORIGIN: &str = if cfg!(target_os = "macos") { "kaito-chat://app" } else { "https://kaito-chat.example" };

/// The page URL. The token rides in the hash, which never leaves the WebView (not sent in any request).
pub fn url(core: &CoreInfo, ask: &str, chat: Option<&str>) -> String {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let mut u = format!("{ORIGIN}/index.html#port={}&token={}", core.port, enc(&core.token));
    if !ask.trim().is_empty() { u += &format!("&ask={}", enc(ask)); }
    if let Some(c) = chat { u += &format!("&chat={}", enc(c)); }
    u
}

/// `chat/` beside kaito.exe (release zip) or in the Mac app's Resources; in a dev build, the repo's `chat/`.
fn folder() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.parent()?.join(if cfg!(target_os = "macos") { "../Resources/chat" } else { "chat" });
    #[cfg(debug_assertions)] // release exes must not carry the builder's repo path
    let dev = Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../chat")));
    #[cfg(not(debug_assertions))]
    let dev = None;
    std::iter::once(exe).chain(dev).find(|p| p.join("index.html").is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_carries_port_token_and_encoded_ask() {
        let c = CoreInfo { port: 51234, token: "ab_-9".into(), pid: 1 };
        assert_eq!(url(&c, "", None), format!("{ORIGIN}/index.html#port=51234&token=ab_-9"));
        assert_eq!(url(&c, "", Some("c1")), format!("{ORIGIN}/index.html#port=51234&token=ab_-9&chat=c1"));
        assert_eq!(url(&c, "fix #2 & <ship> ü", None), format!("{ORIGIN}/index.html#port=51234&token=ab_-9&ask=fix%20%232%20%26%20%3Cship%3E%20%C3%BC"));
        assert_eq!(url(&c, "  ", None), url(&c, "", None));
    }

    #[test]
    #[cfg(debug_assertions)]
    fn dev_build_finds_repo_chat_folder() {
        assert!(folder().is_some_and(|p| p.join("render.mjs").is_file()));
    }
}
