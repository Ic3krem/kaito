//! What `mediaremote-adapter.pl … stream --micros` prints: one JSON line per change. Pure, so it is tested everywhere.
use super::NowPlaying;
use serde_json::{Map, Value};
use std::time::Instant;

#[derive(Default)]
pub struct Stream { state: Map<String, Value> }

impl Stream {
    /// Takes one line. True when the cover changed. None = not a line of ours.
    pub fn line(&mut self, l: &str) -> Option<bool> {
        let v: Value = serde_json::from_str(l).ok()?;
        let new = v.get("payload")?.as_object()?;
        let before = self.state.get("artworkData").cloned();
        if v["diff"].as_bool() != Some(true) { self.state.clear(); }
        for (k, x) in new { if x.is_null() { self.state.remove(k); } else { self.state.insert(k.clone(), x.clone()); } }
        Some(before.as_ref() != self.state.get("artworkData"))
    }

    fn text(&self, k: &str) -> String { self.state.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string() }
    fn num(&self, k: &str) -> f64 { self.state.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) }

    /// Base64.
    pub fn cover(&self) -> Option<&str> { self.state.get("artworkData")?.as_str() }
    /// Web pages play through a helper of the browser; the parent is the app people know.
    pub fn app_id(&self) -> String { let p = self.text("parentApplicationBundleIdentifier"); if p.is_empty() { self.text("bundleIdentifier") } else { p } }

    /// `wall_us`: now, in microseconds since 1970. None = nothing plays.
    pub fn now_playing(&self, wall_us: f64, app_name: String, cover: Option<Vec<u8>>) -> Option<NowPlaying> {
        let title = self.text("title");
        if title.is_empty() { return None; }
        let playing = self.state.get("playing").and_then(|v| v.as_bool()).unwrap_or(false);
        let rate = match self.num("playbackRate") { r if r > 0.0 => r, _ => 1.0 };
        let duration_ms = (self.num("durationMicros").max(0.0) / 1000.0) as u64;
        // the position belongs to the moment in `timestamp`
        let at = self.num("timestampEpochMicros");
        let since = if playing && at > 0.0 { (wall_us - at).max(0.0) * rate } else { 0.0 };
        let position_ms = ((self.num("elapsedTimeMicros").max(0.0) + since) / 1000.0) as u64;
        Some(NowPlaying {
            app_id: self.app_id(), app_name, title, artist: self.text("artist"), album: self.text("album"), duration_ms,
            position_ms: if duration_ms > 0 { position_ms.min(duration_ms) } else { position_ms },
            position_at: Instant::now(), rate: rate as f32, playing, cover,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = r#"{"type":"data","diff":false,"payload":{"bundleIdentifier":"com.apple.WebKit.GPU","parentApplicationBundleIdentifier":"com.apple.Safari","playing":true,"title":"Neon","artist":"Ana","durationMicros":200000000,"elapsedTimeMicros":10000000,"timestampEpochMicros":1000000,"playbackRate":1,"artworkData":"aGk="}}"#;

    #[test]
    fn full_line_then_changes() {
        let mut s = Stream::default();
        assert_eq!(s.line(FULL), Some(true));
        let n = s.now_playing(3_500_000.0, "Safari".into(), None).unwrap();
        assert_eq!((n.title.as_str(), n.artist.as_str(), n.app_id.as_str(), n.duration_ms, n.position_ms, n.playing), ("Neon", "Ana", "com.apple.Safari", 200_000, 12_500, true));
        // paused: the clock does not run on, and the cover is the same one
        assert_eq!(s.line(r#"{"type":"data","diff":true,"payload":{"playing":false,"playbackRate":0,"elapsedTimeMicros":20000000}}"#), Some(false));
        let n = s.now_playing(99_000_000.0, "Safari".into(), None).unwrap();
        assert_eq!((n.position_ms, n.playing, n.rate), (20_000, false, 1.0));
        assert_eq!(s.line(r#"{"diff":true,"payload":{"artworkData":null}}"#), Some(true));
        assert_eq!(s.cover(), None);
    }

    #[test]
    fn past_the_end_nothing_and_rubbish() {
        let mut s = Stream::default();
        s.line(FULL);
        assert_eq!(s.now_playing(1e15, String::new(), None).unwrap().position_ms, 200_000);
        assert_eq!(s.line(r#"{"type":"data","diff":false,"payload":{}}"#), Some(true));
        assert!(s.now_playing(0.0, String::new(), None).is_none());
        for l in ["", "null", "not json", r#"{"payload":3}"#] { assert_eq!(s.line(l), None, "{l}"); }
    }
}
