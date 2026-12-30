//! Kaito's own updates: asks GitHub for the newest release (at start and once a day, or on request), and when the user
//! presses Update downloads this system's installer, checks its SHA-256 against the one GitHub lists, and hands over to it
//! as Kaito ends. Nothing is downloaded or installed without that press.
use serde_json::Value;
use std::{io::{Read, Write}, path::{Path, PathBuf}, process::Command, sync::{mpsc, Mutex}, time::Duration};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "Ic3krem/kaito";
const FIRST: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(24 * 3600);
/// More than any Kaito installer; the rest of a wrong answer is not read.
const MAX: u64 = 400 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Release { pub version: String, pub page: String, pub file: String, pub url: String, pub size: u64, pub sha256: String }

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    Latest,
    /// A newer version; `install`: this copy can replace itself (else its button opens the download page).
    Found { version: String, install: bool },
    Loading { version: String, pct: u8 },
    /// Downloaded and checked: Kaito quits now and `hand_over` does the rest.
    Ready { version: String },
    Failed { version: Option<String>, why: String },
}

impl State {
    /// The Settings row: its text, its button ("" = none), and the version on offer for the sidebar ("" = none).
    pub fn row(&self) -> (String, &'static str, String) {
        match self {
            State::Idle => ("Updates come from Kaito's page on GitHub.".into(), "Check", String::new()),
            State::Checking => ("Asking GitHub…".into(), "", String::new()),
            State::Latest => ("This is the newest version.".into(), "Check", String::new()),
            State::Found { version, install: true } => (format!("Kaito {version} is ready. Kaito closes, updates and opens again; AI work that is running stops."), "Update", version.clone()),
            State::Found { version, install: false } => (format!("Kaito {version} is out. This copy was not installed by its installer, so download it from GitHub."), "Open page", version.clone()),
            State::Loading { version, pct } => (format!("Downloading Kaito {version}: {pct}%"), "", String::new()),
            State::Ready { version } => (format!("Installing Kaito {version}…"), "", String::new()),
            State::Failed { version, why } => (why.clone(), "Try again", version.clone().unwrap_or_default()),
        }
    }
}

/// "3.10.2" or "v3.10.2" as numbers; anything else is no version.
fn parse(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok());
    let r = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(r)
}

/// The release in GitHub's answer when it is newer than `current`. Err when it is newer but cannot be trusted or used.
fn newer(v: &Value, current: &str) -> Result<Option<Release>, String> {
    let bad = || "GitHub sent something unreadable.".to_string();
    let tag = v["tag_name"].as_str().ok_or_else(bad)?;
    let (new, now) = (parse(tag).ok_or_else(bad)?, parse(current).ok_or_else(bad)?);
    if new <= now || v["draft"] == true || v["prerelease"] == true { return Ok(None); }
    let version = new.map(|n| n.to_string()).join(".");
    let file = if cfg!(target_os = "macos") { format!("Kaito-{version}.dmg") } else { format!("Kaito-{version}-Setup.exe") };
    // out, but this system's installer is not up yet: nothing to offer
    let Some(a) = v["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"] == file.as_str() && a["state"].as_str().unwrap_or("uploaded") == "uploaded")) else { return Ok(None) };
    let sha256 = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|d| d.len() == 64).ok_or("GitHub lists no checksum for this version, so Kaito will not install it.")?.to_lowercase();
    let size = a["size"].as_u64().filter(|s| (1..=MAX).contains(s)).ok_or_else(bad)?;
    Ok(Some(Release {
        page: format!("https://github.com/{REPO}/releases/tag/v{version}"), url: format!("https://github.com/{REPO}/releases/download/v{version}/{file}"),
        version, file, size, sha256,
    }))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(30)).https_only(true).user_agent(&format!("Kaito/{VERSION}")).build()
}

/// The newest release when it is newer than `current`.
pub fn check(current: &str) -> Result<Option<Release>, String> {
    match agent().get(&format!("https://api.github.com/repos/{REPO}/releases/latest")).set("Accept", "application/vnd.github+json").call() {
        Ok(b) => newer(&b.into_string().ok().and_then(|b| serde_json::from_str(&b).ok()).unwrap_or_default(), current),
        Err(ureq::Error::Status(403 | 429, _)) => Err("GitHub's hourly limit is reached. Try again later.".into()),
        Err(ureq::Error::Status(c, _)) => Err(format!("GitHub error {c}. Try again later.")),
        Err(_) => Err("Can't reach GitHub. Check the internet connection.".into()),
    }
}

