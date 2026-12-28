#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

use std::time::{Duration, Instant};

use domain::{CalendarId, Zone};
use server::{Event, Found, InvalidPeriod, Moment, Period, ShownTo, read_events};
use uuid::Uuid;

const COPENHAGEN: &str = "Europe/Copenhagen";

fn period(from: &str, to: &str) -> Period {
    period_in(COPENHAGEN, from, to)
}

fn period_in(zone: &str, from: &str, to: &str) -> Period {
    let zone = Zone::named(zone).unwrap();
    Period::new(from.parse().unwrap(), to.parse().unwrap(), zone).unwrap()
}

fn file(components: &str) -> String {
    format!("BEGIN:VCALENDAR\nVERSION:2.0\n{components}END:VCALENDAR\n").replace('\n', "\r\n")
}

fn event(lines: &str) -> String {
    format!("BEGIN:VEVENT\n{lines}\nEND:VEVENT\n")
}

fn read(components: &str, period: &Period) -> Found {
    let calendar = CalendarId::from(Uuid::from_u128(1));
    read_events(calendar, &file(components), period, ShownTo::Owner)
}

fn shown(moment: Moment) -> String {
    match moment.time {
        Some(time) => format!("{} {}", moment.date, time.strftime("%H:%M")),
        None => moment.date.to_string(),
    }
}

fn line(event: &Event) -> String {
    let title = event.title.as_deref().unwrap_or("-");
    format!("{title}: {} to {}", shown(event.starts), shown(event.ends))
}

fn lines(components: &str, period: &Period) -> Vec<String> {
    let found = read(components, period);
    assert!(!found.is_incomplete);
    found.events.iter().map(line).collect()
}

#[test]
fn outlook_time_zone_names_are_understood() {
    let zone = "BEGIN:VTIMEZONE\nTZID:Customized Time Zone\nX-MICROSOFT-CDO-TZID:4\nBEGIN:STANDARD\nDTSTART:16010101T030000\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\nEND:STANDARD\nEND:VTIMEZONE\n";
    let named = event(
        "UID:1\nDTSTART;TZID=W. Europe Standard Time:20270105T090000\nDTEND;TZID=W. Europe Standard Time:20270105T093000\nSUMMARY:Standup",
    );
    let romance = event(
        "UID:2\nDTSTART;TZID=Romance Standard Time:20270705T090000\nDTEND;TZID=Romance Standard Time:20270705T093000\nSUMMARY:Summer",
    );
    let custom = event(
        "UID:3\nDTSTART;TZID=Customized Time Zone:20270106T090000\nDURATION:PT1H\nSUMMARY:Custom",
    );
    assert_eq!(
        lines(
            &format!("{zone}{named}{romance}{custom}"),
            &period_in("Europe/London", "2027-01-01", "2027-12-31")
        ),
        [
            "Standup: 2027-01-05 08:00 to 2027-01-05 08:30",
            "Custom: 2027-01-06 08:00 to 2027-01-06 09:00",
            "Summer: 2027-07-05 08:00 to 2027-07-05 08:30",
        ]
    );
}

#[test]
fn a_moved_occurrence_replaces_the_original_even_with_a_newer_sequence() {
    let series = event(
        "UID:1\nSEQUENCE:0\nDTSTART;TZID=Europe/Copenhagen:20270104T090000\nDTEND;TZID=Europe/Copenhagen:20270104T100000\nRRULE:FREQ=WEEKLY;COUNT=4\nEXDATE;TZID=Europe/Copenhagen:20270118T090000\nSUMMARY:Planning",
    );
    let moved = event(
        "UID:1\nSEQUENCE:3\nRECURRENCE-ID;TZID=Europe/Copenhagen:20270111T090000\nDTSTART;TZID=Europe/Copenhagen:20270112T130000\nDTEND;TZID=Europe/Copenhagen:20270112T140000\nSUMMARY:Planning (moved)",
    );
    assert_eq!(
        lines(
            &format!("{series}{moved}"),
            &period("2027-01-01", "2027-01-31")
        ),
        [
            "Planning: 2027-01-04 09:00 to 2027-01-04 10:00",
            "Planning (moved): 2027-01-12 13:00 to 2027-01-12 14:00",
            "Planning: 2027-01-25 09:00 to 2027-01-25 10:00",
        ]
    );
}

#[test]
fn a_moved_occurrence_of_one_series_does_not_touch_another_at_the_same_time() {
    let series = |uid| {
        event(&format!(
            "UID:{uid}\nDTSTART:20270104T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=2\nSUMMARY:{uid}"
        ))
    };
    let moved = event(
        "UID:B\nRECURRENCE-ID:20270105T090000Z\nDTSTART:20270106T090000Z\nDURATION:PT1H\nSUMMARY:B moved",
    );
    assert_eq!(
        lines(
            &format!("{}{}{moved}", series("A"), series("B")),
            &period_in("UTC", "2027-01-05", "2027-01-31")
        ),
        [
            "A: 2027-01-05 09:00 to 2027-01-05 10:00",
            "B moved: 2027-01-06 09:00 to 2027-01-06 10:00",
        ]
    );
}

