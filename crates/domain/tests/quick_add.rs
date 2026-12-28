#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

use domain::{Board, Cadence, Priority, Proposal, RepeatRule, Title, Zone, quick_add};
use jiff::civil::{Date, DateTime, date};
use proptest::prelude::*;
use uuid::Uuid;

const NOTHING: &str = "";

fn wednesday_at_ten() -> DateTime {
    date(2027, 1, 6).at(10, 0, 0, 0)
}

fn read_at(now: DateTime, text: &str) -> Proposal {
    let zone = Zone::named("Europe/Copenhagen").unwrap();
    quick_add(&Title::new(text).unwrap(), now, &zone)
}

fn read(text: &str) -> Proposal {
    read_at(wednesday_at_ten(), text)
}

fn due(proposal: &Proposal) -> String {
    let Some(due) = &proposal.due else {
        return NOTHING.to_owned();
    };
    match due.time {
        Some(time) => format!("{} {}", due.date, time.strftime("%H:%M")),
        None => due.date.to_string(),
    }
}

fn repeat(proposal: &Proposal) -> String {
    match proposal.repeat {
        None => NOTHING.to_owned(),
        Some(RepeatRule::FromCompletion { every, unit }) => {
            format!("{} {unit:?} after completion", every.get())
        }
        Some(RepeatRule::FromDue { every, cadence }) => {
            let on = match cadence {
                Cadence::Daily => "days".to_owned(),
                Cadence::Weekly { days } => {
                    let days: Vec<_> = days.iter().map(|day| format!("{day:?}")).collect();
                    format!("weeks {}", days.join(" "))
                }
                Cadence::MonthlyOn { day } => format!("months day {}", day.get()),
                Cadence::MonthlyOnLastDay => "months last day".to_owned(),
                Cadence::YearlyOn(day) => format!("years {}/{}", day.day(), day.month()),
            };
            format!("{} {on}", every.get())
        }
    }
}

fn check(examples: &[(&str, &str, &str, &str)]) {
    for (text, title, expected_due, expected_repeat) in examples {
        let proposal = read(text);
        assert_eq!(proposal.title.as_str(), *title, "{text}");
        assert_eq!(due(&proposal), *expected_due, "{text}");
        assert_eq!(repeat(&proposal), *expected_repeat, "{text}");
    }
}

#[test]
fn english_dates_and_times_are_understood() {
    check(&[
        ("buy milk today", "buy milk", "2027-01-06", NOTHING),
        ("Tomorrow buy milk", "buy milk", "2027-01-07", NOTHING),
        (
            "buy milk day after tomorrow",
            "buy milk",
            "2027-01-08",
            NOTHING,
        ),
        (
            "call mom tomorrow at 8",
            "call mom",
            "2027-01-07 08:00",
            NOTHING,
        ),
        (
            "tomorrow at 8 call mom",
            "call mom",
            "2027-01-07 08:00",
            NOTHING,
        ),
        (
            "call mom friday 8:30pm",
            "call mom",
            "2027-01-08 20:30",
            NOTHING,
        ),
        (
            "call mom on Friday, 8 pm",
            "call mom",
            "2027-01-08 20:00",
            NOTHING,
        ),
        ("lunch thursday 12pm", "lunch", "2027-01-07 12:00", NOTHING),
        (
            "fireworks today 12am",
            "fireworks",
            "2027-01-06 00:00",
            NOTHING,
        ),
        ("report due by monday", "report", "2027-01-11", NOTHING),
        ("report next friday", "report", "2027-01-15", NOTHING),
        ("report next monday", "report", "2027-01-11", NOTHING),
        ("gym wednesday", "gym", "2027-01-13", NOTHING),
        (
            "water plants in 3 days",
            "water plants",
            "2027-01-09",
            NOTHING,
        ),
        (
            "water plants in two weeks",
            "water plants",
            "2027-01-20",
            NOTHING,
        ),
        ("renew in a month", "renew", "2027-02-06", NOTHING),
        ("pay rent 31 january", "pay rent", "2027-01-31", NOTHING),
        (
            "pay rent on January 31st",
            "pay rent",
            "2027-01-31",
            NOTHING,
        ),
        ("pay rent 2 jan", "pay rent", "2028-01-02", NOTHING),
        ("pay rent 1 march 2028", "pay rent", "2028-03-01", NOTHING),
        ("leap 29 february", "leap", "2028-02-29", NOTHING),
        ("pay rent on the 15th", "pay rent", "2027-01-15", NOTHING),
        ("pay rent on the 5th", "pay rent", "2027-02-05", NOTHING),
        ("pay rent 2027-02-01", "pay rent", "2027-02-01", NOTHING),
        ("pay rent 31/12/2027", "pay rent", "2027-12-31", NOTHING),
        ("standup 11:00", "standup", "2027-01-06 11:00", NOTHING),
        ("standup 9:00", "standup", "2027-01-07 09:00", NOTHING),
    ]);
}

