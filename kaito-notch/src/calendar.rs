//! Meetings from kaito-core (calendar.range): the pill countdown and the Today card's Next card.
//! Times are Unix milliseconds (UTC). `local` turns one into local wall-clock milliseconds (DST-aware in the app).
use serde_json::Value;

/// The countdown shows from 15 min before the start until 5 min after it.
pub const BEFORE_MS: i64 = 15 * 60_000;
pub const AFTER_MS: i64 = 5 * 60_000;
const DAY_MS: i64 = 86_400_000;

#[derive(Clone, Debug, PartialEq)]
pub struct CalEvent { pub id: String, pub title: String, pub start: i64, pub end: i64, pub all_day: bool, pub join: Option<String>, pub provider: String }

/// What the Today card shows.
#[derive(Clone, Debug, PartialEq)]
pub struct NextCard { pub range: String, pub title: String, pub source: String, pub later: usize, pub join: Option<String> }

/// A calendar.range reply's `events`. Join links that are not https are dropped (kaito-core already does; this is the notch's own check).
pub fn parse(events: &Value) -> Vec<CalEvent> {
    let mut v: Vec<CalEvent> = events.as_array().into_iter().flatten().filter_map(|e| Some(CalEvent {
        id: e.get("id")?.as_str()?.to_string(),
        title: e.get("title")?.as_str()?.to_string(),
        start: iso_ms(e.get("start")?.as_str()?)?,
        end: iso_ms(e.get("end")?.as_str()?)?,
        all_day: e.get("allDay").and_then(Value::as_bool).unwrap_or(false),
        join: e.get("joinUrl").and_then(Value::as_str).filter(|u| u.starts_with("https://")).map(str::to_string),
        provider: e.get("provider").and_then(Value::as_str).unwrap_or("").to_string(),
    })).collect();
    // all-day events are dates (UTC midnights); Kaito 3.1 and older saved its own as local midnights
    for e in v.iter_mut().filter(|e| e.all_day && e.start.rem_euclid(DAY_MS) != 0) { (e.start, e.end) = (local_ms(e.start), local_ms(e.end)); }
    v.sort_by_key(|e| e.start);
    v
}

/// The meeting whose countdown shows now, with seconds to its start (≤ 0 = started). `skip` = dismissed with Join.
pub fn countdown<'a>(events: &'a [CalEvent], now: i64, skip: Option<&str>) -> Option<(&'a CalEvent, i64)> {
    events.iter()
        .filter(|e| !e.all_day && Some(e.id.as_str()) != skip && now >= e.start - BEFORE_MS && now < e.start + AFTER_MS)
        .min_by_key(|e| e.start)
        .map(|e| (e, (e.start - now + 999).div_euclid(1000)))
}

/// Ms until the next countdown begins (the host's one-shot timer), at most `cap`.
pub fn next_wake(events: &[CalEvent], now: i64, cap: i64) -> i64 {
    events.iter().filter(|e| !e.all_day && e.start - BEFORE_MS > now).map(|e| e.start - BEFORE_MS - now).min().unwrap_or(cap).min(cap)
}

/// The Next card: the next timed meeting that has not ended, and how many more start later the same local day.
pub fn next_card(events: &[CalEvent], now: i64, local: impl Fn(i64) -> i64) -> Option<NextCard> {
    let mut timed = events.iter().filter(|e| !e.all_day && e.end > now);
    let n = timed.next()?;
    let day = local(n.start).div_euclid(DAY_MS);
    let later = timed.filter(|e| local(e.start).div_euclid(DAY_MS) == day).count();
    Some(NextCard {
        range: format!("{} – {}", hm(local(n.start)), hm(local(n.end))),
        title: n.title.clone(),
        source: match n.provider.as_str() { "local" => "Kaito", "microsoft" => "Outlook", "google" => "Google", _ => "Calendar" }.into(),
        later,
        join: n.join.clone(),
    })
}

