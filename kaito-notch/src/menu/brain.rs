//! The brain folder (%APPDATA%\Kaito\brain, made by kaito-agents): where its notes are, opening them.
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Kaito").join("brain") }

/// What a project's "Brain" chip opens. None for an unknown chip or a slug that isn't one of ours.
pub fn project_target(root: &Path, slug: &str, what: &str) -> Option<PathBuf> {
    if slug.is_empty() || !slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') { return None; }
    Some(match what {
        "spec" => root.join("projects").join(slug).join("spec.md"),
        "notes" => root.join("projects").join(slug).join("notes.md"),
        "skills" => root.join("skills"),
        "logs" => root.join("logs"),
        _ => return None,
    })
}

/// Opens a file or folder Kaito built the path of (never user text) with its default app.
pub fn open(target: &Path) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    if !target.exists() { return Err("Not made yet: switch AI on once so Kaito sets up the brain.".into()); }
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target.as_os_str()), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err("Windows could not open it.".into()) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Memory, Project, Spec, Notes, Skill, Log, Note }

impl Kind {
    pub fn id(self) -> &'static str {
        match self { Kind::Memory => "memory", Kind::Project => "project", Kind::Spec => "spec", Kind::Notes => "notes", Kind::Skill => "skill", Kind::Log => "log", Kind::Note => "note" }
    }
}

/// A brain note (or a project, which is its folder). `path` is relative, with `/`.
#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub path: String, pub name: String, pub kind: Kind }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph { pub notes: Vec<Note>, pub edges: Vec<(usize, usize)> }

/// Newest logs kept in the graph; older ones are still on disk.
pub const LOGS_SHOWN: usize = 60;
/// Most notes the page shows: the layout is O(n²) on the menu thread, which also runs the mouse hook.
pub const MAX_NODES: usize = 300;

fn md_files(dir: &Path, rel: &str, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut ents: Vec<_> = rd.flatten().collect();
    ents.sort_by_key(|e| e.file_name());
    for e in ents {
        let name = e.file_name().to_string_lossy().into_owned();
        let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            let work = r.starts_with("projects/") && r.matches('/').count() == 2 && name == "work";
            if name != ".obsidian" && !work { md_files(&e.path(), &r, out); }
        } else if ft.is_file() && name.ends_with(".md") { out.push(r); }
    }
}

/// Every note under `root` (code in projects\*\work left out), with links: `[[name]]`, project → its notes and logs.
pub fn scan(root: &Path) -> Graph {
    let mut files = Vec::new();
    md_files(root, "", &mut files);
    let mut logs: Vec<String> = files.iter().filter(|f| f.starts_with("logs/")).cloned().collect();
    logs.sort_by(|a, b| b.cmp(a));
    logs.truncate(LOGS_SHOWN);
    let mut g = Graph::default();
    let mut projects: Vec<String> = std::fs::read_dir(root.join("projects")).into_iter().flatten().flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    projects.sort();
    projects.truncate(MAX_NODES / 3);
    for p in &projects { g.notes.push(Note { path: format!("projects/{p}"), name: p.clone(), kind: Kind::Project }); }
    // over the cap, keep memory, then project notes, skills, other notes, logs
    let rank = |f: &String| if f == "memory.md" { 0 } else if f.starts_with("projects/") { 1 } else if f.starts_with("skills/") { 2 } else if f.starts_with("logs/") { 4 } else { 3 };
    let mut files: Vec<String> = files.into_iter().filter(|f| !f.starts_with("logs/") || logs.contains(f)).collect();
    files.sort_by_key(rank); // stable: keeps the folder order within a rank
    files.truncate(MAX_NODES - g.notes.len());
    for f in files.iter() {
        let stem = f.rsplit('/').next().unwrap_or(f).trim_end_matches(".md").to_string();
        let kind = match f.as_str() {
            "memory.md" => Kind::Memory,
            _ if f.starts_with("skills/") => Kind::Skill,
            _ if f.starts_with("logs/") => Kind::Log,
            _ if f.starts_with("projects/") && f.ends_with("/spec.md") => Kind::Spec,
            _ if f.starts_with("projects/") && f.ends_with("/notes.md") => Kind::Notes,
            _ => Kind::Note,
        };
        let name = if matches!(kind, Kind::Spec | Kind::Notes) { format!("{} · {stem}", f.split('/').nth(1).unwrap_or("")) } else { stem };
        g.notes.push(Note { path: f.clone(), name, kind });
    }
    let project_of = |slug: &str| g.notes.iter().position(|n| n.kind == Kind::Project && n.name == slug);
    // link targets by lower-case path (no .md) and by file name, built once
    let mut by_name: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, m) in g.notes.iter().enumerate().rev() {
        if m.kind == Kind::Project { continue; }
        let p = m.path.trim_end_matches(".md").to_lowercase();
        by_name.insert(p.rsplit('/').next().unwrap_or("").to_string(), i);
        by_name.insert(p, i);
    }
    let mut edges = Vec::new();
    for (i, n) in g.notes.iter().enumerate() {
        if n.kind == Kind::Project { continue; }
        let text = std::fs::read_to_string(root.join(&n.path)).unwrap_or_default();
        let owner = match n.kind {
            Kind::Spec | Kind::Notes => n.path.split('/').nth(1).map(str::to_string),
            Kind::Log => text.lines().take(3).find_map(|l| l.strip_prefix("project: ")).map(|s| s.trim().to_string()),
            _ => None,
        };
        if let Some(j) = owner.as_deref().and_then(project_of) { edges.push((j.min(i), j.max(i))); }
        for link in text.split("[[").skip(1).filter_map(|t| t.split("]]").next()) {
            let target = link.split('|').next().unwrap_or("").trim().to_lowercase();
            let hit = by_name.get(&target).copied();
            if let Some(j) = hit.filter(|&j| j != i) { edges.push((j.min(i), j.max(i))); }
        }
    }
    edges.sort();
    edges.dedup();
    g.edges = edges;
    g
}