#[test]
fn danish_dates_and_times_are_understood() {
    check(&[
        ("køb mælk i dag", "køb mælk", "2027-01-06", NOTHING),
        ("Køb mælk imorgen", "Køb mælk", "2027-01-07", NOTHING),
        ("køb mælk i overmorgen", "køb mælk", "2027-01-08", NOTHING),
        (
            "i morgen kl. 8 ring til mor",
            "ring til mor",
            "2027-01-07 08:00",
            NOTHING,
        ),
        (
            "ring til mor på fredag kl. 8.30",
            "ring til mor",
            "2027-01-08 08:30",
            NOTHING,
        ),
        (
            "ring til mor LØRDAG klokken 20",
            "ring til mor",
            "2027-01-09 20:00",
            NOTHING,
        ),
        ("rapport senest mandag", "rapport", "2027-01-11", NOTHING),
        ("rapport næste fredag", "rapport", "2027-01-15", NOTHING),
        (
            "vand planter om 3 dage",
            "vand planter",
            "2027-01-09",
            NOTHING,
        ),
        (
            "vand planter om en uge",
            "vand planter",
            "2027-01-13",
            NOTHING,
        ),
        ("syn om et år", "syn", "2028-01-06", NOTHING),
        (
            "betal husleje d. 31. januar",
            "betal husleje",
            "2027-01-31",
            NOTHING,
        ),
        (
            "betal husleje den 1. maj 2028",
            "betal husleje",
            "2028-05-01",
            NOTHING,
        ),
        (
            "betal husleje 1. okt",
            "betal husleje",
            "2027-10-01",
            NOTHING,
        ),
        (
            "betal husleje d. 15.",
            "betal husleje",
            "2027-01-15",
            NOTHING,
        ),
        (
            "betal husleje d. 24/12",
            "betal husleje",
            "2027-12-24",
            NOTHING,
        ),
        (
            "betal husleje 24.12.2027",
            "betal husleje",
            "2027-12-24",
            NOTHING,
        ),
    ]);
}

#[test]
fn english_repeats_are_understood() {
    check(&[
        (
            "take out bins every monday 8:00",
            "take out bins",
            "2027-01-11 08:00",
            "1 weeks Monday",
        ),
        (
            "gym every monday, wednesday and friday",
            "gym",
            "2027-01-06",
            "1 weeks Monday Wednesday Friday",
        ),
        (
            "gym every wednesday 9:00",
            "gym",
            "2027-01-13 09:00",
            "1 weeks Wednesday",
        ),
        (
            "bins every other tuesday",
            "bins",
            "2027-01-12",
            "2 weeks Tuesday",
        ),
        (
            "standup every weekday 9:15",
            "standup",
            "2027-01-07 09:15",
            "1 weeks Monday Tuesday Wednesday Thursday Friday",
        ),
        ("vitamins every day", "vitamins", "2027-01-06", "1 days"),
        ("plants every 3 days", "plants", "2027-01-06", "3 days"),
        (
            "plants every second week",
            "plants",
            "2027-01-06",
            "2 weeks Wednesday",
        ),
        (
            "plants every 2 weeks on monday",
            "plants",
            "2027-01-11",
            "2 weeks Monday",
        ),
        (
            "rent every month on the 1st",
            "rent",
            "2027-02-01",
            "1 months day 1",
        ),
        (
            "rent every 15th of the month",
            "rent",
            "2027-01-15",
            "1 months day 15",
        ),
        (
            "rent on the last day of every month",
            "rent",
            "2027-01-31",
            "1 months last day",
        ),
        (
            "filter every 3 months after completion",
            "filter",
            "2027-01-06",
            "3 Months after completion",
        ),
        (
            "birthday every 24 may",
            "birthday",
            "2027-05-24",
            "1 years 24/5",
        ),
        (
            "birthday every may 24",
            "birthday",
            "2027-05-24",
            "1 years 24/5",
        ),
        (
            "tax every year from 1 march",
            "tax",
            "2027-03-01",
            "1 years 1/3",
        ),
        (
            "bins every monday from 1 february",
            "bins",
            "2027-02-01",
            "1 weeks Monday",
        ),
        (
            "bins every tuesday from 1 february",
            "bins",
            "2027-02-02",
            "1 weeks Tuesday",
        ),
    ]);
}

