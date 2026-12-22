//! Watches one public GitHub repository, read-only and without an account: the latest release and its downloads, pull
//! requests, issues, comments, stars and forks. Off until a repository is set (notch.json "github").
use crate::calendar::iso_ms;
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, sync::mpsc, time::Duration};

/// 5 requests each time; GitHub allows 60 an hour without an account.
const EVERY: Duration = Duration::from_secs(10 * 60);

/// What the worker found: the numbers to show (None = keep what is shown), what is new since last time, what went wrong.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update { pub repo: Option<String>, pub snap: Option<Value>, pub news: Vec<String>, pub error: Option<String> }

/// "owner/name" from that or a github.com link. Empty text = off (None).
pub fn parse_repo(s: &str) -> Result<Option<String>, String> {
    let s = s.trim();
    if s.is_empty() { return Ok(None); }
    let bare = s.trim_start_matches("https://").trim_start_matches("www.");
    let path = bare.strip_prefix("github.com/").unwrap_or(if bare == s { s } else { "" }); // a link to another site is refused
    let mut parts = path.split('/');
    let (owner, name) = (parts.next().unwrap_or(""), parts.next().unwrap_or("").trim_end_matches(".git"));
    let ok = |p: &str| !p.is_empty() && !p.starts_with('.') && p.len() <= 100 && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    if ok(owner) && ok(name) { Ok(Some(format!("{owner}/{name}"))) } else { Err("Write it as owner/name, or paste its github.com link".into()) }
}

/// GET a path under /repos/<repo>.
type Get<'a> = dyn FnMut(&str) -> Result<Value, String> + 'a;

/// All the numbers, or an error: never half a picture.
pub fn read(repo: &str, get: &mut Get) -> Result<Value, String> {
    let info = get("")?;
    let releases = get("/releases?per_page=100")?;
    let issues = get("/issues?state=all&sort=updated&per_page=30")?;
    let pulls = get("/pulls?state=open&per_page=100")?;
    let comments = get("/issues/comments?sort=created&direction=desc&per_page=30")?;
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let link = |v: &Value| v["html_url"].as_str().filter(|u| u.starts_with("https://github.com/")).unwrap_or_default().to_string();
    let count = |r: &Value| list(&r["assets"]).iter().filter_map(|a| a["download_count"].as_u64()).sum::<u64>();
    // ponytail: totals cover the newest 100 releases and 100 open pull requests; page through when a repo has more
    let releases: Vec<Value> = list(&releases).into_iter().filter(|r| r["draft"] != true).collect();
    let latest = releases.iter().filter(|r| r["prerelease"] != true).max_by_key(|r| r["published_at"].as_str().and_then(iso_ms))
        .map(|r| json!({ "tag": r["tag_name"], "at": r["published_at"], "downloads": count(r), "url": link(r) }));
    let prs = list(&pulls).len() as u64;
    let mut items: Vec<Value> = list(&issues).iter().map(|i| {
        let pr = i.get("pull_request");
        let state = match (pr, i["state"].as_str()) {
            (Some(p), _) if p["merged_at"].is_string() => "merged",
            (Some(_), Some("open")) if i["draft"] == true => "draft",
            (_, Some("open")) => "open",
            _ => "closed",
        };
        json!({ "id": format!("i{}", i["number"]), "kind": if pr.is_some() { "pr" } else { "issue" }, "n": i["number"], "state": state,
            "text": i["title"], "who": i["user"]["login"], "url": link(i), "at": i["updated_at"], "created": i["created_at"] })
    }).collect();
    items.extend(list(&comments).iter().map(|c| {
        let n = c["issue_url"].as_str().and_then(|u| u.rsplit('/').next()).and_then(|n| n.parse::<u64>().ok());
        let line: String = c["body"].as_str().unwrap_or_default().lines().find(|l| !l.trim().is_empty()).unwrap_or_default().chars().take(120).collect();
        json!({ "id": format!("c{}", c["id"]), "kind": "comment", "n": n, "state": "", "text": line, "who": c["user"]["login"], "url": link(c),
            "at": c["created_at"], "created": c["created_at"] })
    }));
    // open pull requests first, then the newest activity
    items.sort_by_key(|i| (!(i["kind"] == "pr" && (i["state"] == "open" || i["state"] == "draft")), std::cmp::Reverse(i["at"].as_str().and_then(iso_ms))));
    Ok(json!({
        "repo": repo, "stars": info["stargazers_count"], "forks": info["forks_count"], "prs": prs,
        "issues": info["open_issues_count"].as_u64().unwrap_or(0).saturating_sub(prs), // GitHub counts pull requests as issues
        "downloads": releases.iter().map(count).sum::<u64>(), "latest": latest, "items": items,
    }))
}

