//! The artifact's control bar (index.html 564-577, 586-590): each action changes the state as its handler does.
use kaito_notch::dev::{Dev, DevAction as A};
use kaito_notch::ink::{Edge, State};
use kaito_notch::notch::{GameMode, MotionMode, Notch, Screen};
use kaito_notch::ui::island::{Island, TopKind};

const SCREEN: Screen = Screen { w: 1920.0, h: 1080.0, taskbar: 40.0 };

fn setup() -> (Dev, Notch, Island, u64) {
    let mut now = 1_000;
    let mut n = Notch::new(SCREEN, now);
    for _ in 0..400 { now += 16; if !n.tick(now, 0.016) { break; } }
    (Dev::default(), n, Island::sample(), now)
}
fn settle(n: &mut Notch, now: &mut u64) {
    for _ in 0..600 { *now += 16; if !n.tick(*now, 0.016) { break; } }
}

#[test]
fn dev_actions_reach_state() {
    let (mut d, mut n, mut i, mut now) = setup();

    // state + edge + motion buttons
    d.apply(A::State(State::Rest), &mut n, &mut i, now);
    assert_eq!(n.state(), State::Rest);
    d.apply(A::Motion(MotionMode::Syrup), &mut n, &mut i, now);
    assert_eq!(n.motion().k, 150.0);
    d.apply(A::Edge(Edge::Left), &mut n, &mut i, now);
    settle(&mut n, &mut now);
    assert_eq!(n.edge(), Edge::Left);
    d.apply(A::Edge(Edge::Top), &mut n, &mut i, now);
    settle(&mut n, &mut now);

    // approval: pushes an app, Builder waits, rest/bump wakes to pill
    d.apply(A::State(State::Bump), &mut n, &mut i, now);
    let apps = i.s.apps.len();
    d.apply(A::Approval, &mut n, &mut i, now);
    assert_eq!(i.s.apps.len(), apps + 1);
    assert_eq!(i.s.apps.last().unwrap().cmd, "git push origin feature/notch");
    assert_eq!(i.s.agents[1].t, "waiting on you");
    assert_eq!(n.state(), State::Pill);

    // volume toasts and clamps
    for _ in 0..6 { d.apply(A::VolUp, &mut n, &mut i, now); }
    assert_eq!(i.s.vol, 100);
    assert_eq!(i.s.toast.as_ref().map(|t| (t.kind, t.text.as_str())), Some((TopKind::Vol, "100%")));
    d.apply(A::VolDown, &mut n, &mut i, now);
    assert_eq!(i.s.vol, 90);

    // mic/cam reach both the island and the shape
    d.apply(A::Mic, &mut n, &mut i, now);
    d.apply(A::Cam, &mut n, &mut i, now);
    assert!(i.s.mic && i.s.cam);

    // a toast wakes rest to pill
    d.apply(A::State(State::Rest), &mut n, &mut i, now);
    d.apply(A::Download, &mut n, &mut i, now);
    assert_eq!(i.s.toast.as_ref().unwrap().text, "Q4-report.pdf downloaded");
    assert_eq!(n.state(), State::Pill);
    d.apply(A::Download, &mut n, &mut i, now);
    assert_eq!(i.s.toast.as_ref().unwrap().text, "kaito-assets.zip downloaded");

    // battery: charger, low, desktop hides it, laptop brings it back
    d.apply(A::Plug, &mut n, &mut i, now);
    assert!(i.s.bat.unwrap().chg);
    assert_eq!(i.s.toast.as_ref().unwrap().kind, TopKind::Chg);
    d.apply(A::Low, &mut n, &mut i, now);
    let b = i.s.bat.unwrap();
    assert_eq!((b.pct, b.chg), (15, false));
    d.apply(A::Device(false), &mut n, &mut i, now);
    assert!(i.s.bat.is_none());
    assert!(i.s.toast.is_none(), "battery toasts drop on desktop");
    d.apply(A::Plug, &mut n, &mut i, now);
    assert!(i.s.bat.is_none(), "charger disabled on desktop");
    d.apply(A::Device(true), &mut n, &mut i, now);
    assert_eq!(i.s.bat.unwrap().pct, 15);

    // meeting soon wakes and sets the 5 min countdown
    d.apply(A::State(State::Bump), &mut n, &mut i, now);
    d.apply(A::Meet, &mut n, &mut i, now);
    assert_eq!(i.s.meet.as_ref().map(|m| (m.title.as_str(), m.left_s)), Some(("Standup", 300)));
    assert_eq!(n.state(), State::Pill);

    // agent finishes
    d.apply(A::Finish, &mut n, &mut i, now);
    assert!(!i.s.agents[2].busy);
    assert_eq!(i.s.agents[2].t, "finished");
    let t = i.s.toast.as_ref().unwrap();
    assert_eq!((t.text.as_str(), t.act.as_deref()), ("Writer finished · report ready", Some("Open")));

    // drop a file opens with zones
    d.apply(A::Drop, &mut n, &mut i, now);
    assert!(i.s.dropping);
    assert_eq!(n.state(), State::Open);

    // game: start goes pill, stats mode pins pill, end goes bump
    d.apply(A::GameMode(GameMode::Stats), &mut n, &mut i, now);
    assert_eq!(n.game, None, "mode alone does not start a game");
    d.apply(A::Game, &mut n, &mut i, now);
    assert_eq!((n.game, i.s.game, n.state()), (Some(GameMode::Stats), Some(GameMode::Stats), State::Pill));
    d.apply(A::State(State::Open), &mut n, &mut i, now);
    assert_eq!(n.state(), State::Pill, "stats keeps the pill");
    d.apply(A::Game, &mut n, &mut i, now);
    assert_eq!((n.game, n.state()), (None, State::Bump));

    // Ctrl+Alt+K opens
    d.apply(A::CtrlAltK, &mut n, &mut i, now);
    assert_eq!(n.state(), State::Open);
}

#[test]
fn action_ids_round_trip() {
    for id in ["mo:hybrid", "mo:glide", "mo:syrup", "st:bump", "st:pill", "st:open", "st:rest", "ed:top", "ed:right", "ed:bottom", "ed:left",
        "vdn", "vup", "bmic", "bcam", "bdl", "bplug", "blow", "dv:laptop", "dv:desktop", "bmeet", "bfin", "bdrop", "bkey", "gm:hide", "gm:stats", "bgame", "ap"] {
        assert!(A::from_id(id).is_some(), "{id}");
    }
    assert!(A::from_id("nope").is_none());
}