#[test]
fn danish_repeats_are_understood() {
    check(&[
        (
            "tag skrald ud hver mandag kl. 8",
            "tag skrald ud",
            "2027-01-11 08:00",
            "1 weeks Monday",
        ),
        (
            "træning hver mandag, onsdag og fredag",
            "træning",
            "2027-01-06",
            "1 weeks Monday Wednesday Friday",
        ),
        (
            "skrald hver anden tirsdag",
            "skrald",
            "2027-01-12",
            "2 weeks Tuesday",
        ),
        (
            "standup hver hverdag kl 9.15",
            "standup",
            "2027-01-07 09:15",
            "1 weeks Monday Tuesday Wednesday Thursday Friday",
        ),
        ("vitaminer hver dag", "vitaminer", "2027-01-06", "1 days"),
        ("planter hver 3. dag", "planter", "2027-01-06", "3 days"),
        ("planter hver tredje dag", "planter", "2027-01-06", "3 days"),
        (
            "planter hver anden uge på mandag",
            "planter",
            "2027-01-11",
            "2 weeks Monday",
        ),
        ("syn hvert andet år", "syn", "2027-01-06", "2 years 6/1"),
        (
            "husleje den 1. i hver måned",
            "husleje",
            "2027-02-01",
            "1 months day 1",
        ),
        (
            "husleje hver d. 15.",
            "husleje",
            "2027-01-15",
            "1 months day 15",
        ),
        (
            "husleje sidste dag i hver måned",
            "husleje",
            "2027-01-31",
            "1 months last day",
        ),
        (
            "filter hver 3. måned efter udførelse",
            "filter",
            "2027-01-06",
            "3 Months after completion",
        ),
        (
            "fødselsdag hver 24. maj",
            "fødselsdag",
            "2027-05-24",
            "1 years 24/5",
        ),
        (
            "fødselsdag hvert år d. 24. maj",
            "fødselsdag",
            "2027-05-24",
            "1 years 24/5",
        ),
    ]);
}

#[test]
fn labels_and_priority_are_understood() {
    let labels = |proposal: &Proposal| -> Vec<String> {
        let labels = proposal.labels.iter();
        labels.map(|label| label.as_str().to_owned()).collect()
    };
    let bins = read("take out bins every monday 8:00 #home !high #Køkken, #HOME");
    assert_eq!(bins.title.as_str(), "take out bins");
    assert_eq!(labels(&bins), ["home", "Køkken"]);
    assert_eq!(bins.priority, Some(Priority::High));
    for (text, priority) in [
        ("ring !høj", Some(Priority::High)),
        ("ring !lav", Some(Priority::Low)),
        ("ring !low", Some(Priority::Low)),
        ("ring !normal", Some(Priority::Normal)),
        ("ring", None),
    ] {
        let proposal = read(text);
        assert_eq!(proposal.title.as_str(), "ring");
        assert_eq!(proposal.priority, priority, "{text}");
    }
}

#[test]
fn a_typed_label_finds_the_one_with_that_name() {
    let id = Uuid::from_u128(1).into();
    let mut board = Board::default();
    board.labels.insert(id, Title::new("To Buy").unwrap());
    for (typed, expected) in [("to-buy", Some(id)), ("TO_BUY", Some(id)), ("buy", None)] {
        assert_eq!(board.label_named(&Title::new(typed).unwrap()), expected);
    }
}

