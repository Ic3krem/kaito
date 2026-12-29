//! The chat window: an ordinary window with the Mac's own web view, made on open and gone on close. The page's files are
//! served under `kaito-chat://app`, an address only this window knows.
use super::{folder, url, ORIGIN};
use crate::core_client::CoreInfo;
use block2::DynBlock;
use dispatch2::DispatchQueue;
use objc2::{define_class, msg_send, rc::Retained, runtime::ProtocolObject, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::{NSData, NSError, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURLRequest, NSURLResponse, NSURL};
use objc2_web_kit::*;
use std::{cell::RefCell, path::PathBuf};

/// The web view keeps only weak links to `Page`, so it is held here.
struct Chat { window: Retained<Window>, web: Retained<WKWebView>, _page: Retained<Page> }

thread_local! { static CHAT: RefCell<Option<Chat>> = const { RefCell::new(None) }; }

pub fn is_open() -> bool { CHAT.with(|c| c.borrow().is_some()) }

/// Opens the window, or brings it forward when it is already open. `ask` is sent as a message; `chat` is shown.
pub fn open(core: &CoreInfo, ask: &str, chat: Option<&str>) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    if let Some((window, web)) = CHAT.with(|c| c.borrow().as_ref().map(|c| (c.window.clone(), c.web.clone()))) {
        front(mtm, &window);
        // chat.js: text to send, {chat} to show
        let tell = |v: serde_json::Value| unsafe { web.evaluateJavaScript_completionHandler(&NSString::from_str(&format!("window.kaitoMessage?.({v})")), None) };
        if let Some(c) = chat { tell(serde_json::json!({ "chat": c })); }
        if !ask.trim().is_empty() { tell(ask.into()); }
        return Ok(());
    }
    let dir = folder().ok_or("chat files missing")?;
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(980.0, 760.0));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;
    let window: Retained<Window> = unsafe { msg_send![super(Window::alloc(mtm).set_ivars(())), initWithContentRect: frame, styleMask: style, backing: NSBackingStoreType::Buffered, defer: false] };
    let page: Retained<Page> = unsafe { msg_send![super(Page::alloc(mtm).set_ivars(dir)), init] };
    unsafe {
        window.setReleasedWhenClosed(false);
        window.setTitle(&NSString::from_str("Kaito chat"));
        window.setContentMinSize(NSSize::new(420.0, 360.0));
        let config = WKWebViewConfiguration::new(mtm);
        config.setURLSchemeHandler_forURLScheme(Some(ProtocolObject::from_ref(&*page)), &NSString::from_str("kaito-chat"));
        let web = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &config);
        web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*page)));
        web.setUIDelegate(Some(ProtocolObject::from_ref(&*page)));
        window.setContentView(Some(&web));
        window.center();
        let address = NSURL::URLWithString(&NSString::from_str(&url(core, ask, chat))).ok_or("bad address")?;
        web.loadRequest(&NSURLRequest::requestWithURL(&address));
        front(mtm, &window);
        CHAT.with(|c| *c.borrow_mut() = Some(Chat { window, web, _page: page }));
    }
    Ok(())
}

/// Kaito has no Dock icon, so it must ask to become the app in front for this window to get the keyboard.
fn front(mtm: MainThreadMarker, w: &Window) {
    #[allow(deprecated)] // the new call only asks nicely, and only exists since macOS 14
    NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
    w.makeKeyAndOrderFront(None);
}

/// Runs that are going on in kaito-agents keep going (the notch shows them).
pub fn close() {
    let c = CHAT.with(|c| c.borrow_mut().take());
    if let Some(c) = c { c.window.close(); }
}

define_class!(
    #[unsafe(super(NSWindow))]
    #[thread_kind = MainThreadOnly]
    #[name = "KaitoChatWindow"]
    struct Window;

    impl Window {
        /// Also the red button. The web view goes a moment later: it may be in the middle of a call.
        #[unsafe(method(close))]
        fn close_(&self) {
            let _: () = unsafe { msg_send![super(self), close] };
            DispatchQueue::main().exec_async(|| { let gone = CHAT.with(|c| c.borrow_mut().take()); drop(gone); });
        }

        /// Without a menu bar of its own, Kaito must hand out the usual shortcuts itself.
        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, e: &NSEvent) -> bool {
            // (the macro does not convert an early `return`)
            let done: bool = unsafe { msg_send![super(self), performKeyEquivalent: e] };
            done || self.shortcut(e)
        }
    }

    unsafe impl NSObjectProtocol for Window {}
);