/// 24-hour "10:30" from local wall-clock milliseconds.
pub fn hm(local_ms: i64) -> String {
    let m = local_ms.rem_euclid(DAY_MS) / 60_000;
    format!("{}:{:02}", m / 60, m % 60)
}

/// kaito-core's "YYYY-MM-DDTHH:MM:SSZ" to Unix ms (days_from_civil, H. Hinnant).
pub fn iso_ms(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' { return None; }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 { return None; }
    Some(civil_ms(y, mo, d, h, mi, se))
}

fn civil_ms(y: i64, mo: i64, d: i64, h: i64, mi: i64, se: i64) -> i64 {
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    ((days * 24 + h) * 60 + mi) * 60_000 + se * 1000
}

/// (year, month, day) of a day number (days since 1970-01-01).
pub fn ymd(day: i64) -> (i64, i64, i64) {
    let s = ms_iso(day * DAY_MS);
    (s[0..4].parse().unwrap_or(1970), s[5..7].parse().unwrap_or(1), s[8..10].parse().unwrap_or(1))
}

pub fn shift_month(y: i64, m: i64, by: i64) -> (i64, i64) {
    let n = y * 12 + (m - 1) + by;
    (n.div_euclid(12), n.rem_euclid(12) + 1)
}

/// The notch's month grid: 6 weeks of day numbers, Sunday first, the 1st in the first row.
pub fn month_cells(y: i64, m: i64) -> [i64; 42] {
    let first = civil_ms(y, m, 1, 0, 0, 0) / DAY_MS;
    let sunday = first - (first + 4).rem_euclid(7); // 1970-01-01 was a Thursday
    std::array::from_fn(|i| sunday + i as i64)
}

/// First and last local day an event touches; ending exactly at midnight leaves the next day out.
/// All-day events are dates already (UTC midnight to midnight), so they are not shifted to local time.
pub fn event_days(e: &CalEvent, local: impl Fn(i64) -> i64) -> (i64, i64) {
    let (s, en) = if e.all_day { (e.start, e.end) } else { (local(e.start), local(e.end)) };
    (s.div_euclid(DAY_MS), (en - 1).max(s).div_euclid(DAY_MS))
}

/// Day numbers (local) that events touch.
pub fn days_with_events(events: &[CalEvent], local: impl Fn(i64) -> i64) -> std::collections::HashSet<i64> {
    events.iter().flat_map(|e| {
        let (s, en) = event_days(e, &local);
        // ponytail: a long event marks at most 62 days from its start; past that only the agenda lists it
        s..=en.min(s + 62)
    }).collect()
}

/// Unix ms now.
pub fn wall_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Unix ms as local wall-clock ms, with the DST rule of that date (not today's offset).
#[cfg(windows)]
pub fn local_ms(ms: i64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (ms + 11_644_473_600_000) as u64 * 10_000; // FILETIME: 100 ns since 1601
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut st, mut lt) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&ft, &mut st).is_err() || SystemTimeToTzSpecificLocalTime(None, &st, &mut lt).is_err() { return ms; }
    }
    civil_ms(lt.wYear as i64, lt.wMonth as i64, lt.wDay as i64, lt.wHour as i64, lt.wMinute as i64, lt.wSecond as i64) + lt.wMilliseconds as i64
}

/// Local wall-clock ms (as `local_ms` gives) back to Unix ms, with the DST rule of that date.
#[cfg(windows)]
pub fn utc_ms(local: i64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{SystemTimeToFileTime, TzSpecificLocalTimeToSystemTime};
    let s = ms_iso(local);
    let n = |a: usize, b: usize| s[a..b].parse::<u16>().unwrap_or(0);
    let lt = SYSTEMTIME { wYear: n(0, 4), wMonth: n(5, 7), wDay: n(8, 10), wHour: n(11, 13), wMinute: n(14, 16), wSecond: n(17, 19), ..Default::default() };
    let (mut st, mut ft) = (SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        if TzSpecificLocalTimeToSystemTime(None, &lt, &mut st).is_err() || SystemTimeToFileTime(&st, &mut ft).is_err() { return local; }
    }
    let ticks = ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) as i64;
    ticks / 10_000 - 11_644_473_600_000 + local.rem_euclid(1000)
}

