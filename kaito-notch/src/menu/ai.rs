//! Agents, projects and API keys for the menu: rows parsed from kaito-agents / kaito-core replies, the agent form's
//! fields per runtime, validation, and the JSON the save requests carry.
use serde_json::{json, Value};

/// One agent (agents/store.mjs). `tools` is comma-separated for the form; `mode` "" = the project's mode.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct AgentRow { pub id: String, pub name: String, pub slug: String, pub good_at: String, pub runtime: String, pub provider: String, pub model: String, pub auth: String, pub instructions: String, pub tools: String, pub mode: String,
    /// The suggested team only (agents/team.mjs): the model in words, why it was picked, and whether it stands in for another.
    pub label: String, pub note: String, pub standin: bool }

/// One starter skill (agents/skills.mjs). `url` = a link instead of a switch.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SkillRow { pub id: String, pub name: String, pub about: String, pub from: String, pub on: bool, pub url: String }

pub fn skill_rows(v: &Value) -> Vec<SkillRow> {
    v.as_array().into_iter().flatten().map(|k| SkillRow { id: S(k, "id"), name: S(k, "name"), about: S(k, "about"), from: S(k, "from"), on: k["on"] == true, url: S(k, "url") }).collect()
}

/// One project. `brain` is a chat-window brain id (claude, codex, openai, gemini, openrouter, ollama).
/// `slug` = its folder in the brain (projects\<slug>); an empty `folder` on save = work in the brain.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProjectRow { pub id: String, pub name: String, pub slug: String, pub folder: String, pub mode: String, pub approve: Vec<String>, pub brain: String, pub model: String }

/// An API-key row: whether a key is stored, never the key.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyRow { pub id: &'static str, pub label: &'static str, pub set: bool, pub status: &'static str }

/// One workflow API key (agents/api.mjs): its name and project, never the key.
#[derive(Clone, Debug, PartialEq)]
pub struct ApiKeyRow { pub id: String, pub name: String, pub project: String, pub created: String }

/// `keys` = kaito-agents' `apiKeys`; a key whose project is gone shows no project name. `local` turns Unix ms into
/// local wall-clock ms, so "made" is the owner's date.
pub fn api_key_rows(keys: &Value, projects: &[ProjectRow], local: impl Fn(i64) -> i64) -> Vec<ApiKeyRow> {
    keys.as_array().into_iter().flatten().map(|k| ApiKeyRow {
        id: S(k, "id"), name: S(k, "name"),
        project: projects.iter().find(|p| p.id == S(k, "projectId")).map(|p| p.name.clone()).unwrap_or_default(),
        created: crate::calendar::ms_iso(local(k["created"].as_i64().unwrap_or(0))).chars().take(10).collect(),
    }).collect()
}

/// `api` = kaito-agents' `{active, port}`: the address a workflow calls; "" while the API is off.
pub fn api_address(api: &Value) -> String {
    match (api["active"].as_bool(), api["port"].as_u64()) {
        (Some(true), Some(port)) => format!("http://127.0.0.1:{port}"),
        _ => String::new(),
    }
}

/// The status line: the address, or why there is none.
pub fn api_status(api: &Value) -> String {
    match api_address(api) {
        a if a.is_empty() => "Off. Kaito holds no port until a key exists.".into(),
        a => format!("On · {a}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field { Provider, Model, Auth, Instructions, Tools, Mode }

impl Field {
    pub fn id(self) -> &'static str {
        match self { Field::Provider => "provider", Field::Model => "model", Field::Auth => "auth", Field::Instructions => "instructions", Field::Tools => "tools", Field::Mode => "mode" }
    }
}

/// What the agent editor asks for. Codex's sandbox and network follow the mode (codex.mjs), so it has no own toggles;
/// API models are text only, so they have no tools or mode.
pub fn agent_form_fields(runtime: &str) -> &'static [Field] {
    use Field::*;
    match runtime {
        "claude" => &[Model, Auth, Instructions, Tools, Mode],
        "codex" => &[Model, Auth, Instructions, Mode],
        "agy" => &[Model, Instructions], // Gemini by sign-in only looks
        _ => &[Provider, Model, Instructions],
    }
}

pub fn validate_agent(a: &AgentRow, all: &[AgentRow]) -> Result<(), &'static str> {
    let name = a.name.trim();
    if name.is_empty() { return Err("Give the agent a name."); }
    if all.iter().any(|o| o.id != a.id && o.name.trim().eq_ignore_ascii_case(name)) { return Err("Another agent already has that name."); }
    if a.runtime == "http" && a.provider.is_empty() { return Err("Pick the API provider."); }
    Ok(())
}

