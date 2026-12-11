//! Battery from GetSystemPowerStatus. Read on demand: the island window gets WM_POWERBROADCAST
//! (PBT_APMPOWERSTATUSCHANGE) on AC changes and battery steps, so nothing polls.
use super::Power;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

pub fn read() -> Option<Power> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    from_status(s.ACLineStatus, s.BatteryFlag, s.BatteryLifePercent)
}

/// None = no system battery (desktop) or unknown status.
pub fn from_status(ac_line: u8, flag: u8, percent: u8) -> Option<Power> {
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;
    const CHARGING: u8 = 8;
    if flag == UNKNOWN || flag & NO_BATTERY != 0 || percent > 100 { return None; }
    Some(Power { percent, charging: flag & CHARGING != 0, on_ac: ac_line == 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses() {
        assert_eq!(from_status(0, 0, 64), Some(Power { percent: 64, charging: false, on_ac: false }));
        assert_eq!(from_status(1, 8, 80), Some(Power { percent: 80, charging: true, on_ac: true }));
        assert_eq!(from_status(1, 128, 255), None, "desktop");
        assert_eq!(from_status(255, 255, 255), None, "unknown");
    }
}