/// Unix ms as local wall-clock ms, with the DST rule of that date (not today's offset).
#[cfg(not(windows))]
pub fn local_ms(ms: i64) -> i64 {
    let secs = ms.div_euclid(1000) as libc::time_t;
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&secs, &mut t) }.is_null() { return ms; }
    civil_ms(t.tm_year as i64 + 1900, t.tm_mon as i64 + 1, t.tm_mday as i64, t.tm_hour as i64, t.tm_min as i64, t.tm_sec as i64) + ms.rem_euclid(1000)
}

/// Local wall-clock ms (as `local_ms` gives) back to Unix ms, with the DST rule of that date.
#[cfg(not(windows))]
pub fn utc_ms(local: i64) -> i64 {
    let s = ms_iso(local);
    let n = |a: usize, b: usize| s[a..b].parse::<i32>().unwrap_or(0);
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    (t.tm_year, t.tm_mon, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec, t.tm_isdst) = (n(0, 4) - 1900, n(5, 7) - 1, n(8, 10), n(11, 13), n(14, 16), n(17, 19), -1);
    match unsafe { libc::mktime(&mut t) } { -1 => local, secs => secs as i64 * 1000 + local.rem_euclid(1000) }
}

/// Unix ms to ISO for calendar.range requests.
pub fn ms_iso(ms: i64) -> String {
    let days = ms.div_euclid(DAY_MS);
    let secs = ms.rem_euclid(DAY_MS) / 1000;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", secs / 3600, secs / 60 % 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const D: i64 = DAY_MS;
    fn day(s: &str) -> i64 { iso_ms(&format!("{s}T00:00:00Z")).unwrap() / D }

    #[test]
    fn month_cells_42() {
        let feb = month_cells(2026, 2);
        assert_eq!(feb.len(), 42);
        assert_eq!(feb[0], day("2026-02-01"), "Feb 2026 starts on a Sunday");
        let aug = month_cells(2026, 8);
        assert_eq!((aug[0], aug[6], aug[36], aug[41]), (day("2026-07-26"), day("2026-08-01"), day("2026-08-31"), day("2026-09-05")));
        assert_eq!(ymd(day("2024-02-29")), (2024, 2, 29));
        assert_eq!((hm(30 * 60_000), hm(13 * 3_600_000 + 5 * 60_000)), ("0:30".to_string(), "13:05".to_string()));
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
    }

    #[test]
    fn multi_day_event_marks_each_day() {
        let e = |s: &str, en: &str| CalEvent { id: "x".into(), title: "x".into(), start: iso_ms(s).unwrap(), end: iso_ms(en).unwrap(), all_day: false, join: None, provider: "local".into() };
        let days = days_with_events(&[e("2026-12-30T10:00:00Z", "2027-01-02T09:00:00Z"), e("2027-01-05T10:00:00Z", "2027-01-06T00:00:00Z")], |t| t);
        for d in ["2026-12-30", "2026-12-31", "2027-01-01", "2027-01-02", "2027-01-05"] { assert!(days.contains(&day(d)), "{d}"); }
        assert!(!days.contains(&day("2027-01-06")), "ending at midnight does not mark the next day");
        assert!(!days.contains(&day("2026-12-29")));
    }

    #[test]
    fn all_day_event_stays_on_its_date() {
        // ICS all-day = UTC midnight to midnight; west of UTC, converting it would also mark the day before
        let e = CalEvent { id: "h".into(), title: "Holiday".into(), start: iso_ms("2026-12-20T00:00:00Z").unwrap(), end: iso_ms("2026-12-21T00:00:00Z").unwrap(), all_day: true, join: None, provider: "ics".into() };
        let west = |t: i64| t - 5 * 3_600_000;
        assert_eq!(days_with_events(std::slice::from_ref(&e), west).into_iter().collect::<Vec<_>>(), vec![day("2026-12-20")]);
        assert_eq!(event_days(&e, west), (day("2026-12-20"), day("2026-12-20")));
    }

    const T0: i64 = 1_797_235_200_000; // 2026-12-14T08:00:00Z

    #[test]
    fn utc_ms_inverts_local_ms() {
        for t in [T0, T0 + 183 * DAY_MS, T0 + 123_456] { assert_eq!(utc_ms(local_ms(t)), t); }
    }
    fn ev(id: &str, start_min: i64, len_min: i64) -> CalEvent {
        CalEvent { id: id.into(), title: id.into(), start: T0 + start_min * 60_000, end: T0 + (start_min + len_min) * 60_000, all_day: false, join: None, provider: "local".into() }
    }

    #[test]
    fn iso_round_trip() {
        assert_eq!(iso_ms("2026-12-14T08:00:00Z"), Some(T0));
        assert_eq!(ms_iso(T0), "2026-12-14T08:00:00Z");
        assert_eq!(ms_iso(iso_ms("2024-02-29T23:59:59Z").unwrap()), "2024-02-29T23:59:59Z");
        assert_eq!(iso_ms("2026-12-14 08:00:00Z"), None);
        assert_eq!(iso_ms("2026-13-14T08:00:00Z"), None);
        let now = wall_ms();
        assert!((local_ms(now) - now).abs() <= 14 * 3_600_000, "local offset within ±14 h");
    }

    #[test]
    fn countdown_starts_15_min_before() {
        let e = [ev("m", 30, 30)];
        assert!(countdown(&e, T0 + 14 * 60_000 + 59_999, None).is_none());
        let (m, left) = countdown(&e, T0 + 15 * 60_000, None).unwrap();
        assert_eq!((m.id.as_str(), left), ("m", 15 * 60));
        assert_eq!(next_wake(&e, T0, 3_600_000), 15 * 60_000);
    }

    #[test]
    fn countdown_ends_5_min_after_start() {
        let e = [ev("m", 30, 60)];
        assert_eq!(countdown(&e, T0 + 34 * 60_000, None).unwrap().1, -4 * 60);
        assert!(countdown(&e, T0 + 35 * 60_000, None).is_none());
        assert!(countdown(&e, T0 + 31 * 60_000, Some("m")).is_none(), "dismissed with Join");
        assert_eq!(next_wake(&e, T0 + 31 * 60_000, 3_600_000), 3_600_000, "nothing ahead: capped wake");
    }

    #[test]
    fn join_only_for_https() {
        let v = parse(&json!([
            {"id":"a","title":"A","start":"2026-12-14T09:00:00Z","end":"2026-12-14T10:00:00Z","allDay":false,"joinUrl":"http://zoom.us/j/1","provider":"ics"},
            {"id":"b","title":"B","start":"2026-12-14T08:30:00Z","end":"2026-12-14T09:00:00Z","allDay":false,"joinUrl":"https://zoom.us/j/2","provider":"local"},
            {"id":"bad","title":"no times"}
        ]));
        assert_eq!(v.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["b", "a"], "sorted, malformed dropped");
        assert_eq!(v[0].join.as_deref(), Some("https://zoom.us/j/2"));
        assert_eq!(v[1].join, None);
    }

    #[test]
    fn next_card_plus_n_later() {
        let utc8 = |ms: i64| ms + 8 * 3_600_000;
        let mut e = vec![ev("ended", -60, 30), ev("standup", 30, 15), ev("review", 120, 60), ev("1:1", 300, 30), ev("tomorrow", 24 * 60, 30)];
        e.push(CalEvent { all_day: true, ..ev("holiday", -480, 24 * 60) });
        let c = next_card(&e, T0, utc8).unwrap();
        // 08:30Z = 16:30 in UTC+8; review 18:00, 1:1 21:00 same local day; tomorrow is the next day
        assert_eq!((c.range.as_str(), c.title.as_str(), c.source.as_str(), c.later), ("16:30 – 16:45", "standup", "Kaito", 2));
        assert!(next_card(&e[..1], T0, utc8).is_none());
    }
}
