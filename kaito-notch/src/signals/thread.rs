//! The signals thread (COM MTA): the current media session (GSMTC) and the default output's volume.
//! Event-driven: WinRT and Core Audio callbacks only post a message here; this thread re-reads and delivers.
use super::{app_name, MediaCmd, MediaSession, NowPlaying, Output, Signal};
use std::{sync::mpsc, time::Instant};
use windows::{
    core::{implement, Interface, GUID, PCWSTR},
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::DataReader,
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::PROPERTYKEY,
        Media::Audio::{
            eConsole, eRender, EDataFlow, ERole, Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl},
            IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
            DEVICE_STATE_ACTIVE,
        },
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ},
            SystemInformation::GetSystemTimePreciseAsFileTime,
        },
    },
};

/// A WinRT event handler that only wakes the signals thread.
fn ping<A: windows::core::RuntimeType + 'static>(tx: mpsc::Sender<Msg>) -> TypedEventHandler<Session, A> {
    TypedEventHandler::new(move |_, _| { let _ = tx.send(Msg::Media); Ok(()) })
}

/// Our own volume changes carry this context, so they do not raise the volume toast.
const OUR_CONTEXT: GUID = GUID::from_u128(0x6b1f3c2a_4d5e_4f60_9a7b_8c9d0e1f2a3b);
const MAX_COVER: u64 = 512 * 1024;

enum Msg { Media, Volume { level: u8, muted: bool, ours: bool }, Devices, Cmd(MediaCmd) }

pub struct SignalsHandle { tx: mpsc::Sender<Msg> }

impl SignalsHandle {
    pub fn send(&self, c: MediaCmd) { let _ = self.tx.send(Msg::Cmd(c)); }
}

/// Start the thread. `deliver` runs on it: hand signals to the UI thread from there.
pub fn start(deliver: impl Fn(Signal) + Send + 'static) -> SignalsHandle {
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    std::thread::Builder::new().name("kaito-signals".into()).spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mut st = State::new(tx2, &deliver);
        while let Ok(m) = rx.recv() { st.on(m, &deliver); }
    }).expect("signals thread");
    SignalsHandle { tx }
}

struct State {
    tx: mpsc::Sender<Msg>,
    mgr: Option<Manager>,
    session: Option<(Session, [i64; 3])>,
    cover_key: String,
    cover: Option<Vec<u8>>,
    devices: Option<IMMDeviceEnumerator>,
    _notify: Option<IMMNotificationClient>,
    volume: Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
}

