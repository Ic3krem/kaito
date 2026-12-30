//! The signals thread: volume from Core Audio, and what plays from `mediaremote-adapter` (macOS lets only its own programs
//! ask since 15.4, so a system `perl` does). Listeners only post a message here; this thread reads and delivers.
#[path = "volume.rs"]
mod volume;

use super::{nowplaying::Stream, MediaCmd, MediaSession, Signal};
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::{NSData, NSDataBase64DecodingOptions, NSString};
use std::{ffi::c_void, io::{BufRead, BufReader}, path::PathBuf, process::{Command, Stdio}, sync::{atomic::{AtomicI32, Ordering}, mpsc}, time::{Duration, Instant}};

const MAX_COVER: usize = 512 * 1024;

enum Msg { Line(String), NoMedia, Level, Devices, Cmd(MediaCmd) }

pub struct SignalsHandle { tx: mpsc::Sender<Msg> }

impl SignalsHandle { pub fn send(&self, c: MediaCmd) { let _ = self.tx.send(Msg::Cmd(c)); } }

/// Start the thread. `deliver` runs on it: hand signals to the UI thread from there.
pub fn start(deliver: impl Fn(Signal) + Send + 'static) -> SignalsHandle {
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    std::thread::Builder::new().name("kaito-signals".into()).spawn(move || {
        // the island starts on sample data: say that nothing plays, or it shows the sample song
        deliver(Signal::Media(None));
        deliver(Signal::Sessions(vec![]));
        let media = tx2.clone();
        std::thread::spawn(move || listen(media));
        let mut st = State { tx: Box::leak(Box::new(tx2)), stream: Stream::default(), cover: None, output: None, ours: None };
        volume::watch_devices(on_devices, st.data());
        st.devices(&deliver);
        while let Ok(m) = rx.recv() { st.on(m, &deliver); }
    }).expect("signals thread");
    SignalsHandle { tx }
}

extern "C" fn on_devices(_: u32, _: u32, _: *const volume::Address, tx: *mut c_void) -> i32 { let _ = unsafe { &*(tx as *const mpsc::Sender<Msg>) }.send(Msg::Devices); 0 }
extern "C" fn on_level(_: u32, _: u32, _: *const volume::Address, tx: *mut c_void) -> i32 { let _ = unsafe { &*(tx as *const mpsc::Sender<Msg>) }.send(Msg::Level); 0 }

/// The script; its framework lies beside it.
fn adapter() -> Option<Command> {
    let pl: PathBuf = crate::system::startup::find(&std::env::current_exe().ok()?, "mediaremote/mediaremote-adapter.pl", "out/mediaremote/mediaremote-adapter.pl")?;
    let mut c = Command::new("/usr/bin/perl");
    c.arg(&pl).arg(pl.with_file_name("MediaRemoteAdapter.framework")).stdin(Stdio::null()).stderr(Stdio::null());
    Some(c)
}

/// The running adapter, 0 when none.
static ADAPTER: AtomicI32 = AtomicI32::new(0);

/// Kaito quits: end the adapter now, not at its next line.
pub fn stop() {
    let pid = ADAPTER.swap(0, Ordering::Relaxed);
    if pid > 0 { unsafe { libc::kill(pid, libc::SIGTERM); } }
}

/// Passes the adapter's lines on, and starts it again when it ends. After three short runs in a row it no longer works here.
/// ponytail: if Kaito is killed, the adapter ends at its next line (closed pipe), not at once.
fn listen(tx: mpsc::Sender<Msg>) {
    let mut short = 0;
    while short < 3 {
        let began = Instant::now();
        let child = adapter().and_then(|mut c| c.args(["stream", "--micros", "--debounce=100"]).stdout(Stdio::piped()).spawn().ok());
        let Some(mut child) = child else { break };
        ADAPTER.store(child.id() as i32, Ordering::Relaxed);
        for l in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
            if tx.send(Msg::Line(l)).is_err() { let _ = child.kill(); }
        }
        ADAPTER.store(0, Ordering::Relaxed); // before wait: after it the number may belong to another program
        let _ = child.wait();
        short = if began.elapsed() < Duration::from_secs(20) { short + 1 } else { 0 };
        std::thread::sleep(Duration::from_secs(2));
    }
    let _ = tx.send(Msg::NoMedia);
}

struct State {
    tx: &'static mpsc::Sender<Msg>,
    stream: Stream,
    cover: Option<Vec<u8>>,
    output: Option<u32>,
    /// When we last moved the volume ourselves: the change that follows raises no toast.
    ours: Option<Instant>,
}

impl State {
    fn data(&self) -> *mut c_void { self.tx as *const mpsc::Sender<Msg> as *mut c_void }

    fn on(&mut self, m: Msg, deliver: &impl Fn(Signal)) {
        match m {
            Msg::Line(l) => self.media(&l, deliver),
            Msg::NoMedia => { deliver(Signal::Media(None)); deliver(Signal::Sessions(vec![])); deliver(Signal::NoMedia); }
            Msg::Level => self.level(true, deliver),
            Msg::Devices => self.devices(deliver),
            Msg::Cmd(MediaCmd::SetVolume(l)) => if let Some(d) = self.output { self.ours = Some(Instant::now()); volume::set_level(d, l); }
            Msg::Cmd(c) => {
                // MediaRemote's own numbers
                let id = match c { MediaCmd::PlayPause => "2", MediaCmd::Next => "4", _ => "5" };
                if let Some(mut a) = adapter() { let _ = a.args(["send", id]).stdout(Stdio::null()).status(); }
            }
        }
    }

    fn media(&mut self, line: &str, deliver: &impl Fn(Signal)) {
        let Some(new_cover) = self.stream.line(line) else { return };
        if new_cover {
            self.cover = self.stream.cover().filter(|b| b.len() / 4 * 3 <= MAX_COVER)
                .and_then(|b| NSData::initWithBase64EncodedString_options(objc2::AnyThread::alloc(), &NSString::from_str(b), NSDataBase64DecodingOptions::IgnoreUnknownCharacters)).map(|d| d.to_vec());
        }
        let id = self.stream.app_id();
        let name = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(&id)).firstObject().and_then(|a| a.localizedName()).map(|n| n.to_string())
            // "com.spotify.client" says less than nothing: better no name
            .unwrap_or_default();
        let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_micros() as f64);
        let np = self.stream.now_playing(wall, name, self.cover.clone());
        // macOS tells only about the one app its own media keys control
        let sessions = np.iter().map(|n| MediaSession { app: n.app_name.clone(), title: n.title.clone(), playing: n.playing, current: true }).collect();
        deliver(Signal::Media(np));
        deliver(Signal::Sessions(sessions));
    }

    fn level(&mut self, change: bool, deliver: &impl Fn(Signal)) {
        let Some((level, muted)) = self.output.and_then(volume::read) else { return };
        let ours = self.ours.is_some_and(|t| t.elapsed() < Duration::from_millis(700));
        deliver(Signal::Volume { level, muted, user_change: change && !ours });
    }

    /// First run, another output, or one plugged in: listen to the volume of the one in use.
    fn devices(&mut self, deliver: &impl Fn(Signal)) {
        let now = volume::current();
        if now != self.output {
            if let Some(d) = self.output { volume::unwatch_level(d, on_level, self.data()); }
            if let Some(d) = now { volume::watch_level(d, on_level, self.data()); }
            self.output = now;
            self.level(false, deliver);
        }
        deliver(Signal::Outputs(volume::outputs()));
    }
}
