//! Live system signals for the island: the current media session, master volume + outputs, battery.
//! Media and volume live on one MTA thread (`thread`), battery is read on demand (`battery::read`).
#[cfg_attr(target_os = "macos", path = "mac/battery.rs")]
pub mod battery;
#[cfg_attr(target_os = "macos", path = "mac/thread.rs")]
mod thread;
#[cfg(any(test, target_os = "macos"))]
mod nowplaying;

pub use thread::{start, SignalsHandle};
#[cfg(target_os = "macos")]
pub use thread::stop;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq)]
pub struct NowPlaying {
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub position_at: Instant,
    pub rate: f32,
    pub playing: bool,
    /// Encoded cover bytes (≤ 512 KB), decoded by Skia on the UI thread.
    pub cover: Option<Vec<u8>>,
}

impl NowPlaying {
    /// Position now: extrapolated while playing, frozen while paused, never past the end.
    pub fn position_now(&self, now: Instant) -> u64 {
        let p = if self.playing {
            self.position_ms + (now.saturating_duration_since(self.position_at).as_millis() as f64 * self.rate as f64) as u64
        } else { self.position_ms };
        if self.duration_ms > 0 { p.min(self.duration_ms) } else { p }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output { pub id: String, pub name: String, pub default: bool }

/// One app Windows lists as playing or paused (the menu's Media chips). `current` = the one the notch controls.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaSession { pub app: String, pub title: String, pub playing: bool, pub current: bool }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power { pub percent: u8, pub charging: bool, pub on_ac: bool }

#[derive(Clone, Debug, PartialEq)]
pub enum Signal {
    Media(Option<NowPlaying>),
    /// The Mac's music helper no longer works on this macOS version.
    NoMedia,
    /// `user_change`: not caused by our own slider (so the toast only shows for keys / other apps).
    Volume { level: u8, muted: bool, user_change: bool },
    Outputs(Vec<Output>),
    Sessions(Vec<MediaSession>),
    /// None = desktop (no system battery).
    Battery(Option<Power>),
    /// From the lyrics worker: (song key, lyrics or None when LRCLIB has none).
    Lyrics(String, Option<crate::lyrics::Lyrics>),
    /// From the GitHub watcher.
    Github(crate::github::Update),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaCmd { PlayPause, Next, Previous, SetVolume(u8) }

/// "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" → "Spotify", "chrome.exe" → "Chrome", "MSEdge" → "MSEdge".
pub fn app_name(app_id: &str) -> String {
    let s = app_id.rsplit('!').next().unwrap_or(app_id);
    let s = s.rsplit('\\').next().unwrap_or(s);
    let s = s.strip_suffix(".exe").or_else(|| s.strip_suffix(".EXE")).unwrap_or(s);
    let mut c = s.chars();
    match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn np(playing: bool, pos: u64, dur: u64, at: Instant) -> NowPlaying {
        NowPlaying { app_id: "x".into(), app_name: "X".into(), title: "t".into(), artist: "a".into(), album: String::new(), duration_ms: dur, position_ms: pos, position_at: at, rate: 1.0, playing, cover: None }
    }

    #[test]
    fn position_now_extrapolates_while_playing() {
        let t0 = Instant::now();
        assert_eq!(np(true, 10_000, 200_000, t0).position_now(t0 + Duration::from_millis(2_500)), 12_500);
        let mut fast = np(true, 0, 200_000, t0);
        fast.rate = 2.0;
        assert_eq!(fast.position_now(t0 + Duration::from_secs(3)), 6_000);
    }

    #[test]
    fn position_now_frozen_when_paused() {
        let t0 = Instant::now();
        assert_eq!(np(false, 10_000, 200_000, t0).position_now(t0 + Duration::from_secs(60)), 10_000);
    }

    #[test]
    fn position_now_clamped_to_duration() {
        let t0 = Instant::now();
        assert_eq!(np(true, 199_000, 200_000, t0).position_now(t0 + Duration::from_secs(5)), 200_000);
    }

    #[test]
    fn app_names() {
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(app_name("chrome.exe"), "Chrome");
        assert_eq!(app_name(r"C:\Program Files\foo\vlc.exe"), "Vlc");
        assert_eq!(app_name(""), "");
    }
}
