//! Controls page quick tiles and display brightness, on this PC. `read()` and the setters block (WinRT, WMI, DDC/CI):
//! call them off the UI thread. Each value is None when Windows does not offer it here, so the tile says so.
use windows::core::{BSTR, GUID, HSTRING};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness,
    PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::Media::Audio::{eCapture, eConsole, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE};

/// Windows 11 power mode overlays (Settings → Power → Power mode), in the order the tile cycles.
pub const MODES: [&str; 3] = ["Best power efficiency", "Balanced", "Best performance"];
const MODE_GUIDS: [GUID; 3] = [
    GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a),
    GUID::zeroed(),
    GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238),
];
windows_core::link!("powrprof.dll" "system" fn PowerGetActualOverlayScheme(overlay: *mut GUID) -> u32);
windows_core::link!("powrprof.dll" "system" fn PowerSetActiveOverlayScheme(overlay: GUID) -> u32);

/// One brightness slider: the built-in screen (WMI) or an external monitor that answers DDC/CI.
#[derive(Clone, Debug, PartialEq)]
pub struct Display { pub name: String, pub pct: u8, pub internal: bool }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tiles {
    pub wifi: Option<bool>,
    /// Connected network's profile name ("" when not connected).
    pub wifi_name: String,
    pub bt: Option<bool>,
    pub mic_muted: Option<bool>,
    pub mode: Option<usize>,
    pub displays: Vec<Display>,
    pub bt_devices: Vec<super::bt::BtDevice>,
}

impl Tiles {
    /// Airplane = every radio this PC has is off (there is no public airplane switch; the tile turns them all off).
    pub fn airplane(&self) -> Option<bool> {
        match (self.wifi, self.bt) { (None, None) => None, (w, b) => Some(!w.unwrap_or(false) && !b.unwrap_or(false)) }
    }
}

fn com() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }

pub fn read() -> Tiles {
    com();
    let radios = radios();
    let state = |k: RadioKind| radios.iter().find(|r| r.Kind().ok() == Some(k)).and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
    Tiles {
        wifi: state(RadioKind::WiFi),
        wifi_name: wifi_name().unwrap_or_default(),
        bt: state(RadioKind::Bluetooth),
        mic_muted: mic().and_then(|v| unsafe { v.GetMute() }.ok()).map(|b| b.as_bool()),
        mode: power_mode(),
        displays: displays(),
        bt_devices: super::bt::devices(),
    }
}

fn radios() -> Vec<Radio> {
    Radio::GetRadiosAsync().and_then(|o| o.join()).map(|l| l.into_iter().collect()).unwrap_or_default()
}

/// The connected Wi-Fi network, even when the internet goes over a cable.
fn wifi_name() -> Option<String> {
    use windows::Networking::Connectivity::NetworkConnectivityLevel;
    let ps = NetworkInformation::GetConnectionProfiles().ok()?;
    ps.into_iter().find(|p| p.IsWlanConnectionProfile().unwrap_or(false)
        && p.GetNetworkConnectivityLevel().is_ok_and(|l| l != NetworkConnectivityLevel::None))
        .and_then(|p| p.ProfileName().ok()).map(|n| n.to_string())
}

/// Turn the Wi-Fi or Bluetooth radio on/off (`kind` None = both: the airplane tile).
pub fn set_radio(kind: Option<RadioKind>, on: bool) -> Result<(), String> {
    com();
    let access = Radio::RequestAccessAsync().and_then(|o| o.join()).map_err(|e| e.message())?;
    if access != windows::Devices::Radios::RadioAccessStatus::Allowed { return Err("Windows did not allow Kaito to change radios".into()); }
    let want = if on { RadioState::On } else { RadioState::Off };
    let mut done = false;
    for r in radios().into_iter().filter(|r| kind.is_none_or(|k| r.Kind().ok() == Some(k))) {
        r.SetStateAsync(want).and_then(|o| o.join()).map_err(|e| e.message())?;
        done = true;
    }
    if done { Ok(()) } else { Err("No such radio on this PC".into()) }
}

fn mic() -> Option<IAudioEndpointVolume> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        e.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

pub fn set_mic_muted(m: bool) -> Result<(), String> {
    com();
    let v = mic().ok_or("No microphone")?;
    unsafe { v.SetMute(m, std::ptr::null()) }.map_err(|e| e.message())
}

/// Keeps the PC and screen awake while on. Call on the UI thread: the request lasts as long as the calling thread.
pub fn keep_awake(on: bool) {
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS }); }
}

fn power_mode() -> Option<usize> {
    let mut g = GUID::zeroed();
    if unsafe { PowerGetActualOverlayScheme(&mut g) } != 0 { return None; }
    MODE_GUIDS.iter().position(|m| *m == g)
}

pub fn set_power_mode(i: usize) -> Result<(), String> {
    let g = *MODE_GUIDS.get(i).ok_or("Unknown mode")?;
    // fails when the active power plan is not Balanced (overlays only exist on it)
    match unsafe { PowerSetActiveOverlayScheme(g) } { 0 => Ok(()), _ => Err("Power mode is set by your power plan".into()) }
}