pub fn validate_project(p: &ProjectRow) -> Result<(), &'static str> {
    if p.name.trim().is_empty() { return Err("Give the project a name."); }
    Ok(())
}

const S: fn(&Value, &str) -> String = |v, k| v[k].as_str().unwrap_or_default().to_string();

pub fn agent_rows(v: &Value) -> Vec<AgentRow> {
    v.as_array().into_iter().flatten().map(|a| AgentRow {
        id: S(a, "id"), name: S(a, "name"), slug: S(a, "slug"), good_at: S(a, "goodAt"), runtime: S(a, "runtime"), provider: S(a, "provider"), model: S(a, "model"),
        auth: S(a, "auth"), instructions: S(a, "instructions"), mode: S(a, "mode"), label: S(a, "label"), note: S(a, "note"), standin: a["standin"] == true,
        tools: a["tools"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect::<Vec<_>>().join(", "),
    }).collect()
}

const BRAINS: [(&str, &str, &str); 6] = [("claude", "claude", ""), ("codex", "codex", ""), ("openai", "http", "openai"), ("gemini", "http", "gemini"), ("openrouter", "http", "openrouter"), ("ollama", "http", "ollama")];

pub fn project_rows(v: &Value) -> Vec<ProjectRow> {
    v.as_array().into_iter().flatten().map(|p| {
        let (rt, prov) = (S(&p["brain"], "runtime"), S(&p["brain"], "provider"));
        let prov = if rt == "http" && prov.is_empty() { "openai".to_string() } else { prov };
        ProjectRow {
            id: S(p, "id"), name: S(p, "name"), slug: S(p, "slug"), folder: S(p, "folder"), mode: S(p, "mode"),
            approve: p["approve"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(Into::into)).collect(),
            brain: BRAINS.iter().find(|b| b.1 == rt && b.2 == prov).map_or("claude", |b| b.0).into(), model: S(&p["brain"], "model"),
        }
    }).collect()
}

/// The agents.save request. Empty id = new agent; empty mode = follow the project.
pub fn agent_json(a: &AgentRow) -> Value {
    let mut j = json!({ "name": a.name.trim(), "goodAt": a.good_at.trim(), "runtime": a.runtime, "model": a.model.trim(), "instructions": a.instructions.trim(),
        "tools": a.tools.split(',').map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>() });
    if !a.id.is_empty() { j["id"] = json!(a.id); }
    if a.runtime == "http" { j["provider"] = json!(a.provider); j["auth"] = json!("key"); } else if !a.auth.is_empty() { j["auth"] = json!(a.auth); }
    if a.runtime == "agy" { j["mode"] = json!("readonly"); j["auth"] = json!("signin"); }
    else if !a.mode.is_empty() && a.runtime != "http" { j["mode"] = json!(a.mode); }
    j
}

pub fn project_json(p: &ProjectRow) -> Value {
    let (_, rt, prov) = BRAINS.iter().find(|b| b.0 == p.brain).copied().unwrap_or(BRAINS[0]);
    let mut brain = json!({ "runtime": rt, "model": p.model.trim() });
    if !prov.is_empty() { brain["provider"] = json!(prov); }
    let mut j = json!({ "name": p.name.trim(), "mode": p.mode, "approve": p.approve, "brain": brain });
    if !p.folder.trim().is_empty() { j["folder"] = json!(p.folder.trim()); }
    if !p.id.is_empty() { j["id"] = json!(p.id); }
    j
}

/// kaito-core's KeyStore.Providers, in its order.
const PROVIDERS: [(&str, &str); 5] = [("anthropic", "Anthropic (Claude API)"), ("openai", "OpenAI"), ("gemini", "Google Gemini"), ("openrouter", "OpenRouter"), ("ollama-url", "Ollama address")];

/// `keys` = kaito-core's `{provider: bool}`; a provider missing from it shows as not set.
pub fn key_rows(keys: &Value) -> Vec<KeyRow> {
    PROVIDERS.iter().map(|&(id, label)| {
        let set = keys[id].as_bool() == Some(true);
        KeyRow { id, label, set, status: if set { "Saved" } else { "Not set" } }
    }).collect()
}

pub fn project_note(mode: &str) -> &'static str {
    match mode {
        "autonomous" => "Go ahead — not confined: agents edit, run commands and install without asking, anywhere on this computer.",
        "readonly" => "Look only: agents only read the project. They can still add what they learn to the brain.",
        _ => "Agents ask in the notch before the ticked kinds of action (Advanced).",
    }
}

