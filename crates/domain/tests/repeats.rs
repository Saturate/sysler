#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use common::*;
use domain::{Cadence, DayOfMonth, DayOfYear, Due, Every, RepeatRule, Unit, Weekdays};
use jiff::{Timestamp, ToSpan, civil::Weekday};
use proptest::prelude::*;

fn every(n: u16) -> Every {
    Every::new(n).unwrap()
}

fn from_due(n: u16, cadence: Cadence) -> RepeatRule {
    RepeatRule::FromDue {
        every: every(n),
        cadence,
    }
}

fn after_done(n: u16, unit: Unit) -> RepeatRule {
    RepeatRule::FromCompletion {
        every: every(n),
        unit,
    }
}

fn on(days: &[Weekday]) -> Cadence {
    Cadence::Weekly {
        days: Weekdays::new(days.iter().copied()).unwrap(),
    }
}

fn day(n: i8) -> Cadence {
    Cadence::MonthlyOn {
        day: DayOfMonth::new(n).unwrap(),
    }
}

fn next(rule: &RepeatRule, due: &Due, completed: &str) -> Due {
    rule.next_due(due, at(completed)).unwrap()
}

fn chain(rule: &RepeatRule, start: Due, count: usize) -> Vec<String> {
    let mut due = start;
    (0..count)
        .map(|_| {
            due = rule.next_due(&due, due.instant().unwrap()).unwrap();
            due.date.to_string()
        })
        .collect()
}

#[test]
fn monthly_on_the_31st_gives_february_28_then_march_31() {
    let dates = chain(&from_due(1, day(31)), all_day("2027-01-31"), 3);
    assert_eq!(dates, ["2027-02-28", "2027-03-31", "2027-04-30"]);
}

#[test]
fn monthly_on_the_31st_uses_february_29_in_a_leap_year() {
    let dates = chain(&from_due(1, day(31)), all_day("2028-01-31"), 2);
    assert_eq!(dates, ["2028-02-29", "2028-03-31"]);
}

#[test]
fn monthly_on_the_last_day_follows_the_month_length() {
    let dates = chain(
        &from_due(1, Cadence::MonthlyOnLastDay),
        all_day("2027-02-28"),
        3,
    );
    assert_eq!(dates, ["2027-03-31", "2027-04-30", "2027-05-31"]);
}

#[test]
fn repeat_keeps_local_time_across_daylight_saving() {
    let daily = from_due(1, Cadence::Daily);
    let spring = next(
        &daily,
        &due_at("2027-03-27", "08:00"),
        "2027-03-27T07:00:00Z",
    );
    assert_eq!(spring, due_at("2027-03-28", "08:00"));
    assert_eq!(spring.instant().unwrap(), at("2027-03-28T06:00:00Z"));

    let autumn = next(
        &daily,
        &due_at("2027-10-30", "08:00"),
        "2027-10-30T06:00:00Z",
    );
    assert_eq!(autumn, due_at("2027-10-31", "08:00"));
    assert_eq!(autumn.instant().unwrap(), at("2027-10-31T07:00:00Z"));
}

#[test]
fn a_time_skipped_by_daylight_saving_moves_once_and_then_returns() {
    let daily = from_due(1, Cadence::Daily);
    let skipped = next(
        &daily,
        &due_at("2027-03-27", "02:30"),
        "2027-03-27T02:00:00Z",
    );
    assert_eq!(skipped.instant().unwrap(), at("2027-03-28T01:30:00Z"));
    let after = next(&daily, &skipped, "2027-03-28T02:00:00Z");
    assert_eq!(after.instant().unwrap(), at("2027-03-29T00:30:00Z"));
}

#[test]
fn completing_after_several_missed_cycles_gives_a_future_date() {
    let due = all_day("2027-01-05");
    let late = "2027-02-10T12:00:00Z";
    assert_eq!(
        next(&from_due(1, on(&[Weekday::Tuesday])), &due, late),
        all_day("2027-02-16")
    );
    assert_eq!(
        next(&from_due(1, Cadence::Daily), &due, late),
        all_day("2027-02-11")
    );
    assert_eq!(
        next(&from_due(1, day(5)), &due, late),
        all_day("2027-03-05")
    );
}