// ---------- brightness ----------
fn wmi() -> Option<IWbemServices> {
    unsafe {
        let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let svc = loc.ConnectServer(&BSTR::from(r"ROOT\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        // WMI answers queries only with impersonation set on the proxy (no process-wide CoInitializeSecurity here)
        windows::Win32::System::Com::CoSetProxyBlanket(&svc, 10 /* RPC_C_AUTHN_WINNT */, 0 /* RPC_C_AUTHZ_NONE */, None,
            windows::Win32::System::Com::RPC_C_AUTHN_LEVEL_CALL, windows::Win32::System::Com::RPC_C_IMP_LEVEL_IMPERSONATE, None,
            windows::Win32::System::Com::EOAC_NONE).ok()?;
        Some(svc)
    }
}

fn wmi_first(svc: &IWbemServices, query: &str) -> Option<IWbemClassObject> {
    unsafe {
        let en = svc.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None).ok()?;
        let mut row = [None];
        let mut n = 0;
        let _ = en.Next(WBEM_INFINITE, &mut row, &mut n);
        row[0].take()
    }
}

fn prop(o: &IWbemClassObject, name: &str) -> Option<VARIANT> {
    let mut v = VARIANT::default();
    unsafe { o.Get(&HSTRING::from(name), 0, &mut v, None, None) }.ok()?;
    Some(v)
}

fn internal_brightness() -> Option<u8> {
    let svc = wmi()?;
    let o = wmi_first(&svc, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE")?;
    u32::try_from(&prop(&o, "CurrentBrightness")?).ok().map(|v| v.min(100) as u8)
}

fn set_internal(pct: u8) -> Result<(), String> {
    let svc = wmi().ok_or("No built-in screen control")?;
    let inst = wmi_first(&svc, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active = TRUE").ok_or("No built-in screen control")?;
    let path = BSTR::try_from(&prop(&inst, "__PATH").ok_or("No path")?).map_err(|e| e.message())?;
    unsafe {
        let mut class = None;
        svc.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), Default::default(), None, Some(&mut class), None).map_err(|e| e.message())?;
        let mut sig = None;
        class.ok_or("No class")?.GetMethod(&HSTRING::from("WmiSetBrightness"), 0, &mut sig, std::ptr::null_mut()).map_err(|e| e.message())?;
        let args = sig.ok_or("No method")?.SpawnInstance(0).map_err(|e| e.message())?;
        args.Put(&HSTRING::from("Timeout"), 0, &VARIANT::from(0u32), 0).map_err(|e| e.message())?;
        args.Put(&HSTRING::from("Brightness"), 0, &VARIANT::from(pct), 0).map_err(|e| e.message())?;
        svc.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &args, None, None).map_err(|e| e.message())
    }
}

/// Physical monitors of every display, each released by `f`'s caller via DestroyPhysicalMonitors.
fn with_physical<R>(mut f: impl FnMut(&PHYSICAL_MONITOR) -> Option<R>) -> Vec<R> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> windows::core::BOOL {
        unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(m); }
        true.into()
    }
    let mut mons: Vec<HMONITOR> = Vec::new();
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut mons as *mut _ as isize)); }
    let mut out = Vec::new();
    for m in mons {
        let mut n = 0u32;
        if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n) }.is_err() || n == 0 { continue; }
        let mut pm = vec![PHYSICAL_MONITOR::default(); n as usize];
        if unsafe { GetPhysicalMonitorsFromHMONITOR(m, &mut pm) }.is_err() { continue; }
        out.extend(pm.iter().filter_map(&mut f));
        unsafe { let _ = DestroyPhysicalMonitors(&pm); }
    }
    out
}

/// External monitors that answer DDC/CI, as (name, percent of their own range).
fn external() -> Vec<(String, u8)> {
    with_physical(|p| {
        let (mut lo, mut cur, mut hi) = (0u32, 0u32, 0u32);
        if unsafe { GetMonitorBrightness(p.hPhysicalMonitor, &mut lo, &mut cur, &mut hi) } == 0 || hi <= lo { return None; }
        let desc = p.szPhysicalMonitorDescription; // packed struct: copy before borrowing
        let name = String::from_utf16_lossy(&desc).trim_end_matches('\0').trim().to_string();
        Some((if name.is_empty() || name.contains("Generic") { "External monitor".into() } else { name }, (100 * (cur - lo) / (hi - lo)) as u8))
    })
}

fn displays() -> Vec<Display> {
    let mut v: Vec<Display> = internal_brightness().map(|p| Display { name: "Laptop screen".into(), pct: p, internal: true }).into_iter().collect();
    v.extend(external().into_iter().map(|(name, pct)| Display { name, pct, internal: false }));
    v
}

/// `index` into `displays()` order: the built-in screen first, then external monitors.
pub fn set_brightness(index: usize, pct: u8) -> Result<(), String> {
    com();
    let pct = pct.min(100);
    let has_internal = internal_brightness().is_some();
    if has_internal && index == 0 { return set_internal(pct); }
    let want = index - usize::from(has_internal);
    let mut i = 0;
    let done = with_physical(|p| {
        let (mut lo, mut cur, mut hi) = (0u32, 0u32, 0u32);
        if unsafe { GetMonitorBrightness(p.hPhysicalMonitor, &mut lo, &mut cur, &mut hi) } == 0 || hi <= lo { return None; }
        let me = i == want;
        i += 1;
        (me).then(|| unsafe { SetMonitorBrightness(p.hPhysicalMonitor, lo + (hi - lo) * pct as u32 / 100) } != 0)
    });
    match done.first() { Some(true) => Ok(()), Some(false) => Err("The monitor refused the change".into()), None => Err("Monitor not found".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn airplane_is_all_radios_off() {
        let t = |w, b| Tiles { wifi: w, bt: b, ..Default::default() };
        assert_eq!(t(Some(false), Some(false)).airplane(), Some(true));
        assert_eq!(t(Some(true), Some(false)).airplane(), Some(false));
        assert_eq!(t(None, Some(false)).airplane(), Some(true), "a PC without Wi-Fi");
        assert_eq!(t(None, None).airplane(), None);
    }

    #[test]
    #[ignore] // live read of this PC
    fn live_read() { eprintln!("{:?}", read()); }
}
