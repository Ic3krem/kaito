//! This PC: live stats for the Controls page and game mode, and the power actions. Windows only, no third parties.
pub mod bt;
pub mod power;
pub mod tools;
pub mod startup;
pub mod tiles;

use windows::core::w;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
    PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

/// A full-screen app has the screen: exclusive-mode D3D (games) or "busy" (borderless games, videos, slideshows).
pub fn full_screen() -> bool {
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN};
    matches!(unsafe { SHQueryUserNotificationState() }, Ok(s) if s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// One reading. `gpu`/`disk` are None when Windows cannot say (no GPU counters, no system drive).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats { pub cpu: f32, pub gpu: Option<f32>, pub ram: f32, pub ram_used_gb: f32, pub disk: Option<f32>, pub net_mbps: f32 }

/// Rates need two readings: keep one Sampler and call `read()` about once a second. The first read reports 0 for rates.
pub struct Sampler {
    cpu: Option<(u64, u64)>, // (idle, total) 100-ns ticks
    net: Option<(u64, std::time::Instant)>,
    gpu: Option<(PDH_HQUERY, PDH_HCOUNTER)>,
}

impl Default for Sampler {
    fn default() -> Self { Sampler { cpu: None, net: None, gpu: gpu_query() } }
}

impl Drop for Sampler {
    fn drop(&mut self) { if let Some((q, _)) = self.gpu.take() { unsafe { PdhCloseQuery(q); } } }
}

fn ticks(f: FILETIME) -> u64 { (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64 }

/// Busy share between two (idle, total) readings, 0..=100. Kernel time includes idle time.
pub fn cpu_percent(prev: (u64, u64), now: (u64, u64)) -> f32 {
    let (di, dt) = (now.0.saturating_sub(prev.0), now.1.saturating_sub(prev.1));
    if dt == 0 { 0.0 } else { (100.0 * (dt - di.min(dt)) as f32 / dt as f32).clamp(0.0, 100.0) }
}

fn gpu_query() -> Option<(PDH_HQUERY, PDH_HCOUNTER)> {
    let mut q = PDH_HQUERY::default();
    let mut c = PDH_HCOUNTER::default();
    unsafe {
        if windows::Win32::System::Performance::PdhOpenQueryW(None, 0, &mut q) != 0 { return None; }
        // every 3D engine of every process; their sum is the GPU's 3D load (Task Manager's "3D" graph)
        if PdhAddEnglishCounterW(q, w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage"), 0, &mut c) != 0 { PdhCloseQuery(q); return None; }
        PdhCollectQueryData(q);
    }
    Some((q, c))
}

fn gpu_read(q: PDH_HQUERY, c: PDH_HCOUNTER) -> Option<f32> {
    unsafe {
        if PdhCollectQueryData(q) != 0 { return None; }
        let (mut size, mut n) = (0u32, 0u32);
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, None) != PDH_MORE_DATA { return None; }
        let mut buf = vec![0u8; size as usize];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut size, &mut n, Some(items)) != 0 { return None; }
        let sum: f64 = (0..n as usize).map(|i| (*items.add(i)).FmtValue.Anonymous.doubleValue).filter(|v| v.is_finite()).sum();
        Some(sum.clamp(0.0, 100.0) as f32)
    }
}

/// Bytes in + out over interfaces that are up, real hardware and not loopback.
fn net_bytes() -> Option<u64> {
    unsafe {
        let mut t: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_err() || t.is_null() { return None; }
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        let sum = rows.iter()
            .filter(|r| r.OperStatus == IfOperStatusUp && r.Type != 24 && r.InterfaceAndOperStatusFlags._bitfield & 1 == 1)
            .map(|r| r.InOctets + r.OutOctets).sum();
        FreeMibTable(t as *const _);
        Some(sum)
    }
}

impl Sampler {
    pub fn read(&mut self) -> Stats {
        let mut s = Stats::default();
        let (mut idle, mut kern, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kern), Some(&mut user)) }.is_ok() {
            let now = (ticks(idle), ticks(kern) + ticks(user));
            if let Some(p) = self.cpu { s.cpu = cpu_percent(p, now); }
            self.cpu = Some(now);
        }
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
            s.ram = m.dwMemoryLoad as f32;
            s.ram_used_gb = (m.ullTotalPhys - m.ullAvailPhys) as f32 / (1u64 << 30) as f32;
        }
        let (mut free, mut total) = (0u64, 0u64);
        let drive: Vec<u16> = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).encode_utf16().chain([b'\\' as u16, 0]).collect();
        if unsafe { GetDiskFreeSpaceExW(windows::core::PCWSTR(drive.as_ptr()), None, Some(&mut total), Some(&mut free)) }.is_ok() && total > 0 {
            s.disk = Some(100.0 * (total - free) as f32 / total as f32);
        }
        if let Some(b) = net_bytes() {
            let t = std::time::Instant::now();
            if let Some((pb, pt)) = self.net {
                let secs = t.duration_since(pt).as_secs_f32();
                if secs > 0.0 { s.net_mbps = b.saturating_sub(pb) as f32 / secs / 1_000_000.0; }
            }
            self.net = Some((b, t));
        }
        s.gpu = self.gpu.and_then(|(q, c)| gpu_read(q, c));
        s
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
