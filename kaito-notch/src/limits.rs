//! AI plan limits as kaito-agents reads them and kaito-core relays them (`ai.limits` reply, `ai.limits.changed` event).
//! Shown on the AI connections page and the Home card. A missing source has a note and no bars, never 0%.
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Bar { pub label: String, pub pct: u8, pub resets: Option<i64> }

#[derive(Clone, Debug, PartialEq, Default)]
pub struct AiLimit {
    pub id: String,
    pub name: String,
    pub plan: String,
    /// ok | off (not installed, signed out, not running) | error (read failed)
    pub status: String,
    pub note: String,
    pub source: String,
    /// When the source was read, Unix ms.
    pub at: i64,
    pub bars: Vec<Bar>,
}

/// The `limits` array; entries without an id are skipped.
pub fn parse(v: &Value) -> Vec<AiLimit> {
    let s = |o: &Value, k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    v.as_array().into_iter().flatten().filter_map(|o| {
        let id = s(o, "id");
        (!id.is_empty()).then(|| AiLimit {
            name: s(o, "name"), plan: s(o, "plan"), status: s(o, "status"), note: s(o, "note"), source: s(o, "source"),
            at: o.get("at").and_then(Value::as_i64).unwrap_or(0),
            bars: o.get("bars").and_then(Value::as_array).into_iter().flatten().filter_map(|b| Some(Bar {
                label: s(b, "label"),
                pct: b.get("pct")?.as_f64()?.clamp(0.0, 100.0).round() as u8,
                resets: b.get("resets").and_then(Value::as_i64),
            })).take(2).collect(),
            id,
        })
    }).collect()
}

/// "just now", "4 min ago", "2 h ago".
pub fn age(at: i64, now: i64) -> String {
    let m = (now - at).max(0) / 60_000;
    match m { 0 => "just now".into(), 1..=59 => format!("{m} min ago"), _ => format!("{} h ago", m / 60) }
}

/// "resets in 45 min", "resets in 3 h 10 min", "resets in 4 days"; None once past or unknown.
pub fn resets_in(resets: Option<i64>, now: i64) -> Option<String> {
    let m = (resets? - now) / 60_000;
    if m <= 0 { return None; }
    Some(match m {
        1..=59 => format!("resets in {m} min"),
        60..=1439 if m % 60 == 0 => format!("resets in {} h", m / 60),
        60..=1439 => format!("resets in {} h {} min", m / 60, m % 60),
        _ => format!("resets in {} days", (m + 720) / 1440),
    })
}

/// The notch's Limits card: sources with numbers first, then failed reads; "off" sources (not installed, signed out,
/// no plan) are left to the AI connections page. At most `n`.
pub fn notch_rows(l: &[AiLimit], n: usize) -> Vec<&AiLimit> {
    let mut v: Vec<_> = l.iter().filter(|x| !x.bars.is_empty() || x.status == "error").collect();
    v.sort_by_key(|x| x.bars.is_empty());
    v.truncate(n);
    v
}

/// "42 · 62%" (one figure per bar), or "can't read" when there are none.
pub fn short(l: &AiLimit) -> String {
    if l.bars.is_empty() { return "can't read".into(); }
    format!("{}%", l.bars.iter().map(|b| b.pct.to_string()).collect::<Vec<_>>().join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_items_and_skips_bad_ones() {
        let v = json!([
            {"id":"claude","name":"Claude","plan":"Team","status":"ok","source":"Claude Code","at":1000,"bars":[{"label":"5-hour","pct":20.6,"resets":5000},{"label":"Weekly","pct":19,"resets":null}]},
            {"name":"no id"},
            {"id":"antigravity","name":"Antigravity","status":"off","note":"Not running.","bars":[]}
        ]);
        let l = parse(&v);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].bars, vec![Bar { label: "5-hour".into(), pct: 21, resets: Some(5000) }, Bar { label: "Weekly".into(), pct: 19, resets: None }]);
        assert_eq!((l[1].status.as_str(), l[1].bars.len()), ("off", 0));
        assert!(parse(&json!({"x":1})).is_empty());
    }

    #[test]
    fn notch_rows_skip_off_and_put_numbers_first() {
        let l = |id: &str, status: &str, pcts: &[u8]| AiLimit { id: id.into(), status: status.into(),
            bars: pcts.iter().map(|&pct| Bar { pct, ..Default::default() }).collect(), ..Default::default() };
        let all = [l("claude", "error", &[]), l("opencode", "off", &[]), l("codex", "ok", &[38]), l("antigravity", "ok", &[12, 40])];
        let ids: Vec<_> = notch_rows(&all, 3).iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["codex", "antigravity", "claude"]);
        assert_eq!(notch_rows(&all, 1).len(), 1);
        assert_eq!(short(&all[3]), "12 · 40%");
        assert_eq!(short(&all[0]), "can't read");
    }

    #[test]
    fn ages_and_resets() {
        assert_eq!(age(0, 30_000), "just now");
        assert_eq!(age(0, 4 * 60_000), "4 min ago");
        assert_eq!(age(0, 125 * 60_000), "2 h ago");
        assert_eq!(resets_in(Some(45 * 60_000), 0).as_deref(), Some("resets in 45 min"));
        assert_eq!(resets_in(Some(190 * 60_000), 0).as_deref(), Some("resets in 3 h 10 min"));
        assert_eq!(resets_in(Some(120 * 60_000), 0).as_deref(), Some("resets in 2 h"));
        assert_eq!(resets_in(Some(4 * 1440 * 60_000), 0).as_deref(), Some("resets in 4 days"));
        assert_eq!(resets_in(Some(0), 10), None);
        assert_eq!(resets_in(None, 0), None);
    }
}