#[test]
fn missed_cycles_keep_the_original_rhythm() {
    let due = all_day("2027-01-05");
    let every_other_tuesday = from_due(2, on(&[Weekday::Tuesday]));
    assert_eq!(
        next(&every_other_tuesday, &due, "2027-01-13T12:00:00Z"),
        all_day("2027-01-19")
    );
    assert_eq!(
        next(&every_other_tuesday, &due, "2027-01-20T12:00:00Z"),
        all_day("2027-02-02")
    );
    let every_third_day = from_due(3, Cadence::Daily);
    assert_eq!(
        next(&every_third_day, &due, "2027-01-09T12:00:00Z"),
        all_day("2027-01-11")
    );
}

#[test]
fn completing_early_does_not_repeat_the_same_date() {
    let fridays = from_due(1, on(&[Weekday::Friday]));
    assert_eq!(
        next(&fridays, &all_day("2027-01-08"), "2027-01-06T12:00:00Z"),
        all_day("2027-01-15")
    );
}

#[test]
fn an_overdue_timed_task_can_still_be_due_later_the_same_day() {
    let daily = from_due(1, Cadence::Daily);
    assert_eq!(
        next(
            &daily,
            &due_at("2027-01-01", "20:00"),
            "2027-01-05T09:00:00Z"
        ),
        due_at("2027-01-05", "20:00")
    );
    assert_eq!(
        next(
            &daily,
            &due_at("2027-01-01", "20:00"),
            "2027-01-05T19:00:00Z"
        ),
        due_at("2027-01-06", "20:00")
    );
}

#[test]
fn several_weekdays_come_in_order_and_skip_whole_weeks_between_cycles() {
    let rule = from_due(2, on(&[Weekday::Thursday, Weekday::Monday]));
    let dates = chain(&rule, all_day("2027-01-04"), 4);
    assert_eq!(
        dates,
        ["2027-01-07", "2027-01-18", "2027-01-21", "2027-02-01"]
    );
}

#[test]
fn weekly_repeat_starts_on_a_chosen_weekday() {
    let saturdays = from_due(1, on(&[Weekday::Saturday]));
    assert_eq!(
        saturdays.first_due(&all_day("2027-01-06")).unwrap(),
        all_day("2027-01-09")
    );
    assert_eq!(
        saturdays.first_due(&all_day("2027-01-09")).unwrap(),
        all_day("2027-01-09")
    );
}

#[test]
fn a_two_weekly_repeat_starts_on_the_first_chosen_weekday_not_two_weeks_later() {
    let mondays = from_due(2, on(&[Weekday::Monday]));
    assert_eq!(
        mondays.first_due(&all_day("2027-01-06")).unwrap(),
        all_day("2027-01-11")
    );
}

#[test]
fn a_monthly_repeat_starts_on_its_day() {
    assert_eq!(
        from_due(3, day(15))
            .first_due(&all_day("2027-01-20"))
            .unwrap(),
        all_day("2027-02-15")
    );
}

#[test]
fn yearly_on_february_29_falls_back_to_the_28th() {
    let leap_day = Cadence::YearlyOn(DayOfYear::new(2, 29).unwrap());
    let dates = chain(&from_due(1, leap_day), all_day("2028-02-29"), 4);
    assert_eq!(
        dates,
        ["2029-02-28", "2030-02-28", "2031-02-28", "2032-02-29"]
    );
}

#[test]
fn from_completion_counts_from_the_day_it_was_done() {
    let due = due_at("2027-01-05", "08:00");
    let done = "2027-01-20T12:00:00Z";
    assert_eq!(
        next(&after_done(10, Unit::Days), &due, done),
        due_at("2027-01-30", "08:00")
    );
    assert_eq!(
        next(&after_done(2, Unit::Weeks), &due, done),
        due_at("2027-02-03", "08:00")
    );
    assert_eq!(
        next(&after_done(3, Unit::Months), &due, done),
        due_at("2027-04-20", "08:00")
    );
    assert_eq!(
        next(&after_done(1, Unit::Years), &due, done),
        due_at("2028-01-20", "08:00")
    );
}

#[test]
fn the_day_it_was_done_is_the_local_day() {
    let just_after_midnight_in_copenhagen = "2027-01-05T23:30:00Z";
    assert_eq!(
        next(
            &after_done(1, Unit::Days),
            &all_day("2027-01-05"),
            just_after_midnight_in_copenhagen
        ),
        all_day("2027-01-07")
    );
}

#[test]
fn a_repeat_past_the_end_of_the_calendar_is_an_error() {
    let rule = from_due(1, Cadence::Daily);
    let completed = Timestamp::MAX;
    assert!(rule.next_due(&all_day("9999-12-31"), completed).is_err());
}