impl State {
    fn new(tx: mpsc::Sender<Msg>, deliver: &impl Fn(Signal)) -> Self {
        let mut st = State { tx, mgr: None, session: None, cover_key: String::new(), cover: None, devices: None, _notify: None, volume: None };
        // Media: Windows 10 1809+; when it fails the Music tab says "Nothing playing".
        if let Ok(mgr) = Manager::RequestAsync().and_then(|op| op.join()) {
            let tx = st.tx.clone();
            let _ = mgr.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { let _ = tx.send(Msg::Media); Ok(()) }));
            let tx = st.tx.clone();
            let _ = mgr.SessionsChanged(&TypedEventHandler::new(move |_, _| { let _ = tx.send(Msg::Media); Ok(()) }));
            st.mgr = Some(mgr);
        }
        if let Ok(e) = unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            let n: IMMNotificationClient = Notify(st.tx.clone()).into();
            if unsafe { e.RegisterEndpointNotificationCallback(&n) }.is_ok() { st._notify = Some(n); }
            st.devices = Some(e);
        }
        st.media(deliver);
        st.devices(deliver);
        st
    }

    fn on(&mut self, m: Msg, deliver: &impl Fn(Signal)) {
        match m {
            Msg::Media => self.media(deliver),
            Msg::Volume { level, muted, ours } => deliver(Signal::Volume { level, muted, user_change: !ours }),
            Msg::Devices => self.devices(deliver),
            Msg::Cmd(c) => {
                let s = self.session.as_ref().map(|(s, _)| s);
                let _ = match c {
                    MediaCmd::PlayPause => s.map(|s| s.TryTogglePlayPauseAsync().and_then(|o| o.join())),
                    MediaCmd::Next => s.map(|s| s.TrySkipNextAsync().and_then(|o| o.join())),
                    MediaCmd::Previous => s.map(|s| s.TrySkipPreviousAsync().and_then(|o| o.join())),
                    MediaCmd::SetVolume(l) => {
                        if let Some((v, _)) = &self.volume { unsafe { let _ = v.SetMasterVolumeLevelScalar(l as f32 / 100.0, &OUR_CONTEXT); } }
                        None
                    }
                };
            }
        }
    }

    /// Re-read the current session; (re)subscribe its events when it changed.
    fn media(&mut self, deliver: &impl Fn(Signal)) {
        let cur = self.mgr.as_ref().and_then(|m| m.GetCurrentSession().ok());
        let same = match (&cur, &self.session) { (Some(a), Some((b, _))) => a.as_raw() == b.as_raw(), (None, None) => true, _ => false };
        if !same {
            if let Some((old, t)) = self.session.take() {
                let _ = old.RemoveMediaPropertiesChanged(t[0]);
                let _ = old.RemovePlaybackInfoChanged(t[1]);
                let _ = old.RemoveTimelinePropertiesChanged(t[2]);
            }
            if let Some(s) = &cur {
                let t = [
                    s.MediaPropertiesChanged(&ping(self.tx.clone())).unwrap_or_default(),
                    s.PlaybackInfoChanged(&ping(self.tx.clone())).unwrap_or_default(),
                    s.TimelinePropertiesChanged(&ping(self.tx.clone())).unwrap_or_default(),
                ];
                self.session = Some((s.clone(), t));
            }
        }
        let np = self.session.as_ref().map(|(s, _)| s.clone()).and_then(|s| self.read(&s));
        deliver(Signal::Media(np));
        deliver(Signal::Sessions(self.sessions()));
    }

    /// Every session with a title. ponytail: other sessions refresh on any media event, not on their own changes.
    fn sessions(&self) -> Vec<MediaSession> {
        let cur = self.session.as_ref().map(|(s, _)| s.as_raw());
        let Some(list) = self.mgr.as_ref().and_then(|m| m.GetSessions().ok()) else { return Vec::new() };
        list.into_iter().filter_map(|s| {
            let title = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?.Title().ok()?.to_string();
            if title.is_empty() { return None; }
            let playing = s.GetPlaybackInfo().ok()?.PlaybackStatus().ok()? == Status::Playing;
            Some(MediaSession { app: app_name(&s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default()), title, playing, current: Some(s.as_raw()) == cur })
        }).collect()
    }

    fn read(&mut self, s: &Session) -> Option<NowPlaying> {
        let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = props.Title().ok()?.to_string();
        if title.is_empty() { return None; }
        let artist = props.Artist().map(|a| a.to_string()).unwrap_or_default();
        let album = props.AlbumTitle().map(|a| a.to_string()).unwrap_or_default();
        let app_id = s.SourceAppUserModelId().map(|a| a.to_string()).unwrap_or_default();
        let tl = s.GetTimelineProperties().ok()?;
        let pb = s.GetPlaybackInfo().ok()?;
        let playing = pb.PlaybackStatus().ok()? == Status::Playing;
        let rate = pb.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0) as f32;
        let ticks = |t: windows::Foundation::TimeSpan| (t.Duration.max(0) / 10_000) as u64;
        let duration_ms = ticks(tl.EndTime().ok()?).saturating_sub(ticks(tl.StartTime().ok()?));
        let mut position_ms = ticks(tl.Position().ok()?);
        // Players report the position at LastUpdatedTime; add the time since then while playing.
        if playing {
            let last = tl.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
            let ft = unsafe { GetSystemTimePreciseAsFileTime() };
            let now = ((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64;
            if last > 0 && now > last { position_ms += ((now - last) as f64 / 10_000.0 * rate.max(0.0) as f64) as u64; }
        }
        let key = format!("{app_id}|{title}|{artist}");
        if key != self.cover_key {
            self.cover_key = key;
            self.cover = props.Thumbnail().ok().and_then(|t| {
                let stream = t.OpenReadAsync().ok()?.join().ok()?;
                let size = stream.Size().ok()?;
                if size == 0 || size > MAX_COVER { return None; }
                let reader = DataReader::CreateDataReader(&stream).ok()?;
                reader.LoadAsync(size as u32).ok()?.join().ok()?;
                let mut buf = vec![0u8; size as usize];
                reader.ReadBytes(&mut buf).ok()?;
                Some(buf)
            });
        }
        Some(NowPlaying {
            app_name: app_name(&app_id), app_id, title, artist, album, duration_ms, position_ms: if duration_ms > 0 { position_ms.min(duration_ms) } else { position_ms },
            position_at: Instant::now(), rate, playing, cover: self.cover.clone(),
        })
    }

    /// Default output changed (or first run): move the volume callback there; list outputs.
    fn devices(&mut self, deliver: &impl Fn(Signal)) {
        let Some(e) = &self.devices else { return };
        if let Some((v, cb)) = self.volume.take() { unsafe { let _ = v.UnregisterControlChangeNotify(&cb); } }
        let default = unsafe { e.GetDefaultAudioEndpoint(eRender, eConsole) }.ok();
        let default_id = default.as_ref().and_then(|d| unsafe { d.GetId() }.ok()).map(|p| unsafe { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s });
        if let Some(d) = &default {
            if let Ok(v) = unsafe { d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) } {
                let cb: IAudioEndpointVolumeCallback = VolumeCb(self.tx.clone()).into();
                if unsafe { v.RegisterControlChangeNotify(&cb) }.is_ok() {
                    let level = unsafe { v.GetMasterVolumeLevelScalar() }.unwrap_or(0.0);
                    let muted = unsafe { v.GetMute() }.map(|b| b.as_bool()).unwrap_or(false);
                    deliver(Signal::Volume { level: (level * 100.0).round() as u8, muted, user_change: false });
                    self.volume = Some((v, cb));
                }
            }
        }
        let mut outs = Vec::new();
        if let Ok(list) = unsafe { e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) } {
            for i in 0..unsafe { list.GetCount() }.unwrap_or(0) {
                let Ok(d) = (unsafe { list.Item(i) }) else { continue };
                let Some(id) = (unsafe { d.GetId() }.ok()).map(|p| unsafe { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s }) else { continue };
                let name = unsafe { d.OpenPropertyStore(STGM_READ).and_then(|ps| ps.GetValue(&PKEY_Device_FriendlyName)) }.map(|v| v.to_string()).unwrap_or_else(|_| "Output".into());
                outs.push(Output { default: Some(&id) == default_id.as_ref(), id, name });
            }
        }
        deliver(Signal::Outputs(outs));
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCb(mpsc::Sender<Msg>);

impl IAudioEndpointVolumeCallback_Impl for VolumeCb_Impl {
    fn OnNotify(&self, p: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if let Some(d) = unsafe { p.as_ref() } {
            let _ = self.0.send(Msg::Volume { level: (d.fMasterVolume * 100.0).round() as u8, muted: d.bMuted.as_bool(), ours: d.guidEventContext == OUR_CONTEXT });
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct Notify(mpsc::Sender<Msg>);

impl IMMNotificationClient_Impl for Notify_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> { let _ = self.0.send(Msg::Devices); Ok(()) }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> { Ok(()) }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> { Ok(()) }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> windows::core::Result<()> {
        if flow == eRender && role == eConsole { let _ = self.0.send(Msg::Devices); }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> { Ok(()) }
}