/// A force layout in a `w` × `h` box: deterministic (seeded on a circle), every point inside a 24 px margin.
pub fn layout(n: usize, edges: &[(usize, usize)], w: f32, h: f32, iters: usize) -> Vec<(f32, f32)> {
    const M: f32 = 24.0;
    if n == 0 { return Vec::new(); }
    let (cx, cy) = (w / 2.0, h / 2.0);
    let mut p: Vec<(f32, f32)> = (0..n).map(|i| {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        (cx + (w / 2.0 - M) * 0.8 * a.cos(), cy + (h / 2.0 - M) * 0.8 * a.sin())
    }).collect();
    let k = ((w - 2.0 * M) * (h - 2.0 * M) / n as f32).sqrt().max(1.0);
    for it in 0..iters {
        let temp = (w.min(h) / 10.0) * (1.0 - it as f32 / iters as f32) + 0.5;
        let mut d = vec![(0.0f32, 0.0f32); n];
        for i in 0..n {
            for j in (i + 1)..n {
                let (dx, dy) = (p[i].0 - p[j].0, p[i].1 - p[j].1);
                let dist = (dx * dx + dy * dy).sqrt().max(0.01);
                let f = k * k / dist;
                d[i].0 += dx / dist * f; d[i].1 += dy / dist * f;
                d[j].0 -= dx / dist * f; d[j].1 -= dy / dist * f;
            }
        }
        for &(a, b) in edges.iter().filter(|(a, b)| *a < n && *b < n) {
            let (dx, dy) = (p[a].0 - p[b].0, p[a].1 - p[b].1);
            let dist = (dx * dx + dy * dy).sqrt().max(0.01);
            let f = dist * dist / k;
            d[a].0 -= dx / dist * f; d[a].1 -= dy / dist * f;
            d[b].0 += dx / dist * f; d[b].1 += dy / dist * f;
        }
        for i in 0..n {
            // a weak pull to the centre keeps unlinked notes from piling on the edges
            d[i].0 += (cx - p[i].0) * 0.05 * k / 10.0; d[i].1 += (cy - p[i].1) * 0.05 * k / 10.0;
            let len = (d[i].0 * d[i].0 + d[i].1 * d[i].1).sqrt().max(0.01);
            p[i].0 = (p[i].0 + d[i].0 / len * len.min(temp)).clamp(M, w - M);
            p[i].1 = (p[i].1 + d[i].1 / len * len.min(temp)).clamp(M, h - M);
        }
    }
    p
}

/// Notes whose name, path or text contains `q` (case ignored).
pub fn search(root: &Path, g: &Graph, q: &str) -> Vec<usize> {
    let q = q.trim().to_lowercase();
    if q.is_empty() { return Vec::new(); }
    g.notes.iter().enumerate().filter(|(_, n)| n.name.to_lowercase().contains(&q) || n.path.to_lowercase().contains(&q)
        || (n.kind != Kind::Project && std::fs::read_to_string(root.join(&n.path)).is_ok_and(|t| t.to_lowercase().contains(&q)))).map(|(i, _)| i).collect()
}

/// The text the side panel shows for a note (a project shows its spec).
pub fn note_text(root: &Path, n: &Note) -> String {
    let file = if n.kind == Kind::Project { root.join(&n.path).join("spec.md") } else { root.join(&n.path) };
    let t = std::fs::read_to_string(file).unwrap_or_default();
    // ponytail: the panel shows the first 20k characters; Edit opens the whole note.
    t.chars().take(20_000).collect()
}