#[test]
fn a_due_date_at_either_end_of_the_calendar_never_panics() {
    let cadences = [
        Cadence::Daily,
        on(&[Weekday::Monday, Weekday::Sunday]),
        day(31),
        Cadence::MonthlyOnLastDay,
        Cadence::YearlyOn(DayOfYear::new(12, 31).unwrap()),
    ];
    for cadence in cadences {
        for date in ["-009999-01-01", "9999-12-31"] {
            for moment in [Timestamp::MIN, Timestamp::MAX] {
                for n in [1, 1000] {
                    let rule = from_due(n, cadence);
                    let _ = rule.first_due(&all_day(date));
                    let _ = rule.next_due(&all_day(date), moment);
                    let _ = rule.next_due(&due_at(date, "23:59"), moment);
                }
            }
        }
    }
}

#[test]
fn impossible_rules_cannot_be_built() {
    assert!(Every::new(0).is_none());
    assert!(Weekdays::new([]).is_none());
    assert!(DayOfMonth::new(0).is_none());
    assert!(DayOfMonth::new(32).is_none());
    assert!(DayOfYear::new(2, 30).is_none());
    assert!(DayOfYear::new(13, 1).is_none());
}

fn cadences() -> impl Strategy<Value = Cadence> {
    prop_oneof![
        Just(Cadence::Daily),
        prop::collection::vec(0_i8..7, 1..7).prop_map(|days| {
            Cadence::Weekly {
                days: Weekdays::new(
                    days.into_iter()
                        .map(|offset| Weekday::from_monday_zero_offset(offset).unwrap()),
                )
                .unwrap(),
            }
        }),
        (1_i8..=31).prop_map(day),
        Just(Cadence::MonthlyOnLastDay),
        (1_i8..=12, 1_i8..=28)
            .prop_map(|(month, day)| Cadence::YearlyOn(DayOfYear::new(month, day).unwrap())),
    ]
}

fn rules() -> impl Strategy<Value = RepeatRule> {
    let units = prop_oneof![
        Just(Unit::Days),
        Just(Unit::Weeks),
        Just(Unit::Months),
        Just(Unit::Years)
    ];
    prop_oneof![
        (1_u16..=60, cadences()).prop_map(|(n, cadence)| from_due(n, cadence)),
        (1_u16..=60, units).prop_map(|(n, unit)| after_done(n, unit)),
    ]
}

fn dues() -> impl Strategy<Value = Due> {
    (0_i64..20_000, prop::option::of((0_i8..24, 0_i8..60))).prop_map(|(days, time)| Due {
        date: "2000-01-01"
            .parse::<jiff::civil::Date>()
            .unwrap()
            .checked_add(days.days())
            .unwrap(),
        time: time.map(|(hour, minute)| jiff::civil::time(hour, minute, 0, 0)),
        zone: copenhagen(),
    })
}

fn completions() -> impl Strategy<Value = Timestamp> {
    (946_684_800_i64..2_840_140_800).prop_map(|second| Timestamp::from_second(second).unwrap())
}

proptest! {
    #[test]
    fn the_next_date_is_always_after_the_completion_date(
        rule in rules(), due in dues(), completed in completions(),
    ) {
        let next = rule.next_due(&due, completed).unwrap();
        prop_assert!(next.is_after(completed).unwrap());
        prop_assert_eq!(next.time, due.time);
    }

    #[test]
    fn a_repeat_from_the_due_date_moves_past_the_due_date(
        n in 1_u16..=60, cadence in cadences(), due in dues(), completed in completions(),
    ) {
        let next = from_due(n, cadence).next_due(&due, completed).unwrap();
        prop_assert!(next.date > due.date);
    }

    #[test]
    fn missing_cycles_lands_on_a_date_the_unbroken_series_also_has(
        n in 1_u16..=6, cadence in cadences(), due in dues(), late_days in 0_i64..400,
    ) {
        let rule = from_due(n, cadence);
        let start = rule.first_due(&due).unwrap();
        let completed = start.instant().unwrap()
            .checked_add(jiff::SignedDuration::from_hours(24 * late_days)).unwrap();
        let next = rule.next_due(&start, completed).unwrap();
        let mut step = start;
        while step.date < next.date {
            step = rule.next_due(&step, step.instant().unwrap()).unwrap();
        }
        prop_assert_eq!(step.date, next.date);
    }
}
