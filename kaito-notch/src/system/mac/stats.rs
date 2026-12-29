//! macOS: full-screen detection, opening things, and the live stats sampler.
use super::{cpu_percent, Stats};
use objc2::rc::Retained;
use objc2_core_graphics::{kCGNullWindowID, CGWindowListCopyWindowInfo, CGWindowListOption};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use std::{ffi::CStr, time::Instant};

/// Another app's window covers the whole screen. Reads window sizes only, which needs no permission.
pub fn full_screen() -> bool {
    let d = crate::host::display();
    let (w, h) = (d.screen.w as f64, d.screen.h as f64);
    let how = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(how, kCGNullWindowID) else { return false };
    // CFArray and CFDictionary are NSArray and NSDictionary
    let list: &NSArray<NSDictionary<NSString>> = unsafe { &*(&*list as *const _ as *const _) };
    let me = std::process::id() as f64;
    list.iter().any(|i| {
        let n = |d: &NSDictionary<NSString>, k: &str| d.objectForKey(&NSString::from_str(k)).and_then(|v| v.downcast::<NSNumber>().ok()).map(|v| v.doubleValue());
        if n(&i, "kCGWindowLayer") != Some(0.0) || n(&i, "kCGWindowOwnerPID") == Some(me) { return false; }
        let Some(b) = i.objectForKey(&NSString::from_str("kCGWindowBounds")).and_then(|b| b.downcast::<NSDictionary>().ok()) else { return false };
        let b: Retained<NSDictionary<NSString>> = unsafe { Retained::cast_unchecked(b) };
        // on a camera Mac a full-screen window may start under the camera strip (at most 40 pt)
        n(&b, "Width") == Some(w) && n(&b, "Height").is_some_and(|x| x >= h - 40.0) && n(&b, "Y").is_some_and(|y| y + n(&b, "Height").unwrap_or(0.0) >= h)
    })
}

/// Opens a file, folder, app or link with its default app. False when macOS could not.
pub fn shell(target: &std::ffi::OsStr) -> bool {
    std::process::Command::new("/usr/bin/open").arg(target).status().is_ok_and(|s| s.success())
}

/// Rates need two readings; keep one Sampler for as long as stats are shown.
#[derive(Default)]
pub struct Sampler { cpu: Option<(u64, u64)>, net: Option<(u64, Instant)> }

/// (idle, total) ticks since start.
fn ticks() -> Option<(u64, u64)> {
    #[allow(deprecated)] // the libc crate points at another crate for the same call
    unsafe {
        let mut t = [0u32; libc::CPU_STATE_MAX as usize];
        let mut n = t.len() as u32;
        if libc::host_statistics64(libc::mach_host_self(), libc::HOST_CPU_LOAD_INFO, t.as_mut_ptr().cast(), &mut n) != 0 { return None; }
        Some((t[libc::CPU_STATE_IDLE as usize] as u64, t.iter().map(|x| *x as u64).sum()))
    }
}

/// (used, total) memory in bytes, as Activity Monitor counts "used": app, wired and compressed.
fn memory() -> Option<(u64, u64)> {
    #[allow(deprecated)]
    unsafe {
        let (mut total, mut len) = (0u64, 8usize);
        if libc::sysctlbyname(c"hw.memsize".as_ptr(), (&raw mut total).cast(), &mut len, std::ptr::null_mut(), 0) != 0 { return None; }
        let mut v: libc::vm_statistics64 = std::mem::zeroed();
        let mut n = libc::HOST_VM_INFO64_COUNT;
        if libc::host_statistics64(libc::mach_host_self(), libc::HOST_VM_INFO64, (&raw mut v).cast(), &mut n) != 0 { return None; }
        let pages = (v.internal_page_count as u64).saturating_sub(v.purgeable_count as u64) + v.wire_count as u64 + v.compressor_page_count as u64;
        Some((pages * libc::sysconf(libc::_SC_PAGESIZE) as u64, total))
    }
}

/// Used share of the startup disk.
fn disk() -> Option<f32> {
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c"/".as_ptr(), &mut s) } != 0 || s.f_blocks == 0 { return None; }
    Some(100.0 * (s.f_blocks - s.f_bavail.min(s.f_blocks)) as f32 / s.f_blocks as f32)
}

/// Bytes in and out over the real network ports (en*: Wi-Fi and cable).
fn net_bytes() -> Option<u64> {
    unsafe {
        let mut all: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut all) != 0 { return None; }
        let (mut sum, mut p) = (0u64, all);
        while let Some(i) = p.as_ref() {
            if !i.ifa_addr.is_null() && (*i.ifa_addr).sa_family as i32 == libc::AF_LINK && !i.ifa_data.is_null() && CStr::from_ptr(i.ifa_name).to_bytes().starts_with(b"en") {
                let d = &*(i.ifa_data as *const libc::if_data);
                sum += d.ifi_ibytes as u64 + d.ifi_obytes as u64;
            }
            p = i.ifa_next;
        }
        libc::freeifaddrs(all);
        Some(sum)
    }
}

impl Sampler {
    /// Everything since the last call. `gpu` stays None: the Mac has no public reading for it.
    pub fn read(&mut self) -> Stats {
        let mut s = Stats { disk: disk(), ..Default::default() };
        if let Some(t) = ticks() {
            if let Some(p) = self.cpu { s.cpu = cpu_percent(p, t); }
            self.cpu = Some(t);
        }
        if let Some((used, total)) = memory() {
            s.ram = 100.0 * used as f32 / total as f32;
            s.ram_used_gb = used as f32 / 1_073_741_824.0;
        }
        if let Some(b) = net_bytes() {
            let t = Instant::now();
            if let Some((pb, pt)) = self.net {
                let secs = (t - pt).as_secs_f32();
                // the counters are 32 bits per port: a wrap reads as 0 once
                if secs > 0.0 { s.net_mbps = b.saturating_sub(pb) as f32 / secs / 1_000_000.0; }
            }
            self.net = Some((b, t));
        }
        s
    }
}