/// What happened between two looks at the same repository, most important first.
pub fn news(old: &Value, new: &Value) -> Vec<String> {
    let mut v = Vec::new();
    let list = |s: &Value| s["items"].as_array().cloned().unwrap_or_default();
    let (was, now) = (list(old), list(new));
    if new["latest"]["tag"].is_string() && new["latest"]["tag"] != old["latest"]["tag"] { v.push(format!("{} is out", new["latest"]["tag"].as_str().unwrap_or_default())); }
    // an old issue that comes back into the list is not a new one
    let seen = was.iter().filter_map(|i| i["at"].as_str().and_then(iso_ms)).max().unwrap_or(0);
    for i in &now {
        let (what, n) = (if i["kind"] == "pr" { "PR" } else { "Issue" }, &i["n"]);
        let (text, who) = (i["text"].as_str().unwrap_or_default(), i["who"].as_str().unwrap_or("Someone"));
        match was.iter().find(|o| o["id"] == i["id"]) {
            Some(o) if o["state"] != i["state"] => v.push(match i["state"].as_str() {
                Some("open") if o["state"] == "draft" => format!("{what} #{n} is ready for review"),
                Some("open") => format!("{what} #{n} reopened"),
                s => format!("{what} #{n} {}", if s == Some("draft") { "is a draft again" } else { s.unwrap_or_default() }),
            }),
            None if i["created"].as_str().and_then(iso_ms).unwrap_or(0) > seen => v.push(match i["kind"].as_str() {
                Some("comment") => format!("{who} commented on #{n}"),
                _ => format!("New {} #{n}: {text}", if what == "PR" { "PR" } else { "issue" }),
            }),
            _ => {}
        }
    }
    let up = |k: &str| new[k].as_u64().unwrap_or(0).saturating_sub(old[k].as_u64().unwrap_or(0));
    for (k, one) in [("stars", "star"), ("forks", "fork"), ("downloads", "download")] {
        let n = up(k);
        if n > 0 { v.push(format!("{n} new {one}{}", if n > 1 { "s" } else { "" })); }
    }
    v
}

/// One line for the pill.
pub fn headline(repo: &str, news: &[String]) -> Option<String> {
    let name = repo.rsplit('/').next().unwrap_or(repo);
    let more = if news.len() > 1 { format!(" · {} more", news.len() - 1) } else { String::new() };
    Some(format!("{name}: {}{more}", news.first()?.chars().take(60).collect::<String>()))
}

/// "5 d ago"
pub fn age(at: &Value, now: i64) -> String {
    let Some(at) = at.as_str().and_then(iso_ms) else { return String::new() };
    let days = (now - at) / 86_400_000;
    if days >= 2 { format!("{days} d ago") } else { crate::limits::age(at, now) }
}

