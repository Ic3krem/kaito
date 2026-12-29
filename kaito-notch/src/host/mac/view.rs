//! The panel's view: mouse, keys, text input (accents, emoji, input methods) and dropped files.
use super::{free, point, App, HELD};
use crate::host::{Mods, Press};
use objc2::{define_class, msg_send, rc::Retained, runtime::{AnyObject, ProtocolObject, Sel}, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSObjectProtocol, NSPoint, NSRange, NSRangePointer, NSRect, NSSize, NSString, NSURL};
use std::{cell::RefCell, path::PathBuf};

#[derive(Default)]
pub struct Ivars {
    /// Text an input method is still composing. ponytail: not drawn in the field, only in the system's own window.
    marked: RefCell<String>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "KaitoStage"]
    #[ivars = Ivars]
    pub struct Stage;

    impl Stage {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool { true }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool { true }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, e: &NSEvent) {
            if e.modifierFlags().contains(NSEventModifierFlags::Control) { return self.right(); }
            HELD.with(|h| h.set(true));
            free(|a| if e.clickCount() == 2 { a.double_click() } else { a.mouse_down() });
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &NSEvent) {
            if HELD.with(|h| h.replace(false)) { free(App::mouse_up); }
            point();
        }

        #[unsafe(method(rightMouseUp:))]
        fn right_up(&self, _: &NSEvent) { self.right(); }

        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, _: &NSEvent) { point(); }

        #[unsafe(method(mouseMoved:))]
        fn moved(&self, _: &NSEvent) { point(); }

        #[unsafe(method(mouseExited:))]
        fn exited(&self, _: &NSEvent) { point(); }

        #[unsafe(method(scrollWheel:))]
        fn scroll(&self, e: &NSEvent) {
            // a trackpad reports points; a wheel reports lines
            let dy = e.scrollingDeltaY() as f32 * if e.hasPreciseScrollingDeltas() { 1.0 } else { 17.0 };
            if dy != 0.0 { free(|a| a.wheel(dy)); }
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            // while an input method is composing, every key is its own
            if self.ivars().marked.borrow().is_empty() {
                if let Some((p, m)) = press(e) { free(|a| a.key_down(p, m)); return; }
            }
            self.interpretKeyEvents(&NSArray::from_slice(&[e]));
        }

        /// Command shortcuts arrive here, before any menu sees them.
        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, e: &NSEvent) -> bool {
            press(e).filter(|(_, m)| m.cmd)
                .and_then(|(p, m)| free(|a| { let typing = a.island.focus.is_some(); if typing { a.key_down(p, m); } typing }))
                .unwrap_or(false)
        }

        #[unsafe(method(draggingEntered:))]
        fn drag_entered(&self, d: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            op(!files(d).is_empty() && free(App::drag_enter).unwrap_or(false))
        }

        #[unsafe(method(draggingUpdated:))]
        fn drag_updated(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            op(free(|a| { let (x, y) = a.cursor(); a.drag_over(x, y) }).unwrap_or(false))
        }

        #[unsafe(method(draggingExited:))]
        fn drag_exited(&self, _: Option<&ProtocolObject<dyn NSDraggingInfo>>) { free(App::drag_leave); }

        #[unsafe(method(performDragOperation:))]
        fn drop(&self, d: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let f = files(d);
            free(|a| { let (x, y) = a.cursor(); a.drop_files(x, y, f) }).unwrap_or(false)
        }
    }

    unsafe impl NSObjectProtocol for Stage {}

    unsafe impl NSTextInputClient for Stage {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, s: &AnyObject, _: NSRange) {
            self.ivars().marked.borrow_mut().clear();
            let s: String = text(s).chars().filter(|c| !c.is_control()).collect();
            if !s.is_empty() { free(|a| a.text(&s)); }
        }

        /// Keys that are not text (handled in keyDown): swallowed, or the Mac would beep.
        #[unsafe(method(doCommandBySelector:))]
        fn command(&self, _: Sel) {}

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked(&self, s: &AnyObject, _: NSRange, _: NSRange) { *self.ivars().marked.borrow_mut() = text(s); }

        #[unsafe(method(unmarkText))]
        fn unmark(&self) { self.ivars().marked.borrow_mut().clear(); }

        #[unsafe(method(selectedRange))]
        fn selected(&self) -> NSRange { NSRange::new(0, 0) }

        #[unsafe(method(markedRange))]
        fn marked(&self) -> NSRange {
            match self.ivars().marked.borrow().encode_utf16().count() { 0 => NSRange::new(NSNotFound as usize, 0), n => NSRange::new(0, n) }
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked(&self) -> bool { !self.ivars().marked.borrow().is_empty() }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn substring(&self, _: NSRange, _: NSRangePointer) -> Option<Retained<NSAttributedString>> { None }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> { NSArray::new() }

        /// Where the input method puts its window: at the pointer's height is wrong, under the island is right.
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect(&self, _: NSRange, _: NSRangePointer) -> NSRect {
            let g = free(|a| a.notch.island_geo());
            let f = self.window().map(|w| w.frame()).unwrap_or_default();
            let (x, y) = g.map_or((0.0, 0.0), |g| (g.x + 16.0, g.y + g.h));
            NSRect::new(NSPoint::new(f.origin.x + x as f64, f.origin.y + f.size.height - y as f64), NSSize::new(1.0, 20.0))
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn char_index(&self, _: NSPoint) -> usize { 0 }
    }
);