/// Copies `from` to `to`; the file stays only when its size and SHA-256 are the ones GitHub lists.
fn save(from: impl Read, to: &Path, r: &Release, mut progress: impl FnMut(u8)) -> Result<(), String> {
    let disk = |e: std::io::Error| format!("The update could not be saved: {e}");
    let mut from = from.take(r.size + 1);
    let mut out = std::fs::File::create(to).map_err(disk)?;
    let (mut sum, mut buf, mut done, mut shown) = (ring::digest::Context::new(&ring::digest::SHA256), vec![0u8; 64 << 10], 0u64, 101u8);
    loop {
        let n = from.read(&mut buf).map_err(|_| "The download stopped. Check the internet connection.")?;
        if n == 0 { break; }
        sum.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(disk)?;
        done += n as u64;
        let pct = (done * 100 / r.size).min(100) as u8;
        if pct != shown { shown = pct; progress(pct); }
    }
    out.sync_all().map_err(disk)?;
    drop(out);
    let hex: String = sum.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if done == r.size && hex == r.sha256 { return Ok(()); }
    let _ = std::fs::remove_file(to);
    Err("The download is damaged, so Kaito did not install it. Try again.".into())
}

fn dir() -> PathBuf { crate::paths::cache().join("update") }

/// Downloads into an empty folder of its own: an installer also loads what lies beside it.
pub fn download(r: &Release, dir: &Path, progress: impl FnMut(u8)) -> Result<PathBuf, String> {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("The update could not be saved: {e}"))?;
    let to = dir.join(&r.file);
    let b = agent().get(&r.url).call().map_err(|_| "The download did not start. Try again later.")?;
    save(b.into_reader(), &to, r, progress)?;
    Ok(to)
}

/// What runs once Kaito has ended.
static NEXT: Mutex<Option<Command>> = Mutex::new(None);

/// Kaito is about to exit: starts the installer, if an update is waiting.
pub fn hand_over() {
    if let Some(mut c) = NEXT.lock().unwrap().take() { if let Err(e) = c.spawn() { eprintln!("update: {e}"); } }
}

/// This copy can replace itself: Kaito's installer put it here (its uninstaller is beside it).
#[cfg(windows)]
fn installed() -> bool { std::env::current_exe().is_ok_and(|e| e.with_file_name("unins000.exe").is_file()) }

/// The installer over this copy (tools/kaito.iss). Its two tasks stay as the user has them now; `/relaunch=1` opens Kaito again.
#[cfg(windows)]
pub fn installer(file: &Path) -> Result<Command, String> {
    let mut c = Command::new(file);
    c.args(["/SILENT", "/NORESTART", "/MERGETASKS=!startup,!desktopicon", "/relaunch=1"]);
    Ok(c)
}

/// The .app this runs from.
#[cfg(target_os = "macos")]
fn bundle() -> Option<PathBuf> { std::env::current_exe().ok()?.ancestors().nth(3).filter(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf) }
#[cfg(target_os = "macos")]
fn installed() -> bool { bundle().is_some() }
#[cfg(target_os = "macos")]
fn installer(file: &Path) -> Result<Command, String> { swap(file, &bundle().ok_or("Kaito does not know where it is installed.")?, std::process::id()) }

