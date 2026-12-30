//! Click check: the menu's own dropdown, slider, tabs and approval buttons. One test: Slint takes one thread a process.
use kaito_notch::menu::{ui::{preview, MenuWindow}, Media, Page, View};
use kaito_notch::signals::MediaSession;
use slint::ComponentHandle;

/// The menu's own controls answer the mouse and the keyboard. Needs a desktop session.
#[test]
#[ignore]
fn menu_controls_answer() {
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    use std::{cell::RefCell, rc::Rc};
    let view = View {
        ai: true, due_today: 0, date: "Thursday, December 10".into(),
        approvals: vec![("a1".into(), "Claude".into(), "run npm install".into()), ("a2".into(), "Codex".into(), "run cargo test".into())],
        media: Media { title: "Night Drive".into(), artist: "Sample Artist".into(), app: "Spotify".into(), len_s: 212, playing: true, vol: 62,
            sessions: vec![MediaSession { app: "Spotify".into(), title: "Night Drive".into(), playing: true, current: true }], outputs: vec!["Speakers".into(), "Headphones".into()], ..Default::default() },
        team_simple: true,
        agents: kaito_notch::menu::ai::agent_rows(&serde_json::json!([{"id":"a0","name":"Main","slug":"main","runtime":"claude"}, {"id":"a1","name":"Coder","slug":"coder","runtime":"codex"}])),
        projects: kaito_notch::menu::ai::project_rows(&serde_json::json!([{"id":"p1","name":"Kaito","folder":"C:\\code\\kaito","mode":"approvals","brain":{"runtime":"claude"}}])),
        ..Default::default()
    };
    let log: Rc<RefCell<Vec<String>>> = Default::default();
    let open = |page: Page| {
        let win = preview(&view, page).unwrap();
        win.window().set_size(slint::LogicalSize::new(880.0, 560.0));
        let l = log.clone(); win.on_decide(move |id, ok| l.borrow_mut().push(format!("decide {id} {ok}")));
        let l = log.clone(); win.on_setting(move |k, v| l.borrow_mut().push(format!("{k}={v}")));
        let l = log.clone(); win.on_set_volume(move |v| l.borrow_mut().push(format!("volume {v}")));
        let l = log.clone(); win.on_set_output(move |v| l.borrow_mut().push(format!("output {v}")));
        let l = log.clone(); win.on_set_ai(move |on| l.borrow_mut().push(format!("ai {on}")));
        win.show().unwrap();
        win.window().take_snapshot().unwrap(); // lays the page out
        win
    };
    let ev = |w: &MenuWindow, e: WindowEvent| w.window().dispatch_event(e);
    let at = |x: f32, y: f32| slint::LogicalPosition::new(x, y);
    let click = |w: &MenuWindow, x: f32, y: f32| {
        ev(w, WindowEvent::PointerMoved { position: at(x, y) });
        ev(w, WindowEvent::PointerPressed { position: at(x, y), button: PointerEventButton::Left });
        ev(w, WindowEvent::PointerReleased { position: at(x, y), button: PointerEventButton::Left });
        w.window().take_snapshot().unwrap();
    };
    let key = |w: &MenuWindow, k: Key| { ev(w, WindowEvent::KeyPressed { text: k.into() }); ev(w, WindowEvent::KeyReleased { text: k.into() }); };
    let took = || std::mem::take(&mut *log.borrow_mut());

    let w = open(Page::Home);
    click(&w, 759.0, 121.0);
    click(&w, 823.0, 165.0);
    assert_eq!(took(), ["decide a1 true", "decide a2 false"], "Allow and Deny on Home");
    w.hide().unwrap();

    let w = open(Page::Settings);
    w.window().set_size(slint::LogicalSize::new(880.0, 720.0));
    w.window().take_snapshot().unwrap();
    click(&w, 825.0, 121.0);
    click(&w, 829.0, 171.0);
    let t = took();
    assert!(t[0] == "update=" && t[1].starts_with("autoUpdate="), "Check, and the daily look: {t:?}");
    click(&w, 780.0, 511.0); // the Edge dropdown (no camera row in this view) opens
    assert!(took().is_empty(), "opening it changes nothing");
    click(&w, 740.0, 511.0 + 20.0 + 4.0 + 75.0); // its third choice
    assert_eq!(took(), ["edge=2"], "Left");
    key(&w, Key::DownArrow);
    assert_eq!(took(), ["edge=3"], "Down moves on to Right");
    key(&w, Key::DownArrow);
    assert!(took().is_empty(), "the last choice stays");
    w.hide().unwrap();

    // Kaito may say no (it asks before it stops running chats): the switch then shows what is true again
    let w = open(Page::Home);
    let (x, y) = (146.0, 524.0);
    click(&w, x, y);
    std::thread::sleep(std::time::Duration::from_millis(3200));
    slint::platform::update_timers_and_animations();
    click(&w, x, y);
    assert_eq!(took(), ["ai false", "ai false"], "still on after the first click was refused");
    w.hide().unwrap();

    let w = open(Page::Calendar);
    let l = log.clone(); w.on_move_week(move |by| l.borrow_mut().push(format!("week {by}")));
    click(&w, 210.0, 121.0);
    click(&w, 231.0, 121.0);
    assert_eq!(took(), ["week -1", "week 1"], "the arrows beside the day names");
    w.hide().unwrap();

    let w = open(Page::Media);
    let y = 368.0;
    click(&w, 320.0 + 474.0 / 2.0, y);
    let t = took();
    assert!(t.last().is_some_and(|v| ["volume 49", "volume 50", "volume 51"].contains(&v.as_str())), "a click in the middle is about half: {t:?}");
    key(&w, Key::RightArrow);
    let t = took();
    assert!(t.last().is_some_and(|v| ["volume 54", "volume 55", "volume 56"].contains(&v.as_str())), "Right adds 5: {t:?}");
    w.hide().unwrap();

    let w = open(Page::Team);
    click(&w, 815.0, 305.0);
    assert_eq!(w.get_team_tab(), 1, "Manage shows the projects");
    click(&w, 231.0, 81.0);
    assert_eq!(w.get_team_tab(), 0, "and back");
    w.hide().unwrap();
    let w = open(Page::Tasks);
    click(&w, 298.0, 84.0);
    assert_eq!(w.get_task_tab(), 1, "the Agents tab");
    w.hide().unwrap();
}