impl Stage {
    pub fn new(mtm: MainThreadMarker, size: NSSize) -> Retained<Self> {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), size);
        let v: Retained<Self> = unsafe { msg_send![super(Self::alloc(mtm).set_ivars(Ivars::default())), initWithFrame: frame] };
        let how = NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
        let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), frame, how, Some(&v), None) };
        v.addTrackingArea(&area);
        v.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        v
    }

    fn right(&self) { free(App::right_click); }
}

fn op(ok: bool) -> NSDragOperation { if ok { NSDragOperation::Copy } else { NSDragOperation::None } }

/// NSString or NSAttributedString, as the input system sends either.
fn text(s: &AnyObject) -> String {
    if let Some(s) = s.downcast_ref::<NSString>() { return s.to_string(); }
    s.downcast_ref::<NSAttributedString>().map(|s| s.string().to_string()).unwrap_or_default()
}

/// Paths in the drag (empty when it carries no files). The files themselves are never opened, copied or moved.
fn files(d: &ProtocolObject<dyn NSDraggingInfo>) -> Vec<PathBuf> {
    let Some(items) = d.draggingPasteboard().pasteboardItems() else { return Vec::new() };
    items.iter().filter_map(|i| {
        let u = NSURL::URLWithString(&*i.stringForType(unsafe { NSPasteboardTypeFileURL })?)?;
        // Finder may send file:///.file/id=…
        Some(PathBuf::from(u.filePathURL()?.path()?.to_string()))
    }).collect()
}

/// A key that is not text, or a Command shortcut.
fn press(e: &NSEvent) -> Option<(Press, Mods)> {
    let f = e.modifierFlags();
    let m = Mods { cmd: f.contains(NSEventModifierFlags::Command), shift: f.contains(NSEventModifierFlags::Shift), word: f.contains(NSEventModifierFlags::Option) };
    let p = match e.keyCode() {
        53 => Press::Esc, 36 | 76 => Press::Enter, 51 => Press::Back, 117 => Press::Delete,
        // Command+arrow is the Mac's Home and End
        123 if m.cmd => Press::Home, 124 if m.cmd => Press::End,
        123 => Press::Left, 124 => Press::Right, 125 => Press::Down, 126 => Press::Up,
        116 => Press::PageUp, 121 => Press::PageDown, 115 => Press::Home, 119 => Press::End, 109 => Press::F10,
        _ if m.cmd => Press::Letter(e.charactersIgnoringModifiers()?.to_string().chars().next()?.to_ascii_uppercase()),
        _ => return None,
    };
    Some((p, m))
}
