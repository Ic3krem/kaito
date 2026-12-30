//! The chat page in WebView2 (~120 MB of browser processes, only once the page was opened). It is served from a virtual host.
use super::{folder, url, Area};
use std::{cell::RefCell, path::PathBuf};

use webview2_com::{
    CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Controller, ICoreWebView2_3, COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
    },
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::{
    core::{w, Interface, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{Foundation::{HWND, RECT}, UI::{Input::KeyboardAndMouse::SetFocus, Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}},
};

use crate::core_client::CoreInfo;

/// The host of `super::ORIGIN`.
const HOST: &str = "kaito-chat.example";

struct Chat { hwnd: HWND, area: Area, controller: Option<ICoreWebView2Controller> }

thread_local! { static CHAT: RefCell<Option<Chat>> = const { RefCell::new(None) }; }

/// Shows the page over `area` of the window. `ask` is sent as a message; `chat` is shown.
pub fn open(parent: &slint::Window, area: Area, core: &CoreInfo, ask: &str, chat: Option<&str>) -> Result<(), String> {
    place(area);
    if let Some(ctl) = CHAT.with(|c| c.borrow().as_ref().map(|c| c.controller.clone())) {
        // None: it is still starting, with what it was opened for
        if let Some(ctl) = ctl { unsafe {
            let _ = ctl.SetIsVisible(true);
            let _ = ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            // chat.js listens for these: text to send, {chat} to show
            if let Ok(wv) = ctl.CoreWebView2() {
                if let Some(c) = chat { let _ = wv.PostWebMessageAsJson(&HSTRING::from(serde_json::json!({ "chat": c }).to_string())); }
                if !ask.trim().is_empty() { let _ = wv.PostWebMessageAsString(&HSTRING::from(ask)); }
            }
        } }
        return Ok(());
    }
    let hwnd = match parent.window_handle().window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as *mut _), _ => return Err("No window to show it in.".into()) };
    let dir = folder().ok_or("chat files missing")?;
    CHAT.with(|c| *c.borrow_mut() = Some(Chat { hwnd, area, controller: None }));
    let url = url(core, ask, chat);
    let data = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Kaito").join("WebView2");
    let started = unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(data.as_os_str()),
            None,
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |hr, env| {
                let env = match (hr, env) { (Ok(()), Some(e)) => e, _ => { fail(); return Ok(()); } };
                env.CreateCoreWebView2Controller(hwnd, &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |hr, ctl| {
                    match (hr, ctl) {
                        (Ok(()), Some(ctl)) => { if let Err(e) = setup(hwnd, &ctl, &dir, &url) { eprintln!("chat: {e}"); fail(); } }
                        _ => fail(),
                    }
                    Ok(())
                })))
            })),
        )
    };
    if let Err(e) = started { close(); return Err(format!("WebView2 runtime not available: {e}")); }
    Ok(())
}

fn setup(hwnd: HWND, ctl: &ICoreWebView2Controller, dir: &std::path::Path, url: &str) -> windows::core::Result<()> {
    // the page may have been closed while WebView2 was starting
    if !CHAT.with(|c| c.borrow().as_ref().is_some_and(|c| c.hwnd == hwnd)) { unsafe { ctl.Close()? }; return Ok(()); }
    unsafe {
        let wv = ctl.CoreWebView2()?;
        let s = wv.Settings()?;
        s.SetAreDevToolsEnabled(cfg!(debug_assertions))?;
        s.SetIsStatusBarEnabled(false)?;
        s.SetIsZoomControlEnabled(true)?;
        wv.cast::<ICoreWebView2_3>()?.SetVirtualHostNameToFolderMapping(&HSTRING::from(HOST), &HSTRING::from(dir.as_os_str()), COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY)?;
        let mut tok = 0;
        // the page never leaves the chat host; links (https only, from render.mjs) open in the default browser
        wv.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                let mut u = PWSTR::null();
                args.Uri(&mut u)?;
                if !CoTaskMemPWSTR::from(u).to_string().starts_with(&format!("https://{HOST}/")) { args.SetCancel(true)?; }
            }
            Ok(())
        })), &mut tok)?;
        wv.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, args| {
            if let Some(args) = args {
                args.SetHandled(true)?;
                let mut u = PWSTR::null();
                args.Uri(&mut u)?;
                let u = CoTaskMemPWSTR::from(u).to_string();
                if u.starts_with("https://") { ShellExecuteW(None, w!("open"), &HSTRING::from(u), None, None, SW_SHOWNORMAL); }
            }
            Ok(())
        })), &mut tok)?;
        wv.Navigate(&HSTRING::from(url))?;
    }
    let area = CHAT.with(|c| c.borrow_mut().as_mut().map(|c| { c.controller = Some(ctl.clone()); c.area }));
    if let Some(a) = area { place(a); }
    unsafe { ctl.SetIsVisible(true)?; let _ = ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC); }
    Ok(())
}

fn fail() {
    close();
    crate::menu::ui::chat_failed("The chat needs the Microsoft Edge WebView2 Runtime. Install it from microsoft.com/edge/webview2 and open this page again.");
}

/// Moves the web view with its window.
pub fn place(a: Area) {
    // CHAT is let go first: these calls send messages that can come back here
    if let Some(ctl) = CHAT.with(|c| c.borrow_mut().as_mut().and_then(|c| { c.area = a; c.controller.clone() })) { unsafe {
        let _ = ctl.SetBounds(RECT { left: a.x, top: a.y, right: a.x + a.w, bottom: a.y + a.h });
        let _ = ctl.NotifyParentWindowPositionChanged();
    } }
}

/// Another page is shown: the web view stays, with what was being written.
pub fn hide() {
    let Some((hwnd, ctl)) = CHAT.with(|c| c.borrow().as_ref().and_then(|c| Some((c.hwnd, c.controller.clone()?)))) else { return };
    let mut on = BOOL::default();
    unsafe { if ctl.IsVisible(&mut on).is_ok() && on.as_bool() { let _ = ctl.SetIsVisible(false); let _ = SetFocus(Some(hwnd)); } }
}

/// Ends the web view. Runs that are going on in kaito-agents keep going (the notch shows them).
pub fn close() {
    let Some(c) = CHAT.with(|c| c.borrow_mut().take()) else { return };
    unsafe { if let Some(ctl) = c.controller { let _ = ctl.Close(); let _ = SetFocus(Some(c.hwnd)); } }
}