/// A new empty note in the brain's top folder ("New note.md", "New note 2.md", …).
pub fn new_note(root: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    let mut n = 1;
    loop {
        let p = root.join(if n == 1 { "New note.md".to_string() } else { format!("New note {n}.md") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut f) => { use std::io::Write; f.write_all(b"# New note\n\n")?; return Ok(p); }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// obsidian://open?path=<root>, percent-encoded; Err when Obsidian isn't installed (then the caller opens the folder).
pub fn open_in_obsidian(root: &Path) -> Result<(), String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let enc: String = root.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(format!("obsidian://open?path={enc}")), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err("Obsidian is not installed".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("kaito-brain-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn put(root: &Path, rel: &str, text: &str) { let p = root.join(rel); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, text).unwrap(); }

    #[test]
    fn scan_kinds_and_links() {
        let r = tmp();
        put(&r, "memory.md", "# Memory\nsee [[deploy]]");
        put(&r, "skills/deploy.md", "How to deploy");
        put(&r, "projects/app/spec.md", "spec");
        put(&r, "projects/app/notes.md", "notes [[memory]]");
        put(&r, "logs/2026-12-01 hello.md", "chat: aaaaaaaaaaaa\nproject: app\n\n# hello");
        let g = scan(&r);
        let at = |p: &str| g.notes.iter().position(|n| n.path == p).unwrap();
        assert_eq!(g.notes[at("projects/app")].kind, Kind::Project);
        assert_eq!(g.notes[at("memory.md")].kind, Kind::Memory);
        assert_eq!(g.notes[at("skills/deploy.md")].kind, Kind::Skill);
        assert_eq!(g.notes[at("logs/2026-12-01 hello.md")].kind, Kind::Log);
        let has = |a: &str, b: &str| { let (i, j) = (at(a), at(b)); g.edges.contains(&(i.min(j), i.max(j))) };
        assert!(has("memory.md", "skills/deploy.md"));
        assert!(has("projects/app", "projects/app/spec.md"));
        assert!(has("projects/app", "projects/app/notes.md"));
        assert!(has("projects/app/notes.md", "memory.md"));
        assert!(has("projects/app", "logs/2026-12-01 hello.md"));
    }

    #[test]
    fn scan_skips_work() {
        let r = tmp();
        put(&r, "projects/app/notes.md", "n");
        put(&r, "projects/app/work/README.md", "code");
        put(&r, ".obsidian/x.md", "o");
        let g = scan(&r);
        assert!(g.notes.iter().all(|n| !n.path.contains("/work/") && !n.path.starts_with(".obsidian")));
        assert_eq!(search(&r, &g, "code"), Vec::<usize>::new());
    }

    #[test]
    fn scan_missing_root_is_empty() {
        assert_eq!(scan(&tmp().join("nope")), Graph::default());
    }

    #[test]
    fn layout_stays_in_bounds_and_is_stable() {
        let edges = [(0, 1), (1, 2), (2, 3), (0, 4)];
        let a = layout(12, &edges, 560.0, 420.0, 120);
        assert_eq!(a, layout(12, &edges, 560.0, 420.0, 120));
        assert!(a.iter().all(|&(x, y)| (24.0..=536.0).contains(&x) && (24.0..=396.0).contains(&y)));
        // linked notes end up closer than the average pair
        let d = |i: usize, j: usize| ((a[i].0 - a[j].0).powi(2) + (a[i].1 - a[j].1).powi(2)).sqrt();
        let avg = (0..12).flat_map(|i| (i + 1..12).map(move |j| (i, j))).map(|(i, j)| d(i, j)).sum::<f32>() / 66.0;
        assert!(d(0, 1) < avg);
    }

    #[test]
    fn scan_caps_nodes_keeping_memory_and_projects() {
        let r = tmp();
        put(&r, "memory.md", "m");
        put(&r, "projects/app/spec.md", "s");
        for i in 0..400 { put(&r, &format!("skills/s{i:03}.md"), "x [[memory]]"); }
        let g = scan(&r);
        assert!(g.notes.len() <= MAX_NODES);
        assert!(g.notes.iter().any(|n| n.kind == Kind::Memory) && g.notes.iter().any(|n| n.kind == Kind::Project));
        assert!(g.edges.iter().all(|&(a, b)| a < g.notes.len() && b < g.notes.len()));
    }

    #[test]
    fn new_note_never_overwrites() {
        let r = tmp();
        let a = new_note(&r).unwrap();
        std::fs::write(&a, "mine").unwrap();
        let b = new_note(&r).unwrap();
        assert_ne!(a, b);
        assert_eq!(std::fs::read_to_string(a).unwrap(), "mine");
    }

    #[test]
    fn chips_open_inside_the_brain_only() {
        let r = Path::new(r"C:\b");
        assert_eq!(project_target(r, "my-app", "spec"), Some(PathBuf::from(r"C:\b\projects\my-app\spec.md")));
        assert_eq!(project_target(r, "my-app", "logs"), Some(PathBuf::from(r"C:\b\logs")));
        assert_eq!(project_target(r, "..", "spec"), None);
        assert_eq!(project_target(r, r"a\..\..", "notes"), None);
        assert_eq!(project_target(r, "app", "other"), None);
    }
}