impl Window {
    fn shortcut(&self, e: &NSEvent) -> bool {
        let mods = e.modifierFlags() & NSEventModifierFlags::DeviceIndependentFlagsMask;
        let (cmd, shift) = (mods.contains(NSEventModifierFlags::Command), mods.contains(NSEventModifierFlags::Shift));
        if !cmd || mods.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Option) { return false; }
        let act = match (e.charactersIgnoringModifiers().map(|c| c.to_string().to_lowercase()).as_deref(), shift) {
            (Some("c"), false) => sel!(copy:),
            (Some("v"), false) => sel!(paste:),
            (Some("x"), false) => sel!(cut:),
            (Some("a"), false) => sel!(selectAll:),
            (Some("z"), false) => sel!(undo:),
            (Some("z"), true) => sel!(redo:),
            (Some("w"), false) => sel!(performClose:),
            (Some("m"), false) => sel!(performMiniaturize:),
            _ => return false,
        };
        unsafe { NSApplication::sharedApplication(self.mtm()).sendAction_to_from(act, None, Some(self)) }
    }
}

/// A file of the page by its address, with its type. Plain names only, so nothing outside the folder can be read.
fn file(dir: &std::path::Path, address: &str) -> Option<(Vec<u8>, &'static str)> {
    let name = address.strip_prefix(ORIGIN)?.strip_prefix('/')?.split(['#', '?']).next()?;
    if name.starts_with('.') || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) { return None; }
    let kind = match name.rsplit('.').next()? { "html" => "text/html", "css" => "text/css", "js" | "mjs" => "text/javascript", "svg" => "image/svg+xml", "png" => "image/png", _ => return None };
    Some((std::fs::read(dir.join(name)).ok()?, kind))
}

define_class!(
    /// Serves the page's files and keeps the window on them.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KaitoChatPage"]
    #[ivars = PathBuf]
    struct Page;

    unsafe impl NSObjectProtocol for Page {}

    unsafe impl WKURLSchemeHandler for Page {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            unsafe {
                let at = task.request().URL();
                let found = at.as_ref().and_then(|u| u.absoluteString()).and_then(|u| file(self.ivars(), &u.to_string()));
                let (Some(at), Some((bytes, kind))) = (at, found) else {
                    // -1100: file does not exist
                    return task.didFailWithError(&NSError::errorWithDomain_code_userInfo(&NSString::from_str("NSURLErrorDomain"), -1100, None));
                };
                task.didReceiveResponse(&NSURLResponse::initWithURL_MIMEType_expectedContentLength_textEncodingName(
                    objc2::AnyThread::alloc(), &at, Some(&NSString::from_str(kind)), bytes.len() as isize, Some(&NSString::from_str("utf-8"))));
                task.didReceiveData(&NSData::with_bytes(&bytes));
                task.didFinish();
            }
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _: &WKWebView, _: &ProtocolObject<dyn WKURLSchemeTask>) {} // a file is sent in one go
    }

    unsafe impl WKNavigationDelegate for Page {
        /// The page never leaves its own address.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(&self, _: &WKWebView, action: &WKNavigationAction, answer: &DynBlock<dyn Fn(WKNavigationActionPolicy)>) {
            let ours = address(action).is_some_and(|u| u.starts_with(&format!("{ORIGIN}/")));
            // a link that wants a new window has no target frame: `new_window` gets it next
            let new = unsafe { action.targetFrame() }.is_none();
            answer.call((if ours || new { WKNavigationActionPolicy::Allow } else { WKNavigationActionPolicy::Cancel },));
        }
    }

    unsafe impl WKUIDelegate for Page {
        /// Links (https only, from render.mjs) open in the default browser.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(&self, _: &WKWebView, _: &WKWebViewConfiguration, action: &WKNavigationAction, _: &WKWindowFeatures) -> Option<Retained<WKWebView>> {
            if let Some(u) = address(action).filter(|u| u.starts_with("https://")) { crate::system::shell(u.as_ref()); }
            None
        }
    }
);

fn address(a: &WKNavigationAction) -> Option<String> { unsafe { a.request() }.URL().and_then(|u| u.absoluteString()).map(|s| s.to_string()) }

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_pages_own_files() {
        let dir = super::folder().unwrap();
        assert!(super::file(&dir, "kaito-chat://app/index.html#port=1&token=x").is_some_and(|(b, k)| !b.is_empty() && k == "text/html"));
        assert_eq!(super::file(&dir, "kaito-chat://app/chat.js").unwrap().1, "text/javascript");
        for bad in ["kaito-chat://app/../README.md", "kaito-chat://app/%2e%2e/README.md", "kaito-chat://app/fixtures/x.html", "kaito-chat://app/", "kaito-chat://app/.html", "https://app/index.html", "kaito-chat://app.evil/index.html"] {
            assert!(super::file(&dir, bad).is_none(), "{bad}");
        }
    }
}
