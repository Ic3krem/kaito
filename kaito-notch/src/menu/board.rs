//! The Tasks page's Agents tab: hand-offs as kaito-agents tracks them (agents/board.mjs) and the terminal sessions, in five columns.
use serde_json::Value;

pub const COLUMNS: [&str; 5] = ["To do", "Working", "Needs you", "Says done", "Checked"];

/// `id` is empty for a terminal session: Kaito only watches those. `chat` = the chat it belongs to.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Card { pub id: String, pub chat: String, pub title: String, pub who: String, pub line: String, pub dot: &'static str }

/// `sessions` = View::ai_sessions (name, tool, status, state).
pub fn columns(board: &Value, sessions: &[(String, String, String, String)]) -> [Vec<Card>; 5] {
    let mut out: [Vec<Card>; 5] = Default::default();
    let mut cards: Vec<&Value> = board.as_array().into_iter().flatten().collect();
    cards.sort_by_key(|c| -c["at"].as_i64().unwrap_or(0));
    for c in cards {
        let s = |k: &str| c[k].as_str().unwrap_or_default().to_string();
        // a failed hand-off is the owner's to look at
        let (col, dot) = match c["state"].as_str() { Some("working") => (1, "ok"), Some("needs") => (2, "r"), Some("failed") => (2, "w"), Some("done") => (3, ""), Some("checked") => (4, "ok"), _ => (0, "") };
        let proof = match c["files"].as_u64().unwrap_or(0) { 0 => "No file changes seen".to_string(), 1 => "1 file changed".into(), n => format!("{n} files changed") };
        let line = match col {
            0 => "Waiting its turn".into(),
            1 => "Working now".into(),
            2 if dot == "w" => format!("Failed: {}", s("note")),
            2 => s("note"),
            _ if c["look"] == true => ["Answered, look only".to_string(), s("note")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "),
            _ => [proof, if c["tests"] == true { "tests ran".into() } else { "no test run seen".into() }, s("note")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "),
        };
        let join = |v: Vec<String>, by: &str| v.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(by);
        // two short lines: who, then on what
        let who = join(vec![s("agent"), join(vec![s("model"), s("project")], " · ")], "\n");
        out[col].push(Card { id: s("id"), chat: s("chatId"), title: s("title"), who, line, dot });
    }
    for (name, tool, line, state) in sessions {
        let (col, dot) = match state.as_str() { "waiting" => (2, "r"), "quiet" => (1, "w"), "working" => (1, "ok"), _ => (3, "") };
        out[col].push(Card { title: name.clone(), who: format!("{tool} · in a terminal"), line: line.clone(), dot, ..Default::default() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_land_by_state_with_their_proof() {
        let b = serde_json::json!([
            {"id":"a","chatId":"c1","state":"done","title":"Build","agent":"Main","model":"Claude Opus 5.6","project":"Site","files":2,"tests":true,"note":"","at":2},
            {"id":"b","state":"failed","title":"Look up","agent":"Researcher","model":"","project":"","files":0,"tests":false,"note":"Stopped","at":1},
            {"id":"q","state":"todo","title":"Next","at":3}, {"id":"z","state":"checked","title":"Old","files":0,"tests":false,"at":0}, {"id":"l","state":"checked","look":true,"title":"Plan","at":-1}]);
        let c = columns(&b, &[("site".into(), "Codex".into(), "No result from Bash".into(), "quiet".into())]);
        assert_eq!(c.each_ref().map(Vec::len), [1, 1, 1, 1, 2]);
        assert_eq!((c[3][0].who.as_str(), c[3][0].line.as_str(), c[3][0].chat.as_str()), ("Main\nClaude Opus 5.6 · Site", "2 files changed, tests ran", "c1"));
        assert_eq!((c[2][0].line.as_str(), c[2][0].dot), ("Failed: Stopped", "w"));
        assert_eq!((c[1][0].id.as_str(), c[1][0].dot), ("", "w"));
        assert_eq!(c[4][0].line, "No file changes seen, no test run seen");
        assert_eq!(c[4][1].line, "Answered, look only");
    }
}
