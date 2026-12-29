//! Clipboard text for the island's text fields.
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

pub fn get() -> String {
    NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString }).map(|s| s.to_string()).unwrap_or_default()
}

pub fn set(s: &str) {
    let p = NSPasteboard::generalPasteboard();
    p.clearContents();
    p.setString_forType(&NSString::from_str(s), unsafe { NSPasteboardTypeString });
}