#[test]
fn cancelled_events_and_occurrences_are_left_out() {
    let series = event(
        "UID:1\nDTSTART:20270104T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3\nSUMMARY:Daily",
    );
    let cancelled = event(
        "UID:1\nRECURRENCE-ID:20270105T090000Z\nDTSTART:20270105T090000Z\nDURATION:PT1H\nSTATUS:CANCELLED\nSUMMARY:Daily",
    );
    let alone = event("UID:2\nDTSTART:20270104T120000Z\nSTATUS:CANCELLED\nSUMMARY:Lunch");
    assert_eq!(
        lines(
            &format!("{series}{cancelled}{alone}"),
            &period_in("UTC", "2027-01-01", "2027-01-31")
        ),
        [
            "Daily: 2027-01-04 09:00 to 2027-01-04 10:00",
            "Daily: 2027-01-06 09:00 to 2027-01-06 10:00",
        ]
    );
}

#[test]
fn whole_day_events_keep_their_dates_in_every_zone_and_end_on_their_last_day() {
    let components = [
        "UID:1\nDTSTART;VALUE=DATE:20270105\nSUMMARY:Birthday",
        "UID:2\nDTSTART;VALUE=DATE:20270106\nDTEND;VALUE=DATE:20270109\nSUMMARY:Trip",
        "UID:3\nDTSTART;VALUE=DATE:20200107\nDTEND;VALUE=DATE:20200108\nRRULE:FREQ=YEARLY\nSUMMARY:Name day",
    ]
    .map(event)
    .concat();
    for zone in [COPENHAGEN, "Pacific/Auckland", "America/Los_Angeles"] {
        assert_eq!(
            lines(&components, &period_in(zone, "2027-01-05", "2027-01-08")),
            [
                "Birthday: 2027-01-05 to 2027-01-05",
                "Trip: 2027-01-06 to 2027-01-08",
                "Name day: 2027-01-07 to 2027-01-07",
            ]
        );
    }
    assert_eq!(
        lines(&components, &period("2027-01-08", "2027-01-08")),
        ["Trip: 2027-01-06 to 2027-01-08"]
    );
    assert_eq!(
        lines(&components, &period("2027-01-09", "2027-01-09")),
        [""; 0]
    );
}

#[test]
fn a_repeating_event_keeps_its_local_time_across_daylight_saving() {
    let weekly = event(
        "UID:1\nDTSTART;TZID=Europe/Copenhagen:20270322T080000\nDTEND;TZID=Europe/Copenhagen:20270322T090000\nRRULE:FREQ=WEEKLY;COUNT=2\nSUMMARY:Run",
    );
    assert_eq!(
        lines(&weekly, &period("2027-03-01", "2027-04-30")),
        [
            "Run: 2027-03-22 08:00 to 2027-03-22 09:00",
            "Run: 2027-03-29 08:00 to 2027-03-29 09:00",
        ]
    );
    assert_eq!(
        lines(&weekly, &period_in("UTC", "2027-03-01", "2027-04-30")),
        [
            "Run: 2027-03-22 07:00 to 2027-03-22 08:00",
            "Run: 2027-03-29 06:00 to 2027-03-29 07:00",
        ]
    );
}

#[test]
fn an_event_that_has_repeated_daily_since_2010_is_still_there_with_others() {
    let old = |uid| {
        event(&format!(
            "UID:{uid}\nDTSTART;TZID=Europe/Copenhagen:20100101T070000\nDURATION:PT15M\nRRULE:FREQ=DAILY\nSUMMARY:{uid}"
        ))
    };
    assert_eq!(
        lines(
            &format!("{}{}", old("Coffee"), old("Walk")),
            &period("2027-01-05", "2027-01-05")
        ),
        [
            "Coffee: 2027-01-05 07:00 to 2027-01-05 07:15",
            "Walk: 2027-01-05 07:00 to 2027-01-05 07:15",
        ]
    );
}

#[test]
fn a_time_without_a_zone_is_the_viewers_own_and_an_event_without_an_end_has_no_length() {
    let floating = event("UID:1\nDTSTART:20270105T090000\nSUMMARY:Medicine");
    for zone in [COPENHAGEN, "America/New_York"] {
        assert_eq!(
            lines(&floating, &period_in(zone, "2027-01-05", "2027-01-05")),
            ["Medicine: 2027-01-05 09:00 to 2027-01-05 09:00"]
        );
    }
}

