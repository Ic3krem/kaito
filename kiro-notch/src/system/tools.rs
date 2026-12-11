//! Capture tools: Windows' own Snipping Tool for screenshots and clips, and a one-pixel colour picker.
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC, CLR_INVALID};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SW_SHOWNORMAL};

/// Snipping Tool protocol (learn.microsoft.com "Launch Snipping Tool"): rectangle snip, and recording only.
pub const SCREENSHOT: &str = "ms-screenclip://capture/image?rectangle&enabledModes=SnippingAllModes";
pub const RECORD: &str = "ms-screenclip://capture/video?enabledModes=RecordAllModes";
pub const BT_SETTINGS: &str = "ms-settings:bluetooth";

/// Fixed URIs above only; never user text.
pub fn open(uri: &str) -> Result<(), String> {
    let u: Vec<u16> = uri.encode_utf16().chain([0]).collect();
    let r = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(u.as_ptr()), None, None, SW_SHOWNORMAL) };
    // ShellExecute's HINSTANCE > 32 = success
    if r.0 as isize > 32 { Ok(()) } else { Err("Windows could not open the Snipping Tool".into()) }
}

/// "#RRGGBB" of the screen pixel under the mouse.
pub fn colour_under_cursor() -> Option<String> {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p).ok()?;
        let dc = GetDC(None);
        let c = GetPixel(dc, p.x, p.y);
        ReleaseDC(None, dc);
        if c.0 == CLR_INVALID { return None; }
        Some(hex(c.0))
    }
}

/// COLORREF is 0x00BBGGRR.
pub fn hex(colorref: u32) -> String { format!("#{:02X}{:02X}{:02X}", colorref & 0xff, colorref >> 8 & 0xff, colorref >> 16 & 0xff) }

#[cfg(test)]
mod tests {
    #[test]
    fn colorref_is_bgr() { assert_eq!(super::hex(0x00_33_22_11), "#112233"); }
}
