//! Monitor, work area, DPI and "Animation effects" for the island's monitor (primary for now).
use crate::notch::Screen;
use windows::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS},
    },
};

/// The stage in DIP plus where it sits in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display { pub screen: Screen, pub origin: (i32, i32), pub scale: f32 }

pub fn primary() -> Display {
    unsafe {
        let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let scale = dx as f32 / 96.0;
        let RECT { left, top, right, bottom } = mi.rcMonitor;
        // ponytail: only a bottom taskbar is kept clear; top/left/right taskbars overlap the island. Upgrade when the edge reserve learns the work area per edge.
        let taskbar = (bottom - mi.rcWork.bottom).max(0) as f32 / scale;
        Display { screen: Screen { w: (right - left) as f32 / scale, h: (bottom - top) as f32 / scale, taskbar }, origin: (left, top), scale }
    }
}

/// Windows "Animation effects" off = the artifact's prefers-reduced-motion.
pub fn reduced_motion() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    !on.as_bool()
}