#[test]
fn an_event_belongs_to_every_day_it_touches_but_not_to_the_day_it_ends_at_midnight() {
    let components = [
        "UID:1\nDTSTART:20270104T220000Z\nDTEND:20270105T010000Z\nSUMMARY:Night",
        "UID:2\nDTSTART:20270104T200000Z\nDTEND:20270105T000000Z\nSUMMARY:Party",
        "UID:3\nDTSTART:20270105T000000Z\nSUMMARY:Midnight",
        "UID:4\nDTSTART:20270106T000000Z\nSUMMARY:Next",
    ]
    .map(event)
    .concat();
    assert_eq!(
        lines(&components, &period_in("UTC", "2027-01-05", "2027-01-05")),
        [
            "Night: 2027-01-04 22:00 to 2027-01-05 01:00",
            "Midnight: 2027-01-05 00:00 to 2027-01-05 00:00",
        ]
    );
}

#[test]
fn others_see_that_a_private_event_is_there_but_not_what_it_is() {
    let private =
        event("UID:1\nCLASS:PRIVATE\nDTSTART:20270105T090000Z\nSUMMARY:Doctor\nLOCATION:Clinic");
    let open = event("UID:2\nDTSTART:20270105T100000Z\nSUMMARY:Lunch\nLOCATION:Canteen");
    let read_as = |shown_to| {
        let calendar = CalendarId::from(Uuid::from_u128(1));
        let period = period("2027-01-05", "2027-01-05");
        let file = file(&format!("{private}{open}"));
        let events = read_events(calendar, &file, &period, shown_to).events;
        events
            .into_iter()
            .map(|event| (event.title, event.location, event.is_private))
            .collect::<Vec<_>>()
    };
    let text = |text: &str| Some(text.to_owned());
    let lunch = (text("Lunch"), text("Canteen"), false);
    assert_eq!(
        read_as(ShownTo::Owner),
        [(text("Doctor"), text("Clinic"), true), lunch.clone()]
    );
    assert_eq!(read_as(ShownTo::Others), [(None, None, true), lunch]);
}

#[test]
fn a_calendar_that_cannot_be_shown_in_full_says_so_and_shows_the_rest() {
    let every =
        |range: std::ops::Range<u32>| range.map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let all_seconds = format!(
        "UID:1\nDTSTART:20270101T000000Z\nRRULE:FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;BYHOUR={};BYMINUTE={};BYSECOND={}",
        every(0..24),
        every(0..60),
        every(0..60)
    );
    let lunch = event("UID:2\nDTSTART:20270105T100000Z\nSUMMARY:Lunch");
    for odd in [
        all_seconds.as_str(),
        "UID:1\nDTSTART:20200101T000000Z\nRRULE:FREQ=SECONDLY",
        "UID:1\nDTSTART:20270101T000000Z\nRRULE:FREQ=SOMETIMES",
        "UID:1\nSUMMARY:No start",
    ] {
        let found = read(
            &format!("{}{lunch}", event(odd)),
            &period_in("UTC", "2027-01-05", "2027-01-05"),
        );
        assert!(found.is_incomplete, "{odd}");
        assert!(
            found
                .events
                .iter()
                .any(|event| line(event).starts_with("Lunch")),
            "{odd}"
        );
    }
}

#[test]
fn a_hostile_calendar_is_given_up_on_in_time() {
    let rule = "RRULE:FREQ=SECONDLY;BYMONTH=2;BYMONTHDAY=30\n";
    let hostile =
        |uid: usize, rules: &str| event(&format!("DTSTART:20270101T000000Z\n{rules}UID:{uid}"));
    let different_ids: String = (0..20_000).map(|uid| hostile(uid, rule)).collect();
    let the_same_id: String = (0..20_000).map(|_| hostile(1, rule)).collect();
    let many_rules_in_one = hostile(1, &rule.repeat(20_000));
    for components in [different_ids, the_same_id, many_rules_in_one] {
        let begun = Instant::now();
        let found = read(&components, &period("2027-01-05", "2027-01-05"));
        assert!(found.is_incomplete);
        assert!(begun.elapsed() < Duration::from_secs(10));
    }
}

#[test]
fn a_period_is_at_most_a_year_and_runs_forwards() {
    let zone = || Zone::named(COPENHAGEN).unwrap();
    let new = |from: &str, to: &str| {
        Period::new(from.parse().unwrap(), to.parse().unwrap(), zone()).err()
    };
    assert_eq!(new("2028-01-01", "2028-12-31"), None);
    assert_eq!(
        new("2028-01-01", "2029-01-01"),
        Some(InvalidPeriod::TooLong)
    );
    assert_eq!(
        new("2028-01-02", "2028-01-01"),
        Some(InvalidPeriod::Backwards)
    );
}
