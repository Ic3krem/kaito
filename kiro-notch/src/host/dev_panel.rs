//! `--dev` only: the artifact's control bar in a small Slint window. Each button sends its artifact id to
//! `dev::Dev::apply` through `host::update`; closing the panel quits.
use crate::dev::{Dev, DevAction};
use slint::ComponentHandle;
use std::cell::RefCell;

slint::slint! {
    #[style = "fluent-dark"]
    #[edition = "1.19"]
    import { Button } from "std-widgets.slint";
    component Grp inherits HorizontalLayout {
        in property <string> label;
        spacing: 6px;
        Text { text: label; width: 64px; color: #9a9ba0; font-size: 12px; vertical-alignment: center; }
        @children
    }
    export component DevPanel inherits Window {
        title: "Kiro Utility dev panel"; background: #121315; always-on-top: true;
        in property <string> status;
        callback act(string);
        VerticalLayout {
            padding: 12px; spacing: 8px;
            Grp { label: "Motion"; Button { text: "Hybrid"; clicked => { act("mo:hybrid") } } Button { text: "Glide"; clicked => { act("mo:glide") } } Button { text: "Syrup"; clicked => { act("mo:syrup") } } }
            Grp { label: "State"; Button { text: "Bump"; clicked => { act("st:bump") } } Button { text: "Pill"; clicked => { act("st:pill") } } Button { text: "Open"; clicked => { act("st:open") } } Button { text: "Rest"; clicked => { act("st:rest") } } }
            Grp { label: "Edge"; Button { text: "Top"; clicked => { act("ed:top") } } Button { text: "Right"; clicked => { act("ed:right") } } Button { text: "Bottom"; clicked => { act("ed:bottom") } } Button { text: "Left"; clicked => { act("ed:left") } } }
            Grp { label: "System"; Button { text: "Vol −"; clicked => { act("vdn") } } Button { text: "Vol +"; clicked => { act("vup") } } Button { text: "Mic"; clicked => { act("bmic") } } Button { text: "Camera"; clicked => { act("bcam") } } Button { text: "Download done"; clicked => { act("bdl") } } }
            Grp { label: "Power"; Button { text: "Charger"; clicked => { act("bplug") } } Button { text: "Battery low"; clicked => { act("blow") } } Button { text: "Laptop"; clicked => { act("dv:laptop") } } Button { text: "Desktop PC"; clicked => { act("dv:desktop") } } }
            Grp { label: "Events"; Button { text: "Meeting soon"; clicked => { act("bmeet") } } Button { text: "Agent finishes"; clicked => { act("bfin") } } Button { text: "Drop a file"; clicked => { act("bdrop") } } Button { text: "Ctrl+Alt+K"; clicked => { act("bkey") } } Button { text: "New approval"; clicked => { act("ap") } } Button { text: "Menu"; clicked => { act("bmenu") } } }
            Grp { label: "Gaming"; Button { text: "Hide Kiro"; clicked => { act("gm:hide") } } Button { text: "Show stats"; clicked => { act("gm:stats") } } Button { text: "Start / end game"; clicked => { act("bgame") } } }
            Text { text: status; color: #8fe8bf; font-size: 12px; wrap: word-wrap; }
        }
    }
}

thread_local! { static DEV: RefCell<Dev> = RefCell::new(Dev::default()); }

pub fn open() -> DevPanel {
    let p = DevPanel::new().expect("dev panel");
    let weak = p.as_weak();
    p.on_act(move |id| {
        let Some(a) = DevAction::from_id(&id) else { return };
        let status = DEV.with(|d| super::update(|n, i, now| { let mut d = d.borrow_mut(); d.apply(a, n, i, now); d.status(n, i) }));
        if let Some(p) = weak.upgrade() { p.set_status(status.into()); }
    });
    p.window().on_close_requested(|| { let _ = slint::quit_event_loop(); slint::CloseRequestResponse::HideWindow });
    p.set_status(DEV.with(|d| super::update(|n, i, _| d.borrow().status(n, i))).into());
    p.show().expect("show dev panel");
    p
}
