//! Synced lyrics from LRCLIB (lrclib.net), cached on disk. Looked up only when the user turned lyrics on.
pub mod lrc;

use crate::signals::NowPlaying;
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::mpsc, time::{Duration, SystemTime, UNIX_EPOCH}};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lyrics { pub synced: Vec<(u64, String)>, pub plain: Option<String>, pub instrumental: bool }

#[derive(Debug)]
pub enum LyricsError { Http(String) }

/// What is looked up: only title, artist, album and duration leave the PC.
#[derive(Clone, Debug, PartialEq)]
pub struct Query { pub title: String, pub artist: String, pub album: String, pub duration_s: u64 }

impl Query {
    pub fn of(np: &NowPlaying) -> Self {
        Query { title: np.title.clone(), artist: np.artist.clone(), album: np.album.clone(), duration_s: (np.duration_ms + 500) / 1000 }
    }
    /// Cache file name / song identity: FNV-1a 64 of artist|title|duration.
    pub fn key(&self) -> String {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in format!("{}|{}|{}", self.artist, self.title, self.duration_s).bytes() { h = (h ^ b as u64).wrapping_mul(0x100000001b3); }
        format!("{h:016x}")
    }
}

/// The line showing at `pos_ms`: the last one that started. None before the first line.
pub fn line_at(lines: &[(u64, String)], pos_ms: u64) -> Option<(usize, &str)> {
    let i = lines.partition_point(|l| l.0 <= pos_ms);
    (i > 0).then(|| (i - 1, lines[i - 1].1.as_str()))
}

/// When the next line starts (song time, ms); drives a one-shot timer.
pub fn next_change_ms(lines: &[(u64, String)], pos_ms: u64) -> Option<u64> {
    lines.get(lines.partition_point(|l| l.0 <= pos_ms)).map(|l| l.0)
}

/// What the pill shows at `pos_ms`: None = the track title (before the first line).
/// An empty line starting a gap over 5 s shows "♪"; a short one keeps the line before it.
pub fn shown_at(lines: &[(u64, String)], pos_ms: u64) -> Option<String> {
    let (i, t) = line_at(lines, pos_ms)?;
    if !t.trim().is_empty() { return Some(t.to_string()); }
    let gap = lines.get(i + 1).map_or(u64::MAX, |n| n.0 - lines[i].0);
    if gap > 5000 { return Some("♪".into()); }
    lines[..i].iter().rev().find(|l| !l.1.trim().is_empty()).map(|l| l.1.clone())
}

fn from_lrclib(v: &Value) -> Lyrics {
    Lyrics {
        synced: v["syncedLyrics"].as_str().map(lrc::parse_lrc).unwrap_or_default(),
        plain: v["plainLyrics"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_string),
        instrumental: v["instrumental"].as_bool().unwrap_or(false),
    }
}

fn now_s() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
const MISS_TTL_S: u64 = 7 * 24 * 3600;

fn read_cache(path: &Path) -> Option<Option<Lyrics>> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    if v["miss"].as_bool() == Some(true) {
        return (now_s().saturating_sub(v["at"].as_u64()?) < MISS_TTL_S).then_some(None);
    }
    let synced = v["synced"].as_array()?.iter().filter_map(|l| Some((l[0].as_u64()?, l[1].as_str()?.to_string()))).collect();
    Some(Some(Lyrics { synced, plain: v["plain"].as_str().map(str::to_string), instrumental: v["instrumental"].as_bool().unwrap_or(false) }))
}

fn write_cache(path: &Path, l: &Option<Lyrics>) {
    let v = match l {
        None => json!({ "at": now_s(), "miss": true }),
        Some(l) => json!({ "at": now_s(), "synced": l.synced, "plain": l.plain, "instrumental": l.instrumental }),
    };
    if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(path, v.to_string());
}

/// HTTP GET (url, query) → body, None for 404.
pub type Get<'a> = dyn FnMut(&str, &[(&str, String)]) -> Result<Option<String>, LyricsError> + 'a;

/// Cache, then /api/get, then /api/search (a result within ±2 s). Errors are not cached.
pub fn lookup_with(q: &Query, cache_dir: &Path, get: &mut Get) -> Result<Option<Lyrics>, LyricsError> {
    let path = cache_dir.join(format!("{}.json", q.key()));
    if let Some(hit) = read_cache(&path) { return Ok(hit); }
    let exact = get("https://lrclib.net/api/get", &[
        ("track_name", q.title.clone()), ("artist_name", q.artist.clone()), ("album_name", q.album.clone()), ("duration", q.duration_s.to_string()),
    ])?;
    let found = match exact.and_then(|b| serde_json::from_str::<Value>(&b).ok()) {
        Some(v) => Some(from_lrclib(&v)),
        None => get("https://lrclib.net/api/search", &[("track_name", q.title.clone()), ("artist_name", q.artist.clone())])?
            .and_then(|b| serde_json::from_str::<Value>(&b).ok())
            .and_then(|v| v.as_array().and_then(|a| a.iter().find(|r| (r["duration"].as_f64().unwrap_or(-99.0) - q.duration_s as f64).abs() <= 2.0).map(from_lrclib))),
    };
    let found = found.filter(|l| !l.synced.is_empty() || l.plain.is_some() || l.instrumental);
    write_cache(&path, &found);
    Ok(found)
}

