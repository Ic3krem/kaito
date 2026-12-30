//! This computer: live stats for the Controls page and game mode, tiles, tools and the power actions. No third parties.
//! Each part has a Windows file and one with the same functions in `mac/`.
#[cfg(windows)]
pub mod bt;
#[cfg_attr(target_os = "macos", path = "mac/power.rs")]
pub mod power;
#[cfg_attr(target_os = "macos", path = "mac/startup.rs")]
pub mod startup;
#[cfg_attr(target_os = "macos", path = "mac/tiles.rs")]
pub mod tiles;
#[cfg_attr(target_os = "macos", path = "mac/tools.rs")]
pub mod tools;
#[cfg_attr(target_os = "macos", path = "mac/stats.rs")]
mod win;
pub use win::{full_screen, shell, Sampler};

/// For messages: "Windows could not open it."
pub const OS: &str = if cfg!(target_os = "macos") { "macOS" } else { "Windows" };

/// One reading. `gpu`/`disk` are None when Windows cannot say (no GPU counters, no system drive).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats { pub cpu: f32, pub gpu: Option<f32>, pub ram: f32, pub ram_used_gb: f32, pub disk: Option<f32>, pub net_mbps: f32 }

/// Busy share between two (idle, total) readings, 0..=100. Kernel time includes idle time.
pub fn cpu_percent(prev: (u64, u64), now: (u64, u64)) -> f32 {
    let (di, dt) = (now.0.saturating_sub(prev.0), now.1.saturating_sub(prev.1));
    if dt == 0 { 0.0 } else { (100.0 * (dt - di.min(dt)) as f32 / dt as f32).clamp(0.0, 100.0) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action { Lock, Sleep, Restart, ShutDown }

impl Action {
    pub fn from_id(id: &str) -> Option<Action> {
        Some(match id { "lock" => Action::Lock, "sleep" => Action::Sleep, "restart" => Action::Restart, "shutdown" => Action::ShutDown, _ => return None })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radio { Wifi, Bluetooth }

#[derive(Clone, Debug, PartialEq)]
pub struct BtDevice { pub name: String, pub connected: bool, pub battery: Option<u8> }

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
    pub bt_devices: Vec<BtDevice>,
}

impl Tiles {
    /// Airplane = every radio this PC has is off (there is no public airplane switch; the tile turns them all off).
    pub fn airplane(&self) -> Option<bool> {
        match (self.wifi, self.bt) { (None, None) => None, (w, b) => Some(!w.unwrap_or(false) && !b.unwrap_or(false)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_share_from_tick_deltas() {
        assert_eq!(cpu_percent((100, 1000), (150, 1100)), 50.0);
        assert_eq!(cpu_percent((100, 1000), (100, 1000)), 0.0, "no time passed");
        assert_eq!(cpu_percent((100, 1000), (300, 1100)), 0.0, "idle never exceeds total");
    }

    #[test]
    fn live_reading_is_in_range() {
        let mut s = Sampler::default();
        s.read();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let r = s.read();
        assert!((0.0..=100.0).contains(&r.cpu) && r.ram > 0.0 && r.ram <= 100.0 && r.ram_used_gb > 0.0);
        assert!(r.disk.is_some_and(|d| d > 0.0 && d <= 100.0));
        assert!(r.net_mbps >= 0.0);
        eprintln!("live: {r:?}");
    }
}
