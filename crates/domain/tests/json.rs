#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use common::*;
use domain::{Action, AppliesTo, Cadence, DayOfYear, Every, RepeatRule, Status, Weekdays, Zone};
use jiff::civil::Weekday;
use serde_json::{Value, from_value, json, to_value};

const TASK: &str = "00000000-0000-0000-0000-000000000001";

fn is_refused(action: Value) -> bool {
    from_value::<Action>(action).is_err()
}

fn repeat_with(repeat: Value) -> Value {
    json!({"type": "set_repeat", "task": TASK, "repeat": {"seen": null, "to": repeat}})
}

fn due_with(due: Value) -> Value {
    json!({
        "type": "set_due", "task": TASK, "applies_to": "this_occurrence",
        "due": {"seen": null, "to": due},
    })
}

#[test]
fn an_action_is_plain_readable_json() {
    let action = Action::SetDue {
        task: task_id(1),
        due: edit(None, Some(due_at("2027-01-08", "08:00"))),
        applies_to: AppliesTo::WholeSeries,
    };
    assert_eq!(
        to_value(action).unwrap(),
        json!({
            "type": "set_due",
            "task": TASK,
            "due": {
                "seen": null,
                "to": {"date": "2027-01-08", "time": "08:00:00", "zone": "Europe/Copenhagen"},
            },
            "applies_to": "whole_series",
        })
    );
}

#[test]
fn repeat_rules_are_plain_readable_json() {
    let every = Every::new(2).unwrap();
    let days = Weekdays::new([Weekday::Saturday, Weekday::Monday]).unwrap();
    let weekly = RepeatRule::FromDue {
        every,
        cadence: Cadence::Weekly { days },
    };
    let yearly = RepeatRule::FromDue {
        every,
        cadence: Cadence::YearlyOn(DayOfYear::new(2, 29).unwrap()),
    };
    assert_eq!(
        to_value(weekly).unwrap(),
        json!({
            "from": "due", "every": 2,
            "cadence": {"type": "weekly", "days": ["monday", "saturday"]},
        })
    );
    assert_eq!(
        to_value(yearly).unwrap(),
        json!({
            "from": "due", "every": 2,
            "cadence": {"type": "yearly_on", "month": 2, "day": 29},
        })
    );
    for rule in [weekly, yearly] {
        assert_eq!(
            from_value::<RepeatRule>(to_value(rule).unwrap()).unwrap(),
            rule
        );
    }
}

#[test]
fn a_status_says_who_finished_it() {
    let done = Status::Done {
        at: at(NOON),
        by: allan(),
    };
    assert_eq!(
        to_value(done).unwrap(),
        json!({"state": "done", "at": "2027-01-05T12:00:00Z", "by": TASK})
    );
}

#[test]
fn invalid_values_are_refused_while_reading() {
    let title =
        |text: &str| json!({"type": "create_task", "project": TASK, "task": TASK, "title": text});
    assert!(!is_refused(title("Milk")));
    assert!(is_refused(title("  ")));
    assert!(is_refused(title(&"x".repeat(501))));
    assert!(is_refused(title("null \0 character")));

    let monthly = |every: i64, day: i64| {
        repeat_with(json!({
            "from": "due", "every": every, "cadence": {"type": "monthly_on", "day": day},
        }))
    };
    assert!(!is_refused(monthly(1, 31)));
    assert!(is_refused(monthly(0, 31)));
    assert!(is_refused(monthly(1, 32)));
    let weekly = |days: Value| {
        repeat_with(json!({"from": "due", "every": 1, "cadence": {"type": "weekly", "days": days}}))
    };
    assert!(!is_refused(weekly(json!(["monday"]))));
    assert!(is_refused(weekly(json!([]))));
    let yearly = |month: i64, day: i64| {
        repeat_with(json!({
            "from": "due", "every": 1, "cadence": {"type": "yearly_on", "month": month, "day": day},
        }))
    };
    assert!(!is_refused(yearly(2, 29)));
    assert!(is_refused(yearly(2, 30)));

    let due = |zone: &str| due_with(json!({"date": "2027-01-08", "time": null, "zone": zone}));
    assert!(!is_refused(due("Europe/Copenhagen")));
    assert!(is_refused(due("Europe/Atlantis")));
}

#[test]
fn a_misspelled_field_is_refused_instead_of_ignored() {
    assert!(is_refused(
        json!({"type": "delete_task", "task": TASK, "colour": "red"})
    ));
    assert!(is_refused(json!({
        "type": "set_due", "task": TASK, "applies_to": "this_occurrence",
        "due": {"seen": null, "too": null},
    })));
}

#[test]
fn leaving_out_the_new_value_does_not_clear_the_old_one() {
    assert!(is_refused(json!({
        "type": "set_due", "task": TASK, "applies_to": "this_occurrence",
        "due": {"seen": null},
    })));
    assert!(is_refused(json!({
        "type": "set_repeat", "task": TASK, "repeat": {"seen": null},
    })));
    let move_item = json!({"type": "move_checklist_item", "task": TASK, "item": TASK});
    assert!(is_refused(move_item));
}

#[test]
fn time_zone_names_are_normalised() {
    assert_eq!(
        Zone::named("europe/copenhagen").unwrap().name(),
        "Europe/Copenhagen"
    );
    assert!(Zone::named("+01:00").is_err());
    assert!(Zone::named("Etc/Unknown").is_err());
}

#[test]
fn tasks_and_projects_stored_before_boards_existed_still_load() {
    let task = json!({
        "id": TASK, "project": TASK, "title": "Water plants",
        "notes": {"current": {"text": "", "written_by": [TASK]}, "others": []},
        "status": {"state": "open"}, "due": null, "repeat": null, "priority": "normal",
        "checklist": [], "trashed_at": null,
    });
    let task = from_value::<domain::Task>(task).unwrap();
    assert!(task.labels.is_empty() && task.assignees.is_empty());
    let project = json!({"id": TASK, "name": "Home", "archived": false, "members": {}});
    let project = from_value::<domain::Project>(project).unwrap();
    assert!(project.board.columns.is_empty());
}

#[test]
fn a_repeat_stored_before_turns_existed_still_loads() {
    let repeat = json!({
        "series": TASK,
        "rule": {"from": "completion", "every": 2, "unit": "weeks"},
        "scheduled": {"date": "2027-01-05", "time": null, "zone": "Europe/Copenhagen"},
    });
    let repeat = from_value::<domain::Repeat>(repeat).unwrap();
    assert_eq!(repeat.turns, None);
}

#[test]
fn turns_need_two_different_people_and_one_whose_turn_it_is() {
    const OTHER: &str = "00000000-0000-0000-0000-0000000000aa";
    let turns = |order: Value, now: &str| {
        json!({
            "type": "set_turns", "task": TASK,
            "turns": {"seen": null, "to": {"order": order, "now": now}},
        })
    };
    assert!(!is_refused(turns(json!([TASK, OTHER]), OTHER)));
    assert!(is_refused(turns(json!([TASK]), TASK)));
    assert!(is_refused(turns(json!([TASK, OTHER, TASK]), TASK)));
    assert!(is_refused(turns(
        json!([TASK, OTHER]),
        TASK.replace('1', "2").as_str()
    )));
    assert!(is_refused(
        json!({"type": "set_turns", "task": TASK, "turns": {"seen": null}})
    ));
}
