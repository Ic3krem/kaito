//! The AI chat window: a plain top-level window hosting WebView2, created on open and destroyed on close (so the
//! ~120 MB of browser processes exist only while it is open). The page (repo `chat/`, shipped beside kaito.exe) is
//! served from a virtual host and talks to kaito-core itself with the core token from the URL hash.
use std::{cell::RefCell, path::PathBuf};

use webview2_com::{
    CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Controller, ICoreWebView2_3, COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY,
    },
};
use windows::{
    core::{w, Interface, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
};

use crate::core_client::CoreInfo;

/// Must match kaito-core's CoreServer.ChatOrigin: the only browser origin core accepts.
const HOST: &str = "kaito-chat.example";

struct Chat { hwnd: HWND, controller: Option<ICoreWebView2Controller> }

thread_local! { static CHAT: RefCell<Option<Chat>> = const { RefCell::new(None) }; }

pub fn is_open() -> bool { CHAT.with(|c| c.borrow().is_some()) }

/// The page URL. The token rides in the hash, which never leaves the WebView (not sent in any request).
pub fn url(core: &CoreInfo, ask: &str, chat: Option<&str>) -> String {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let mut u = format!("https://{HOST}/index.html#port={}&token={}", core.port, enc(&core.token));
    if !ask.trim().is_empty() { u += &format!("&ask={}", enc(ask)); }
    if let Some(c) = chat { u += &format!("&chat={}", enc(c)); }
    u
}

/// `chat/` beside kaito.exe (release zip); in a dev build, the repo's `chat/`.
fn folder() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.parent()?.join("chat");
    #[cfg(debug_assertions)] // release exes must not carry the builder's repo path
    let dev = Some(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../chat")));
    #[cfg(not(debug_assertions))]
    let dev = None;
    std::iter::once(exe).chain(dev).find(|p| p.join("index.html").is_file())
}

/// Opens the window, or brings it forward when it is already open. `ask` is sent as a message; `chat` is shown.
pub fn open(core: &CoreInfo, ask: &str, chat: Option<&str>) -> Result<(), String> {
    if let Some((hwnd, ctl)) = CHAT.with(|c| c.borrow().as_ref().map(|c| (c.hwnd, c.controller.clone()))) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
            // chat.js listens for these: text to send, {chat} to show
            if let Some(Ok(wv)) = ctl.map(|c| c.CoreWebView2()) {
                if let Some(c) = chat { let _ = wv.PostWebMessageAsJson(&HSTRING::from(serde_json::json!({ "chat": c }).to_string())); }
                if !ask.trim().is_empty() { let _ = wv.PostWebMessageAsString(&HSTRING::from(ask)); }
            }
        }
        return Ok(());
    }
    let dir = folder().ok_or("chat files missing")?;
    let hwnd = create_window().map_err(|e| e.to_string())?;
    CHAT.with(|c| *c.borrow_mut() = Some(Chat { hwnd, controller: None }));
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
    // the user may have closed the window while WebView2 was starting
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
        resize(hwnd, ctl);
        ctl.SetIsVisible(true)?;
        wv.Navigate(&HSTRING::from(url))?;
    }
    CHAT.with(|c| if let Some(c) = c.borrow_mut().as_mut() { c.controller = Some(ctl.clone()); });
    Ok(())
}

fn fail() {
    close();
    unsafe { MessageBoxW(None, w!("Kaito's chat needs the Microsoft Edge WebView2 Runtime. Install it from microsoft.com/edge/webview2 and try again."), w!("Kaito chat"), MB_OK | MB_ICONINFORMATION); }
}

/// Destroys WebView2 and the window. Runs that are going on in kaito-agents keep going (the notch shows them).
pub fn close() {
    let Some(c) = CHAT.with(|c| c.borrow_mut().take()) else { return };
    unsafe {
        if let Some(ctl) = c.controller { let _ = ctl.Close(); }
        let _ = DestroyWindow(c.hwnd);
    }
}

fn resize(hwnd: HWND, ctl: &ICoreWebView2Controller) {
    let mut r = RECT::default();
    unsafe { let _ = GetClientRect(hwnd, &mut r); let _ = ctl.SetBounds(r); }
}

fn create_window() -> windows::core::Result<HWND> {
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst.into(),
            lpszClassName: w!("KaitoChat"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(inst.into()), PCWSTR(1 as _)).unwrap_or_default(), // kaito.rc: 1 ICON
            ..Default::default()
        };
        RegisterClassW(&wc); // a second call fails harmlessly: the class exists
        let hwnd = CreateWindowExW(Default::default(), w!("KaitoChat"), w!("Kaito chat"), WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT, CW_USEDEFAULT, 980, 760, None, None, Some(inst.into()), None)?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        Ok(hwnd)
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SIZE => {
            if let Some(ctl) = CHAT.with(|c| c.borrow().as_ref().and_then(|c| c.controller.clone())) { resize(hwnd, &ctl); }
            LRESULT(0)
        }
        WM_CLOSE => { close(); LRESULT(0) }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_carries_port_token_and_encoded_ask() {
        let c = CoreInfo { port: 51234, token: "ab_-9".into(), pid: 1 };
        assert_eq!(url(&c, "", None), "https://kaito-chat.example/index.html#port=51234&token=ab_-9");
        assert_eq!(url(&c, "", Some("c1")), "https://kaito-chat.example/index.html#port=51234&token=ab_-9&chat=c1");
        assert_eq!(url(&c, "fix #2 & <ship> ü", None), "https://kaito-chat.example/index.html#port=51234&token=ab_-9&ask=fix%20%232%20%26%20%3Cship%3E%20%C3%BC");
        assert_eq!(url(&c, "  ", None), url(&c, "", None));
    }

    /// Opens the real window against a running core (KAITO_CHAT_LIVE = its core.json), reads the page back, closes it.
    #[test]
    #[ignore]
    fn live_chat_window_renders() {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
        let pump = |ms: u64| {
            let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
            let mut m = MSG::default();
            while std::time::Instant::now() < end {
                unsafe { while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); } }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
        let core = crate::core_client::read_core_json(std::path::Path::new(&std::env::var("KAITO_CHAT_LIVE").unwrap())).expect("core.json");
        open(&core, &std::env::var("KAITO_CHAT_ASK").unwrap_or_default(), std::env::var("KAITO_CHAT_ID").ok().as_deref()).unwrap();
        pump(12_000);
        let ctl = CHAT.with(|c| c.borrow().as_ref().and_then(|c| c.controller.clone())).expect("webview up");
        let out = std::rc::Rc::new(RefCell::new(None::<String>));
        let o = out.clone();
        let js = "JSON.stringify({status: document.getElementById('status').hidden ? '' : document.getElementById('status').textContent, projects: [...document.querySelectorAll('#project option')].map(o => o.textContent), mode: document.getElementById('mode').textContent, log: document.getElementById('log').innerText.slice(-300), send: !document.getElementById('send').disabled})";
        unsafe {
            ctl.CoreWebView2().unwrap().ExecuteScript(&HSTRING::from(js), &webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |_, r| { *o.borrow_mut() = Some(r); Ok(()) }))).unwrap();
        }
        for _ in 0..100 { if out.borrow().is_some() { break; } pump(50); }
        println!("PAGE {}", out.borrow().clone().unwrap_or_default());
        close();
        pump(500);
        assert!(!is_open());
    }

    #[test]
    #[cfg(debug_assertions)]
    fn dev_build_finds_repo_chat_folder() {
        assert!(folder().is_some_and(|p| p.join("render.mjs").is_file()));
    }
}
