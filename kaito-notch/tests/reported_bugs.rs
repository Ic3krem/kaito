//! One check per bug found on 2026-12-30.
use kaito_notch::calendar::{event_days, local_ms, ms_iso, parse, utc_ms, wall_ms};
use kaito_notch::menu::{ai::is_write, parse_time, View};
use kaito_notch::ui::island::{Action, Hit, InputId, Island, Zone};
use serde_json::json;

const DAY: i64 = 86_400_000;
fn live() -> Island { let mut i = Island::sample(); i.set_tasks_from_core(&json!([])); i }
fn today() -> i64 { local_ms(wall_ms()).div_euclid(DAY) }

#[test]
fn odd_characters_in_the_start_time_are_refused() {
    for bad in ["€", "–9", "9–30", "½9", "９"] { assert_eq!(parse_time(bad), None, "{bad}"); }
}

#[test]
fn add_event_starts_on_the_picked_day() {
    let mut i = live();
    let day = today() + 30;
    i.click(Hit::CalDay(day), 0.0, 0);
    assert_eq!(i.click(Hit::CalAdd, 0.0, 0), Action::OpenMenuPage("calendar"));
    let monday = View::of(&i).week.monday.div_euclid(DAY);
    assert!((monday..monday + 7).contains(&day), "the menu shows the picked day's week");
    assert_eq!(View::of(&i).week.today, None);
    i.click(Hit::NewEvent, 0.0, 0);
    assert!(View::of(&i).week.today.is_some(), "Add an event on the Today tab is about today");
}

#[test]
fn an_all_day_event_is_on_its_day_only() {
    // as 3.1 and older saved it: local midnight to local midnight. Wrong everywhere but in UTC.
    let day = today() + 3;
    let old = parse(&json!([{ "id": "local-1", "title": "Holiday", "provider": "local", "allDay": true, "start": ms_iso(utc_ms(day * DAY)), "end": ms_iso(utc_ms((day + 1) * DAY)) }]));
    assert_eq!(event_days(&old[0], local_ms), (day, day));
    // and as it is saved now
    let mut i = live();
    i.add_event("Holiday", day * DAY, (day + 1) * DAY, true, "").unwrap();
    let mut e = i.core_out.pop().unwrap().1;
    (e["id"], e["provider"]) = ("local-2".into(), "local".into());
    i.set_events(&json!([e]), wall_ms());
    assert_eq!(event_days(&i.events().unwrap()[0], local_ms), (day, day));
    i.click(Hit::CalDay(day), 0.0, 0);
    let w = View::of(&i).week;
    assert_eq!(w.all_day.iter().map(|e| e.day).collect::<Vec<_>>(), [w.sel]);
}

#[test]
fn focus_time_ends_with_a_word_and_what_it_held() {
    let mut i = live();
    i.click(Hit::PPlay, 0.0, 0);
    i.toast(kaito_notch::ui::island::TopKind::Done, "Codex says it is done", 3000, None, 0);
    i.s.pomo.left = 1;
    i.second(1000);
    assert!(i.s.toast.as_ref().is_some_and(|t| t.text.contains('1')), "says focus is over and that 1 update waited");
    assert!(i.s.held.is_empty() && !i.s.pomo.focus && i.sound_out.take().is_some());
    i.s.pomo.left = 1;
    assert!(i.second(400_000), "the end of the break is said too");
    assert!(i.s.pomo.focus && i.s.toast.as_ref().unwrap().text.contains("Break"));
}

#[test]
fn a_refused_event_or_task_is_reported() {
    assert!(is_write("calendar.add", &json!({})) && is_write("tasks.add", &json!({})));
    assert!(live().add_event(&"x".repeat(501), 0, 1, false, "").is_err(), "said in the form, which keeps the text");
}

#[test]
fn give_to_kaito_puts_the_file_in_the_message() {
    let mut i = live();
    i.set_ai(true);
    i.drop_files(Zone::Kaito, vec!["C:\\docs\\plan a.pdf".into()], 0);
    assert!(i.input_mut(InputId::Ask).text().contains("C:\\docs\\plan a.pdf"));
    assert_eq!(i.focus, Some(InputId::Ask));
    i.s.shelf = vec!["D:\\b.txt".into()];
    i.click(Hit::Give(0), 0.0, 0);
    assert_eq!(i.input_mut(InputId::Ask).text(), "\"C:\\docs\\plan a.pdf\" \"D:\\b.txt\" ");
    assert!(i.s.shelf.is_empty());
}