/// %LOCALAPPDATA%\Kaito\github.json: the last look, so what happened while Kaito was closed is still told.
fn file() -> PathBuf { PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Kaito").join("github.json") }

fn load(p: &Path, repo: &str) -> Option<Value> {
    serde_json::from_str::<Value>(&std::fs::read_to_string(p).ok()?).ok().filter(|v| v["repo"] == repo)
}

fn check(repo: &str, p: &Path, get: &mut Get) -> Update {
    let old = load(p, repo);
    match read(repo, get) {
        Ok(s) => {
            if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
            let _ = std::fs::write(p, s.to_string());
            Update { repo: Some(repo.into()), news: old.map(|o| news(&o, &s)).unwrap_or_default(), snap: Some(s), error: None }
        }
        Err(e) => Update { repo: Some(repo.into()), snap: old, news: vec![], error: Some(e) },
    }
}

pub struct Watch { tx: mpsc::Sender<Option<String>> }
impl Watch {
    /// The repository to watch from now on; None = stop asking GitHub.
    pub fn set(&self, repo: Option<String>) { let _ = self.tx.send(repo); }
}

pub fn start(deliver: impl Fn(Update) + Send + 'static) -> Watch {
    let (tx, rx) = mpsc::channel::<Option<String>>();
    std::thread::Builder::new().name("kaito-github".into()).spawn(move || {
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent(&format!("Kaito/{}", env!("CARGO_PKG_VERSION"))).build();
        let mut repo: Option<String> = None;
        loop {
            // nothing to watch: sleep until there is
            let next = if repo.is_some() { rx.recv_timeout(EVERY) } else { rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) };
            match next {
                Ok(r) => repo = r,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            let Some(r) = &repo else { deliver(Update::default()); continue };
            let mut get = |path: &str| -> Result<Value, String> {
                match agent.get(&format!("https://api.github.com/repos/{r}{path}")).set("Accept", "application/vnd.github+json").call() {
                    Ok(b) => b.into_string().ok().and_then(|b| serde_json::from_str(&b).ok()).ok_or("GitHub sent something unreadable".into()),
                    Err(ureq::Error::Status(404, _)) => Err("Not found, or not public".into()),
                    Err(ureq::Error::Status(403 | 429, _)) => Err("GitHub's hourly limit reached".into()),
                    Err(ureq::Error::Status(c, _)) => Err(format!("GitHub error {c}")),
                    Err(_) => Err("Can't reach GitHub".into()),
                }
            };
            deliver(check(r, &file(), &mut get));
        }
    }).expect("github thread");
    Watch { tx }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(path: &str) -> Result<Value, String> {
        Ok(match path.split('?').next().unwrap() {
            "" => json!({"stargazers_count": 3, "forks_count": 1, "open_issues_count": 2}),
            "/releases" => json!([
                {"tag_name":"v3-beta","draft":false,"prerelease":true,"published_at":"2026-12-20T00:00:00Z","assets":[{"download_count":1}],"html_url":"https://github.com/o/r/3"},
                {"tag_name":"v1","draft":false,"prerelease":false,"published_at":"2026-12-01T00:00:00Z","assets":[{"download_count":5}],"html_url":"https://github.com/o/r/1"},
                {"tag_name":"v2","draft":false,"prerelease":false,"published_at":"2026-12-10T00:00:00Z","assets":[{"download_count":4},{"download_count":3}],"html_url":"https://github.com/o/r/2"},
                {"tag_name":"v9","draft":true,"prerelease":false,"published_at":null,"assets":[],"html_url":""}]),
            "/issues" => json!([
                {"number":7,"title":"Crash","state":"open","user":{"login":"ann"},"html_url":"https://github.com/o/r/issues/7","created_at":"2026-12-12T00:00:00Z","updated_at":"2026-12-13T00:00:00Z"},
                {"number":6,"title":"Add x","state":"open","draft":false,"pull_request":{"merged_at":null},"user":{"login":"bo"},"html_url":"https://evil.example/6","created_at":"2026-12-11T00:00:00Z","updated_at":"2026-12-11T00:00:00Z"},
                {"number":5,"title":"Old","state":"closed","pull_request":{"merged_at":"2026-12-09T00:00:00Z"},"user":null,"html_url":"https://github.com/o/r/pull/5","created_at":"2026-12-08T00:00:00Z","updated_at":"2026-12-09T00:00:00Z"}]),
            "/pulls" => json!([{}]),
            "/issues/comments" => json!([{"id":90,"body":"\nsame here\nmore","issue_url":"https://api.github.com/repos/o/r/issues/7","user":{"login":"cy"},"html_url":"https://github.com/o/r/issues/7#c","created_at":"2026-12-13T00:00:00Z"}]),
            p => panic!("{p}"),
        })
    }

    #[test]
    fn reads_the_numbers() {
        let s = read("o/r", &mut api).unwrap();
        assert_eq!((&s["latest"]["tag"], &s["latest"]["downloads"], &s["downloads"]), (&json!("v2"), &json!(7), &json!(13)), "no draft or beta as latest");
        assert_eq!((&s["prs"], &s["issues"]), (&json!(1), &json!(1)));
        let rows: Vec<_> = s["items"].as_array().unwrap().iter().map(|i| (i["id"].as_str().unwrap(), i["state"].as_str().unwrap())).collect();
        assert_eq!(rows[0], ("i6", "open"), "open pull requests first");
        assert_eq!(rows[3], ("i5", "merged"));
        assert_eq!(s["items"][0]["url"], "", "only github.com links are kept");
        assert!(read("o/r", &mut |p| if p.starts_with("/pulls") { Err("x".into()) } else { api(p) }).is_err());
    }

    #[test]
    fn tells_only_what_is_new() {
        let a = read("o/r", &mut api).unwrap();
        assert!(news(&a, &a).is_empty());
        let mut b = a.clone();
        b["latest"]["tag"] = json!("v4");
        b["downloads"] = json!(15);
        b["stars"] = json!(2); // losing a star is not news
        for i in b["items"].as_array_mut().unwrap() { if i["id"] == "i6" { i["state"] = json!("merged"); } }
        let new = |id: &str, kind: &str, at: &str| json!({"id":id,"kind":kind,"n":8,"state":"open","text":"Hi","who":"di","at":"2026-12-22T00:00:00Z","created":at});
        b["items"].as_array_mut().unwrap().extend([new("i8", "issue", "2026-12-22T00:00:00Z"), new("i2", "issue", "2026-01-01T00:00:00Z"), new("c91", "comment", "2026-12-22T00:00:00Z")]);
        let n = news(&a, &b);
        assert_eq!(n, ["v4 is out", "PR #6 merged", "New issue #8: Hi", "di commented on #8", "2 new downloads"]);
        assert_eq!(headline("o/r", &n).as_deref(), Some("r: v4 is out · 4 more"));
        assert_eq!(headline("o/r", &[]), None);
    }

    #[test]
    fn first_look_is_silent_and_errors_keep_the_last_one() {
        let p = std::env::temp_dir().join(format!("kaito-gh-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let u = check("o/r", &p, &mut api);
        assert!(u.news.is_empty() && u.snap.is_some());
        let e = check("o/r", &p, &mut |_| Err("Can't reach GitHub".into()));
        assert_eq!((e.snap, e.error.as_deref()), (u.snap, Some("Can't reach GitHub")));
        assert!(check("o/other", &p, &mut |_| Err("x".into())).snap.is_none(), "another repository's numbers are not shown");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn repo_names() {
        for s in ["Ic3krem/kaito", " https://github.com/Ic3krem/kaito/pulls ", "github.com/Ic3krem/kaito.git"] { assert_eq!(parse_repo(s), Ok(Some("Ic3krem/kaito".into())), "{s}"); }
        assert_eq!(parse_repo("  "), Ok(None));
        for s in ["kaito", "a/b?x=1", "a/..", "https://evil.example/a/b c", "a/"] { assert!(parse_repo(s).is_err(), "{s}"); }
    }

    /// Asks the real GitHub: cargo test --lib github_live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn github_live() {
        let (tx, rx) = mpsc::channel();
        let w = start(move |u| { let _ = tx.send(u); });
        w.set(Some("Ic3krem/kaito".into()));
        let u = rx.recv_timeout(Duration::from_secs(60)).unwrap();
        println!("{u:#?}");
        assert!(u.error.is_none() && u.snap.unwrap()["latest"]["tag"].is_string());
    }
}