/// Takes the app out of the .dmg and checks it; the command waits for `pid` to end, puts the new app in the old one's
/// place and opens it. When macOS does not allow that, the old app stays and the .dmg opens for a move by hand.
#[cfg(target_os = "macos")]
pub fn swap(dmg: &Path, app: &Path, pid: u32) -> Result<Command, String> {
    let (dir, parent) = (dmg.parent().ok_or("No update folder.")?, app.parent().ok_or("No app folder.")?);
    // opened straight from the .dmg or the Downloads folder, macOS runs a read-only copy
    let probe = parent.join(format!(".kaito-{pid}"));
    if app.components().any(|c| c.as_os_str() == "AppTranslocation") || std::fs::write(&probe, "").is_err() {
        return Err("Move Kaito to the Applications folder, open it from there and try again.".into());
    }
    let _ = std::fs::remove_file(probe);
    let run = |c: &mut Command| c.output().is_ok_and(|o| o.status.success());
    let (at, new) = (dir.join("dmg"), dir.join("Kaito.app"));
    if !run(Command::new("/usr/bin/hdiutil").args(["attach", "-nobrowse", "-readonly", "-mountpoint"]).arg(&at).arg(dmg)) { return Err("The update could not be opened.".into()); }
    let copied = run(Command::new("/usr/bin/ditto").arg(at.join("Kaito.app")).arg(&new));
    run(Command::new("/usr/bin/hdiutil").args(["detach", "-force"]).arg(&at));
    if !copied || !run(Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&new)) { return Err("The update is damaged, so Kaito did not install it. Try again.".into()); }
    let mut c = Command::new("/bin/sh");
    c.args(["-c", r#"
i=0; while kill -0 "$1" 2>/dev/null && [ $i -lt 100 ]; do sleep 0.2; i=$((i+1)); done
old="$4/old.app"
if /usr/bin/ditto "$2" "$old" && /bin/rm -rf "$2" && /usr/bin/ditto "$3" "$2"; then /bin/rm -rf "$old"
else [ -d "$old" ] && /usr/bin/ditto "$old" "$2"; /usr/bin/open "$5"; fi
/usr/bin/open "$2""#, "kaito-update", &pid.to_string()]).arg(app).arg(&new).arg(dir).arg(dmg);
    Ok(c)
}

pub struct Updater { tx: mpsc::Sender<()> }
impl Updater {
    /// The Settings row's button: looks for an update, or takes the one that was found.
    pub fn press(&self) { let _ = self.tx.send(()); }
}

/// `auto` is asked before every check nobody pressed for. After `State::Ready` Kaito has to quit.
pub fn start(auto: impl Fn() -> bool + Send + 'static, deliver: impl Fn(State) + Send + 'static) -> Updater {
    let (tx, rx) = mpsc::channel::<()>();
    std::thread::Builder::new().name("kaito-update".into()).spawn(move || {
        let (mut found, mut wait): (Option<Release>, _) = (None, FIRST);
        loop {
            let pressed = match rx.recv_timeout(wait) { Ok(()) => true, Err(mpsc::RecvTimeoutError::Timeout) => false, Err(_) => return };
            // what the last update left; not sooner, its installer may still be closing
            if wait == FIRST { let _ = std::fs::remove_dir_all(dir()); }
            wait = EVERY;
            match (&found, pressed) {
                (Some(r), true) if !installed() => { crate::system::shell(r.page.as_ref()); }
                (Some(r), true) => {
                    let v = || r.version.clone();
                    deliver(State::Loading { version: v(), pct: 0 });
                    let next = download(r, &dir(), |pct| deliver(State::Loading { version: v(), pct })).and_then(|f| installer(&f));
                    match next {
                        Ok(c) => { *NEXT.lock().unwrap() = Some(c); deliver(State::Ready { version: v() }); }
                        Err(why) => deliver(State::Failed { version: Some(v()), why }),
                    }
                }
                (_, false) if !auto() => {}
                _ => {
                    if pressed { deliver(State::Checking); }
                    match check(VERSION) {
                        Ok(r) => {
                            deliver(match &r { Some(r) => State::Found { version: r.version.clone(), install: installed() }, None if pressed => State::Latest, None => State::Idle });
                            found = r;
                        }
                        Err(why) if pressed => deliver(State::Failed { version: None, why }),
                        Err(_) => {} // nobody asked: the next day tries again
                    }
                }
            }
            while rx.try_recv().is_ok() {} // presses while busy
        }
    }).expect("update thread");
    Updater { tx }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SUM: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"; // of "abc"

    fn release(tag: &str) -> Value {
        let v = tag.trim_start_matches('v');
        let a = |name: String| json!({"name": name, "state": "uploaded", "size": 3, "digest": format!("sha256:{SUM}"), "browser_download_url": "https://evil.example/x.exe"});
        json!({"tag_name": tag, "draft": false, "prerelease": false, "assets": [a(format!("Kaito-{v}-Setup.exe")), a(format!("Kaito-{v}.dmg"))]})
    }

    #[test]
    fn only_a_newer_version_is_offered_and_from_our_own_page() {
        for (tag, now, want) in [("v3.1.0", "3.1.0", false), ("v3.0.9", "3.1.0", false), ("v3.10.0", "3.9.0", true), ("v4.0.0", "3.9.9", true)] {
            assert_eq!(newer(&release(tag), now).unwrap().is_some(), want, "{tag} over {now}");
        }
        let r = newer(&release("v4.0.0"), "3.0.0").unwrap().unwrap();
        assert!(r.url.starts_with("https://github.com/Ic3krem/kaito/releases/download/v4.0.0/Kaito-4.0.0"), "never the address in the answer: {}", r.url);
    }

    #[test]
    fn what_cannot_be_trusted_is_not_offered() {
        let mut v = release("v4.0.0"); v["prerelease"] = json!(true);
        assert_eq!(newer(&v, "3.0.0"), Ok(None));
        let mut v = release("v4.0.0"); v["assets"] = json!([]);
        assert_eq!(newer(&v, "3.0.0"), Ok(None), "no installer yet");
        let mut v = release("v4.0.0"); for a in v["assets"].as_array_mut().unwrap() { a["digest"] = Value::Null; }
        assert!(newer(&v, "3.0.0").is_err(), "no checksum");
        for bad in [json!({}), json!({"tag_name": "v4.0"}), json!({"tag_name": "v4.0.0-beta"}), json!({"tag_name": "../../x"})] { assert!(newer(&bad, "3.0.0").is_err(), "{bad}"); }
    }

    #[test]
    fn a_file_stays_only_when_its_checksum_matches() {
        let r = newer(&release("v4.0.0"), "3.0.0").unwrap().unwrap();
        let p = std::env::temp_dir().join(format!("kaito-update-{}", std::process::id()));
        let mut seen = vec![];
        save(&b"abc"[..], &p, &r, |x| seen.push(x)).unwrap();
        assert_eq!((std::fs::read(&p).unwrap(), seen), (b"abc".to_vec(), vec![100]));
        for bad in [&b"abd"[..], b"ab", b"abcd", b""] { assert!(save(bad, &p, &r, |_| {}).is_err() && !p.exists(), "{bad:?}"); }
    }

    /// The Mac half after the download, with a pretend app: the new one is in the old one's place and was opened.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_new_app_takes_the_old_ones_place() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().canonicalize().unwrap().join(format!("kaito-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let ran = d.join("ran");
        let make = |at: &Path, id: &str| {
            let c = at.join("Kaito.app/Contents");
            std::fs::create_dir_all(c.join("MacOS")).unwrap();
            std::fs::write(c.join("Info.plist"), "<plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>test.kaito.swap</string><key>CFBundleExecutable</key><string>Kaito</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>").unwrap();
            std::fs::write(c.join("MacOS/Kaito"), format!("#!/bin/sh\necho {id} > '{}'\n", ran.display())).unwrap();
            std::fs::set_permissions(c.join("MacOS/Kaito"), std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(Command::new("/usr/bin/codesign").args(["--force", "--sign", "-"]).arg(at.join("Kaito.app")).status().unwrap().success());
        };
        let (apps, new, update) = (d.join("apps"), d.join("new"), d.join("update"));
        for p in [&apps, &new, &update] { std::fs::create_dir_all(p).unwrap(); }
        make(&apps, "old"); make(&new, "new");
        std::fs::write(apps.join("Kaito.app/Contents/left-over"), "").unwrap();
        let dmg = update.join("Kaito-9.9.9.dmg");
        assert!(Command::new("/usr/bin/hdiutil").args(["create", "-quiet", "-srcfolder"]).arg(&new).arg(&dmg).status().unwrap().success());
        let mut running = Command::new("/bin/sleep").arg("2").spawn().unwrap();
        let mut next = swap(&dmg, &apps.join("Kaito.app"), running.id()).unwrap().spawn().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert!(apps.join("Kaito.app/Contents/left-over").exists(), "waits until the old one has ended");
        running.wait().unwrap();
        assert!(next.wait().unwrap().success());
        for _ in 0..50 { if ran.exists() { break; } std::thread::sleep(Duration::from_millis(200)); }
        assert_eq!(std::fs::read_to_string(&ran).unwrap_or_default().trim(), "new", "the new one was opened");
        assert!(!apps.join("Kaito.app/Contents/left-over").exists(), "nothing of the old one stays");
        let _ = std::fs::remove_dir_all(d);
    }

    /// The real thing up to the installer: GitHub's answer, the download, the checksum. Needs the internet.
    #[test]
    #[ignore]
    fn live_download() {
        assert_eq!(check("999.0.0"), Ok(None));
        let r = check("0.0.1").unwrap().expect("a release");
        let d = std::env::temp_dir().join(format!("kaito-update-live-{}", std::process::id()));
        let mut last = 0;
        let f = download(&r, &d, |p| last = p).unwrap();
        println!("{} {} bytes", f.display(), std::fs::metadata(&f).unwrap().len());
        assert_eq!(last, 100);
        std::fs::remove_dir_all(d).unwrap();
    }
}