/// %LOCALAPPDATA%\Kiro\lyrics
pub fn cache_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Kiro").join("lyrics")
}

pub struct LyricsHandle { tx: mpsc::Sender<Query> }
impl LyricsHandle {
    pub fn request(&self, q: Query) { let _ = self.tx.send(q); }
}

/// Worker thread: blocking HTTP (5 s timeout), newest request wins. `deliver(key, lyrics)`.
pub fn start(deliver: impl Fn(String, Option<Lyrics>) + Send + 'static) -> LyricsHandle {
    let (tx, rx) = mpsc::channel::<Query>();
    std::thread::Builder::new().name("kiro-lyrics".into()).spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).user_agent(&format!("Kiro Utility/{}", env!("CARGO_PKG_VERSION"))).build();
        let mut get = |url: &str, q: &[(&str, String)]| -> Result<Option<String>, LyricsError> {
            match agent.get(url).query_pairs(q.iter().map(|(k, v)| (*k, v.as_str()))).call() {
                Ok(r) => r.into_string().map(Some).map_err(|e| LyricsError::Http(e.to_string())),
                Err(ureq::Error::Status(404, _)) => Ok(None),
                Err(e) => Err(LyricsError::Http(e.to_string())),
            }
        };
        let dir = cache_dir();
        while let Ok(mut q) = rx.recv() {
            while let Ok(newer) = rx.try_recv() { q = newer; }
            let found = lookup_with(&q, &dir, &mut get).unwrap_or(None);
            deliver(q.key(), found);
        }
    }).expect("lyrics thread");
    LyricsHandle { tx }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines() -> Vec<(u64, String)> { vec![(1000, "a".into()), (3000, "b".into()), (6000, "c".into())] }

    #[test]
    fn line_at_before_first_is_none() { assert_eq!(line_at(&lines(), 999), None); }

    #[test]
    fn line_at_exact_stamp() {
        assert_eq!(line_at(&lines(), 3000), Some((1, "b")));
        assert_eq!(line_at(&lines(), 99_000), Some((2, "c")));
    }

    #[test]
    fn next_change_after_seek_back() {
        assert_eq!(next_change_ms(&lines(), 6500), None);
        assert_eq!(next_change_ms(&lines(), 1200), Some(3000), "seeked back: next line again");
        assert_eq!(next_change_ms(&lines(), 0), Some(1000));
    }

    #[test]
    fn instrumental_gap_shows_note() {
        let l = vec![(0, "a".into()), (10_000, "".into()), (20_000, "b".into()), (22_000, "".into()), (24_000, "c".into())];
        assert_eq!(shown_at(&l, 12_000).as_deref(), Some("♪"));
        assert_eq!(shown_at(&l, 22_500).as_deref(), Some("b"), "short gap keeps the line");
    }

    #[test]
    fn cache_key_stable() {
        let q = Query { title: "T".into(), artist: "A".into(), album: "X".into(), duration_s: 200 };
        assert_eq!(q.key(), Query { album: "other album".into(), ..q.clone() }.key());
        assert_eq!(q.key(), q.clone().key(), "same song, same key on every run");
        assert_ne!(q.key(), Query { duration_s: 201, ..q.clone() }.key());
        assert_eq!(q.key().len(), 16);
    }

    #[test]
    fn lookup_uses_cache_and_search_fallback() {
        let dir = std::env::temp_dir().join(format!("kiro-lyr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let q = Query { title: "T".into(), artist: "A".into(), album: "".into(), duration_s: 200 };
        let mut calls = Vec::new();
        let mut get = |url: &str, _: &[(&str, String)]| -> Result<Option<String>, LyricsError> {
            calls.push(url.to_string());
            Ok(if url.ends_with("/get") { None } else {
                Some(r#"[{"duration":150,"syncedLyrics":"[00:01.00]wrong"},{"duration":201.4,"syncedLyrics":"[00:01.00]right"}]"#.into())
            })
        };
        let l = lookup_with(&q, &dir, &mut get).unwrap().unwrap();
        assert_eq!(l.synced, vec![(1000, "right".to_string())]);
        let l2 = lookup_with(&q, &dir, &mut get).unwrap().unwrap();
        assert_eq!(l2.synced, l.synced);
        assert_eq!(calls.len(), 2, "second lookup came from the cache");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
