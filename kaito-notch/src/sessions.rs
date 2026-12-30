//! Claude Code and Codex sessions on this computer as kaito-agents reads them (`agents.sessions` reply, `sessions.changed` event).
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Session {
    pub id: String,
    /// "Claude" or "Codex"
    pub tool: String,
    pub name: String,
    /// waiting | quiet | working | stopped | done
    pub state: String,
    pub text: String,
    /// When this state began, Unix ms.
    pub since: i64,
    /// How long the finished turn took, ms; None = unknown.
    pub took: Option<i64>,
}

/// A turn shorter than this ends without a toast or sound: you are most likely looking at it.
const SHORT: i64 = 30_000;

pub fn parse(v: &Value) -> Vec<Session> {
    let s = |o: &Value, k: &str| o[k].as_str().unwrap_or_default().to_string();
    v.as_array().into_iter().flatten().filter(|o| o["id"].is_string()).map(|o| Session {
        id: s(o, "id"), tool: s(o, "tool"), name: s(o, "name"), state: s(o, "state"), text: s(o, "text"),
        since: o["since"].as_i64().unwrap_or(0), took: o["took"].as_i64(),
    }).collect()
}

impl Session {
    pub fn needs_you(&self) -> bool { matches!(self.state.as_str(), "waiting" | "quiet") }

    /// "Running Bash · 12 min", "Says done · 2 files edited, tests ran · 4 min ago"
    pub fn line(&self, now: i64) -> String {
        let m = (now - self.since).max(0) / 60_000;
        if matches!(self.state.as_str(), "done" | "stopped") { return format!("{} · {}", self.text, crate::limits::age(self.since, now)); }
        match m { 0 => self.text.clone(), 1..=59 => format!("{} · {m} min", self.text), _ => format!("{} · {} h", self.text, m / 60) }
    }
}

/// The sessions of `new` that just began to need you, and those that just finished a longer turn.
pub fn changes<'a>(old: &[Session], new: &'a [Session]) -> (Vec<&'a Session>, Vec<&'a Session>) {
    let was = |s: &Session| old.iter().find(|o| o.id == s.id).map(|o| o.state.as_str());
    let ask = new.iter().filter(|s| s.needs_you() && was(s) != Some(s.state.as_str())).collect();
    let done = new.iter().filter(|s| s.state == "done" && was(s).is_some_and(|w| w != "done" && w != "stopped") && s.took.is_none_or(|t| t >= SHORT)).collect();
    (ask, done)
}