#[test]
fn what_is_not_understood_stays_in_the_title() {
    for text in [
        "Buy 1/2 kg flour",
        "Fix step 3 of 5",
        "Order part #1",
        "Read today's paper",
        "Pay 8.50 to Jan",
        "Meet on the 5th floor",
        "Mød op på den 5. etage",
        "Trip 8:00-9:00",
        "Alarm 25:00",
        "Party 31 february",
        "Man skal i skole",
        "Say hi in 0 days",
        "In 99999999 years",
        "In 65535 years",
        "Every 5000 days",
        "Every now and then",
        "Hver gang",
        "Sort 13pm at",
        "kl.",
        "on the",
        "hver d.",
    ] {
        let proposal = read(text);
        assert_eq!(proposal.title.as_str(), text);
        assert_eq!(due(&proposal), NOTHING, "{text}");
        assert_eq!(repeat(&proposal), NOTHING, "{text}");
        assert!(
            proposal.understood.is_empty() && proposal.labels.is_empty(),
            "{text}"
        );
    }
}

#[test]
fn a_second_date_time_repeat_or_priority_stays_in_the_title() {
    check(&[
        (
            "move friday dinner to saturday",
            "move dinner to saturday",
            "2027-01-08",
            NOTHING,
        ),
        (
            "flight 11:00 lands 13:00",
            "flight lands 13:00",
            "2027-01-06 11:00",
            NOTHING,
        ),
        (
            "gym every day every week",
            "gym every week",
            "2027-01-06",
            "1 days",
        ),
    ]);
    assert_eq!(read("ring !high !low").title.as_str(), "ring !low");
}

#[test]
fn a_task_always_has_a_title() {
    let proposal = read("friday 8:00 #home");
    assert_eq!(proposal.title.as_str(), "friday 8:00 #home");
    assert!(proposal.understood.is_empty() && proposal.labels.is_empty());
    assert_eq!(due(&proposal), NOTHING);
}

#[test]
fn the_reply_shows_which_words_were_used() {
    let proposal = read("take out  bins every monday, 8:00 #home");
    assert_eq!(proposal.understood, ["every monday,", "8:00", "#home"]);
}

#[test]
fn the_end_of_the_calendar_is_not_a_crash() {
    let last_evening = Date::MAX.at(23, 0, 0, 0);
    for text in [
        "a tomorrow",
        "a friday",
        "a next friday",
        "a 8:00",
        "a every monday 8:00",
        "a 1 january",
        "a on the 5th",
        "a every month",
        "a every last day of every month",
        "a in 3 days",
        "a every 1st",
        "a every 1 january",
    ] {
        read_at(last_evening, text);
    }
}

fn words() -> impl Strategy<Value = String> {
    let known = prop::sample::select(vec![
        "every",
        "hver",
        "hvert",
        "monday",
        "mandag",
        "and",
        "og",
        "at",
        "kl.",
        "8",
        "8:00",
        "8.30",
        "pm",
        "on",
        "the",
        "den",
        "d.",
        "5.",
        "5th",
        "24/12",
        "may",
        "maj",
        "2027",
        "in",
        "om",
        "3",
        "days",
        "uger",
        "next",
        "næste",
        "last",
        "sidste",
        "day",
        "dag",
        "of",
        "i",
        "month",
        "måned",
        "after",
        "completion",
        "#home",
        "!high",
        "today",
        "morgen",
        "other",
        "anden",
        "2027-02-30",
        "milk,",
        "Æble",
        "#",
        "!",
        ",",
    ]);
    let word = prop_oneof![4 => known.prop_map(str::to_owned), 1 => "\\PC{1,6}"];
    prop::collection::vec(word, 1..12).prop_map(|words| words.join(" "))
}

proptest! {
    #[test]
    fn no_word_is_ever_lost(text in words()) {
        prop_assume!(Title::new(&text).is_ok());
        let proposal = read(&text);
        let sorted = |text: &str| {
            let mut words: Vec<_> = text.split_whitespace().map(str::to_owned).collect();
            words.sort();
            words
        };
        let kept = format!("{} {}", proposal.title.as_str(), proposal.understood.join(" "));
        prop_assert_eq!(sorted(&kept), sorted(&text));
    }
}