/// A request that changes something the menu shows: its refusal is said in the menu. Lists fail quietly (AI may be off).
pub fn is_write(kind: &str, data: &Value) -> bool {
    kind.ends_with(".save") || kind.ends_with(".remove") || (kind == "agents.skills" && data["id"].is_string())
        || matches!(kind, "calendar.add" | "tasks.add" | "keys.set" | "projects.keys.create" | "projects.keys.revoke" | "agents.setTeam" | "agents.board.check" | "agents.board.clear")
}

/// A refused save, in words.
pub fn refusal(code: &str) -> String {
    match code {
        "folder_missing" => "That folder does not exist.".into(),
        "ai_off" => "Kaito's agents are not running. Check that AI agents is on, then try again.".into(),
        "node_missing" => "Install Node.js 20 or newer from nodejs.org, then switch AI off and on.".into(),
        "not_found" => "It was removed meanwhile.".into(),
        "bad_request" => "Kaito could not save that: check the fields.".into(),
        c => format!("Kaito could not save that ({c})."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(id: &str, name: &str) -> AgentRow { AgentRow { id: id.into(), name: name.into(), runtime: "claude".into(), ..Default::default() } }

    #[test]
    fn refused_changes_are_said_and_refused_lists_are_not() {
        for k in ["agents.save", "projects.remove", "keys.remove", "projects.keys.create", "agents.setTeam", "agents.board.check", "agents.board.clear"] { assert!(is_write(k, &json!({})), "{k}"); }
        for k in ["agents.list", "projects.keys.list", "agents.skills", "agents.board", "ai.limits"] { assert!(!is_write(k, &json!({})), "{k}"); }
        assert!(is_write("agents.skills", &json!({"id": "plan", "on": false})));
    }

    #[test]
    fn fields_differ_by_runtime() {
        assert!(agent_form_fields("claude").contains(&Field::Tools));
        assert!(!agent_form_fields("codex").contains(&Field::Tools));
        assert!(agent_form_fields("codex").contains(&Field::Mode));
        assert_eq!(agent_form_fields("http"), &[Field::Provider, Field::Model, Field::Instructions]);
        assert!(!agent_form_fields("claude").contains(&Field::Provider));
    }

    #[test]
    fn validate_rejects_empty_name_and_duplicate() {
        let all = [agent("a1", "Coder"), agent("a2", "Planner")];
        assert!(validate_agent(&agent("", "  "), &all).is_err());
        assert_eq!(validate_agent(&agent("", "coder "), &all), Err("Another agent already has that name."));
        assert_eq!(validate_agent(&agent("a1", "Coder"), &all), Ok(())); // saving itself unchanged
        assert!(validate_agent(&AgentRow { runtime: "http".into(), ..agent("", "Cheap") }, &all).is_err());
    }

    #[test]
    fn key_rows_show_set_not_value() {
        let rows = key_rows(&json!({"anthropic": true, "openai": false, "gemini": "sk-should-not-show"}));
        assert_eq!(rows.len(), 5);
        assert_eq!((rows[0].id, rows[0].set, rows[0].status), ("anthropic", true, "Saved"));
        assert_eq!(rows[2].status, "Not set"); // anything but true is not set, and its value is never read
        assert!(rows.iter().all(|r| !format!("{r:?}").contains("sk-")));
    }

    #[test]
    fn project_mode_autonomous_shows_not_confined_note() {
        assert!(project_note("autonomous").starts_with("Go ahead — not confined"));
        assert!(!project_note("approvals").contains("not confined"));
    }

    #[test]
    fn rows_and_json_round_trip() {
        let a = agent_rows(&json!([{"id":"a1","name":"Coder","slug":"coder","runtime":"codex","auth":"signin","tools":["Read","Bash"],"mode":"approvals"}]));
        assert_eq!(a[0].tools, "Read, Bash");
        let j = agent_json(&AgentRow { tools: "Read, , Bash".into(), ..a[0].clone() });
        assert_eq!(j["tools"], json!(["Read", "Bash"]));
        assert_eq!((j["id"].as_str(), j["mode"].as_str()), (Some("a1"), Some("approvals")));
        assert!(agent_json(&AgentRow { mode: String::new(), ..a[0].clone() }).get("mode").is_none());
        let p = project_rows(&json!([{"id":"p1","name":"Kaito","folder":"C:\\x","mode":"approvals","approve":["git"],"brain":{"runtime":"http","provider":"gemini","model":"m"}}]));
        assert_eq!((p[0].brain.as_str(), p[0].approve.clone()), ("gemini", vec!["git".to_string()]));
        assert_eq!(project_json(&p[0])["brain"], json!({"runtime":"http","provider":"gemini","model":"m"}));
        assert_eq!(project_json(&ProjectRow { brain: "codex".into(), ..p[0].clone() })["brain"], json!({"runtime":"codex","model":"m"}));
    }

    #[test]
    fn api_keys_show_project_and_address_never_a_key() {
        let p = [ProjectRow { id: "p1".into(), name: "App".into(), ..Default::default() }];
        let rows = api_key_rows(&json!([{"id":"k1","name":"n8n","projectId":"p1","created":1798214400000i64,"key":"kaito_secret"},{"id":"k2","name":"old","projectId":"gone","created":0}]), &p, |ms| ms + 8 * 3_600_000);
        assert_eq!((rows[0].name.as_str(), rows[0].project.as_str(), rows[0].created.as_str()), ("n8n", "App", "2026-12-26")); // 16:00 UTC is already the next day at +8
        assert_eq!(rows[1].project, "");
        assert!(!format!("{rows:?}").contains("kaito_secret"));
        assert_eq!(api_status(&json!({"active":true,"port":51234})), "On · http://127.0.0.1:51234");
        assert_eq!(api_address(&json!({"active":true,"port":51234})), "http://127.0.0.1:51234");
        assert_eq!(api_address(&json!({"active":false,"port":51234})), "");
        assert!(api_status(&json!({"active":false,"port":0})).starts_with("Off"));
        assert!(api_status(&Value::Null).starts_with("Off"));
    }

    #[test]
    fn project_without_folder_is_valid() {
        assert_eq!(validate_project(&ProjectRow { name: "My app".into(), ..Default::default() }), Ok(()));
        assert!(validate_project(&ProjectRow { name: " ".into(), ..Default::default() }).is_err());
    }

    #[test]
    fn project_json_omits_empty_folder() {
        let p = ProjectRow { name: "My app".into(), mode: "readonly".into(), brain: "claude".into(), ..Default::default() };
        assert!(project_json(&p).get("folder").is_none());
        assert_eq!(project_json(&ProjectRow { folder: "C:\\x".into(), ..p })["folder"], json!("C:\\x"));
    }

    #[test]
    fn project_rows_read_slug_and_readonly() {
        let p = project_rows(&json!([{"id":"p1","name":"App","slug":"app","folder":"C:\\b\\projects\\app\\work","mode":"readonly","approve":[],"brain":{"runtime":"claude"}}]));
        assert_eq!((p[0].slug.as_str(), p[0].mode.as_str()), ("app", "readonly"));
        assert!(project_note("readonly").contains("only read"));
    }
}
