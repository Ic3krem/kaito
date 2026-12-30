//! Look check: the menu pages rendered to out/shots/menu-<page>.png. Needs a desktop session.
use kaito_notch::calendar::{iso_ms, next_card, CalEvent};
use kaito_notch::menu::{task_columns, ui::preview, week, Media, Page, View};
use kaito_notch::signals::MediaSession;
use kaito_notch::ui::sample::Task;
use slint::ComponentHandle;

#[test]
#[ignore]
fn menu_pages_render() {
    let t = |t: &str, d: bool, doing: bool, tag: &str, due: Option<&str>| Task { t: t.into(), d, doing, tag: tag.into(), due: due.map(Into::into), ..Default::default() };
    let tasks = [t("Review notch spec", true, false, "Kaito", None), t("Pick the menu fonts", false, true, "Kaito", Some("2026-12-10")),
        t("Answer Writer about the report", false, false, "Work", Some("2026-12-11")), t("Book the dentist", false, false, "", None)];
    let e = |id: &str, title: &str, s: &str, en: &str, p: &str, all: bool| CalEvent { id: id.into(), title: title.into(), start: iso_ms(s).unwrap(), end: iso_ms(en).unwrap(), all_day: all, join: None, provider: p.into() };
    let evs = vec![
        e("local-1", "Standup", "2026-12-10T09:30:00Z", "2026-12-10T09:45:00Z", "local", false),
        e("m1", "Design review", "2026-12-10T09:30:00Z", "2026-12-10T11:00:00Z", "microsoft", false),
        e("local-2", "Lunch with Sam", "2026-12-08T12:00:00Z", "2026-12-08T13:00:00Z", "local", false),
        e("g1", "Gym", "2026-12-11T17:00:00Z", "2026-12-11T18:30:00Z", "google", false),
        e("i1", "Christmas Eve", "2026-12-24T00:00:00Z", "2026-12-25T00:00:00Z", "ics", true),
        e("local-3", "Holiday", "2026-12-12T00:00:00Z", "2026-12-13T00:00:00Z", "local", true),
    ];
    let now = iso_ms("2026-12-10T08:40:00Z").unwrap();
    let media = Media {
        title: "Night Drive".into(), artist: "Sample Artist".into(), app: "Spotify".into(), pos_s: 74, len_s: 212, playing: true, vol: 62,
        outputs: vec!["Speakers".into(), "Headphones".into()], output: 0, live: false, off: false,
        sessions: vec![MediaSession { app: "Spotify".into(), title: "Night Drive".into(), playing: true, current: true }, MediaSession { app: "Chrome".into(), title: "Talk video".into(), playing: false, current: false }],
    };
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/shots");
    std::fs::create_dir_all(&out).unwrap();
    // a sample brain for the Brain page, in a scratch APPDATA
    let appdata = std::env::temp_dir().join(format!("kaito-shot-{}", std::process::id()));
    let put = |rel: &str, t: &str| { let p = appdata.join("Kaito/brain").join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, t).unwrap(); };
    put("memory.md", "# Memory\n\nI run IT for a hotel group. Windows, PowerShell, short answers.\nSee [[deploy]] and [[git tips]].\n");
    put("skills/deploy.md", "Deploy a container through a PR first\n");
    put("skills/git tips.md", "Rebase before pushing\n");
    put("projects/kaito/spec.md", "# Kaito\n\nA notch for Windows.\n");
    put("projects/kaito/notes.md", "# Notes\n\n- 2026-12-15: tests use cargo test; see [[memory]]\n");
    put("projects/paris/spec.md", "# Paris\n");
    put("projects/paris/notes.md", "# Notes\n");
    for (d, t, p) in [("2026-12-14", "menu closes outside", "kaito"), ("2026-12-15", "brain design", "kaito"), ("2026-12-13", "labor report", "paris")] {
        put(&format!("logs/{d} {t}.md"), &format!("chat: 0\nproject: {p}\n\n# {t}\n"));
    }
    unsafe { std::env::set_var("APPDATA", &appdata) };
    for (page, ai, tab) in [(Page::Tasks, false, 0), (Page::Tasks, true, 1), (Page::Agents, true, 3), (Page::Chat, true, 0), (Page::Settings, true, 0), (Page::Home, true, 0), (Page::Calendar, false, 0), (Page::Media, false, 0), (Page::Controls, false, 0), (Page::Connections, true, 0), (Page::Brain, true, 0), (Page::Agents, true, 0), (Page::Automations, true, 0), (Page::Scheduler, true, 0)] {
        let view = View {
            camera: true,
            ai, offline: false, columns: task_columns(&tasks, "2026-12-10"), due_today: 1, date: "Thursday, December 10".into(),
            next: next_card(&evs, now, |t| t), week: week(&evs, now, |t| t), media: media.clone(),
            approvals: vec![("a1".into(), "Claude".into(), "npm install in kaito-notch".into()), ("a2".into(), "Codex".into(), "cargo test".into())],
            jobs: vec![("Refactor scheduler tests".into(), "Running · 4 min".into(), true), ("Summarise inbox".into(), "waiting on you".into(), false)],
            ai_sessions: [("Hotel report", "Claude", "No result from Bash · 12 min", "quiet"), ("Fix login page", "Claude", "Running Bash", "working"), ("site", "Codex", "Says done · 3 files edited, no test run seen · 2 min ago", "done")]
                .map(|(a, b, c, d)| (a.into(), b.into(), c.into(), d.into())).to_vec(),
            limits: kaito_notch::limits::parse(&serde_json::json!([
                {"id":"claude","name":"Claude","plan":"Team","status":"ok","source":"Claude Code","at":now - 120_000,"bars":[{"label":"5-hour","pct":21,"resets":now + 190 * 60_000},{"label":"Weekly","pct":72,"resets":now + 4 * 86_400_000}]},
                {"id":"codex","name":"Codex","plan":"Team","status":"ok","source":"Codex app-server","at":now - 60_000,"bars":[{"label":"5-hour","pct":0,"resets":now + 300 * 60_000},{"label":"Weekly","pct":91,"resets":now + 6 * 86_400_000}]},
                {"id":"antigravity","name":"Antigravity","plan":"Gemini","status":"off","note":"Not running. Open Antigravity to read its limits.","at":now,"bars":[]},
                {"id":"opencode","name":"OpenCode","status":"off","note":"Installed. It uses your own API keys, so there are no plan limits to show.","at":now,"bars":[]}
            ])),
            now_ms: now,
            pomo: Some((true, 18 * 60 + 5)),
            agents: kaito_notch::menu::ai::agent_rows(&serde_json::json!([
                {"id":"a0","name":"Main","slug":"main","goodAt":"Builds: writes and changes files, runs commands and tests.","runtime":"claude","label":"Claude Opus 5.6","note":"Claude is signed in"},
                {"id":"a1","name":"Planner","slug":"planner","goodAt":"Breaks big jobs into clear steps and spots risks before building.","runtime":"claude","mode":"readonly","label":"Claude Fable 5.2","note":"ChatGPT is not signed in, so Claude Fable 5.2 steps in for GPT-6.3 Astra","standin":true},
                {"id":"a2","name":"Coder","slug":"coder","goodAt":"Implements code changes and runs tests.","runtime":"codex"},
                {"id":"a3","name":"Cheap","slug":"cheap","goodAt":"Quick answers.","runtime":"http","provider":"openrouter"}])),
            projects: kaito_notch::menu::ai::project_rows(&serde_json::json!([
                {"id":"p1","name":"Kaito","slug":"kaito","folder":"C:\\code\\kaito","mode":"approvals","approve":["install","git"],"brain":{"runtime":"claude"}},
                {"id":"p2","name":"Scratch","folder":"C:\\code\\scratch","mode":"autonomous","approve":[],"brain":{"runtime":"codex"}}])),
            keys: kaito_notch::menu::ai::key_rows(&serde_json::json!({"anthropic": true, "openai": false})),
            team_simple: true,
            skills: kaito_notch::menu::ai::skill_rows(&serde_json::json!([{"id":"plan-first","name":"Plan first","about":"Agrees on what you want before building it.","from":"Superpowers","on":true},{"id":"rea","name":"Look inside apps","about":"Studies how finished programs work. Needs its own install.","from":"REA","url":"https://github.com/morluto/rea"}])),
            board: kaito_notch::menu::board::columns(&serde_json::json!([
                {"id":"1","chatId":"c","state":"todo","title":"Write the release notes","project":"Kaito","at":5},
                {"id":"2","chatId":"c","state":"working","title":"Compare three invoice tools","agent":"Researcher","model":"Gemini Neon","project":"Kaito","at":4},
                {"id":"3","chatId":"c","state":"needs","title":"Build the settings page","agent":"Main","model":"Claude Opus 5.6","project":"Kaito","note":"Wants to run: npm install","at":3},
                {"id":"4","chatId":"c","state":"done","title":"Fix the login page","agent":"Main","model":"Claude Opus 5.6","project":"Kaito","files":3,"tests":true,"at":2},
                {"id":"5","chatId":"c","state":"checked","title":"Plan the week","agent":"Planner","model":"GPT-6.3 Astra","project":"Kaito","at":1}]),
                &[("site".into(), "Codex".into(), "No result from Bash · 12 min".into(), "quiet".into())]),
            api_keys: vec![], api_status: String::new(), api_address: String::new(),
        };
        let win = preview(&view, page).unwrap();
        // the Agents page scrolls: render it tall to see it all
        win.window().set_size(slint::LogicalSize::new(880.0, if page == Page::Agents { 1500.0 } else { 560.0 }));
        win.set_task_tab(tab);
        win.set_agents_tab(tab);
        win.show().unwrap();
        let px = win.window().take_snapshot().unwrap();
        win.hide().unwrap();
        let info = skia_safe::ImageInfo::new((px.width() as i32, px.height() as i32), skia_safe::ColorType::RGBA8888, skia_safe::AlphaType::Unpremul, None);
        let img = skia_safe::images::raster_from_data(&info, skia_safe::Data::new_copy(px.as_bytes()), px.width() as usize * 4).unwrap();
        let png = img.encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap();
        std::fs::write(out.join(format!("menu-{}{}.png", page.id(), if tab > 0 { "-tab" } else { "" })), png.as_bytes()).unwrap();
    }
}
