#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use common::*;
use domain::{
    Action, AppliesTo, Due, Every, MinutesBefore, NagInterval, Notice, NoticeKind, Refusal,
    Reminded, Reminder, RepeatRule, Role, State, Task, Unit, UserId,
};
use uuid::Uuid;

fn reminder(minutes_before: u16, nag_every: Option<u16>) -> Reminder {
    Reminder {
        minutes_before: MinutesBefore::new(minutes_before).unwrap(),
        nag_every_minutes: nag_every.map(|minutes| NagInterval::new(minutes).unwrap()),
    }
}

fn set_due(due: Option<Due>) -> Action {
    Action::SetDue {
        task: task_id(1),
        due: edit(None, due),
        applies_to: AppliesTo::ThisOccurrence,
    }
}

fn set_reminder(to: Option<Reminder>) -> Action {
    Action::SetReminder {
        task: task_id(1),
        reminder: edit(None, to),
    }
}

fn reminded_task(due: Due, reminder: Reminder) -> State {
    let mut state = home();
    let create = Action::CreateTask {
        project: project_id(1),
        task: task_id(1),
        title: title("Take out the bins"),
    };
    submit(&mut state, 1, create).unwrap();
    submit(&mut state, 2, set_due(Some(due))).unwrap();
    submit(&mut state, 3, set_reminder(Some(reminder))).unwrap();
    state
}

fn task(state: &State) -> Task {
    state.viewed_by(allan()).task(task_id(1)).unwrap().clone()
}

fn kind_at(task: &Task, last: Option<Reminded>, now: &str) -> Option<NoticeKind> {
    task.notice(last, at(now)).map(|notice| notice.kind)
}

fn sent(about: &str, when: &str) -> Option<Reminded> {
    Some(Reminded {
        about: at(about),
        at: at(when),
    })
}

#[test]
fn a_reminder_comes_the_chosen_time_before_the_task_is_due() {
    let task = task(&reminded_task(
        due_at("2027-01-05", "08:00"),
        reminder(30, None),
    ));
    assert_eq!(kind_at(&task, None, "2027-01-05T06:29:59Z"), None);
    let expected = Notice {
        about: at("2027-01-05T06:30:00Z"),
        kind: NoticeKind::OnTime,
    };
    assert_eq!(
        task.notice(None, at("2027-01-05T06:30:00Z")),
        Some(expected)
    );
}

#[test]
fn a_task_for_the_whole_day_reminds_from_nine_in_the_morning_local_time() {
    let winter = task(&reminded_task(all_day("2027-01-05"), reminder(0, None)));
    assert_eq!(kind_at(&winter, None, "2027-01-05T07:59:59Z"), None);
    assert!(kind_at(&winter, None, "2027-01-05T08:00:00Z").is_some());
    let summer = task(&reminded_task(all_day("2027-07-05"), reminder(0, None)));
    assert!(kind_at(&summer, None, "2027-07-05T07:00:00Z").is_some());
}

#[test]
fn a_reminder_is_sent_once_and_marked_when_it_is_late() {
    let task = task(&reminded_task(
        due_at("2027-01-05", "08:00"),
        reminder(0, None),
    ));
    let on_time = kind_at(&task, None, "2027-01-05T07:05:00Z");
    assert_eq!(on_time, Some(NoticeKind::OnTime));
    let after_downtime = kind_at(&task, None, "2027-01-05T07:05:01Z");
    assert_eq!(after_downtime, Some(NoticeKind::Late));
    let last = sent("2027-01-05T07:00:00Z", "2027-01-05T07:00:00Z");
    assert_eq!(kind_at(&task, last, "2027-01-09T07:00:00Z"), None);
}

#[test]
fn nagging_repeats_at_its_interval_and_only_once_after_downtime() {
    let task = task(&reminded_task(
        due_at("2027-01-05", "08:00"),
        reminder(0, Some(10)),
    ));
    let last = sent("2027-01-05T07:00:00Z", "2027-01-05T07:00:00Z");
    assert_eq!(kind_at(&task, last, "2027-01-05T07:09:59Z"), None);
    let next = kind_at(&task, last, "2027-01-05T07:10:00Z");
    assert_eq!(next, Some(NoticeKind::Nag));
    let after_a_day = sent("2027-01-05T07:00:00Z", "2027-01-06T07:00:00Z");
    assert_eq!(kind_at(&task, after_a_day, "2027-01-06T07:00:15Z"), None);
}

#[test]
fn completing_deleting_or_losing_the_date_cancels_and_moving_reminds_again() {
    let start = || reminded_task(due_at("2027-01-05", "08:00"), reminder(0, Some(10)));
    let late = "2027-01-09T12:00:00Z";
    assert!(kind_at(&task(&start()), None, late).is_some());

    let complete = Action::CompleteTask {
        task: task_id(1),
        completed_at: at(NOON),
    };
    let remove = set_reminder(None);
    for cancelling in [complete, set_due(None), remove] {
        let mut state = start();
        submit(&mut state, 9, cancelling.clone()).unwrap();
        assert_eq!(kind_at(&task(&state), None, late), None, "{cancelling:?}");
    }
    let mut trashed = start();
    submit(&mut trashed, 9, Action::DeleteTask { task: task_id(1) }).unwrap();
    let trashed = trashed.viewed_by(allan()).trash().next().unwrap().clone();
    assert_eq!(kind_at(&trashed, None, late), None);

    let mut moved = start();
    submit(&mut moved, 9, set_due(Some(due_at("2027-01-08", "08:00")))).unwrap();
    let before_the_move = sent("2027-01-05T07:00:00Z", "2027-01-05T07:00:00Z");
    let moved = task(&moved);
    assert_eq!(
        kind_at(&moved, before_the_move, "2027-01-08T06:59:59Z"),
        None
    );
    let again = kind_at(&moved, before_the_move, "2027-01-08T07:00:00Z");
    assert_eq!(again, Some(NoticeKind::OnTime));
}

#[test]
fn the_next_occurrence_keeps_the_reminder() {
    let mut state = reminded_task(due_at("2027-01-05", "08:00"), reminder(15, None));
    let repeat = RepeatRule::FromCompletion {
        every: Every::new(3).unwrap(),
        unit: Unit::Months,
    };
    let repeat = Action::SetRepeat {
        task: task_id(1),
        repeat: edit(None, Some(repeat)),
    };
    submit(&mut state, 8, repeat).unwrap();
    let complete = Action::CompleteTask {
        task: task_id(1),
        completed_at: at(NOON),
    };
    submit(&mut state, 9, complete).unwrap();
    let view = state.viewed_by(allan());
    let next = view.tasks().find(|task| task.id != task_id(1)).unwrap();
    assert_eq!(next.reminder, Some(reminder(15, None)));
    assert!(kind_at(next, None, "2027-04-05T05:45:00Z").is_some());
}

#[test]
fn a_reminder_needs_a_due_date() {
    let mut state = reminded_task(all_day("2027-01-05"), reminder(0, None));
    submit(&mut state, 8, set_reminder(None)).unwrap();
    submit(&mut state, 9, set_due(None)).unwrap();
    let refused = submit(&mut state, 10, set_reminder(Some(reminder(0, None))));
    assert_eq!(refused, Err(Refusal::ReminderNeedsDueDate));
}

#[test]
fn assignees_are_reminded_or_everyone_who_can_do_the_task() {
    let viewer = UserId::from(Uuid::from_u128(3));
    let mut state = reminded_task(all_day("2027-01-05"), reminder(0, None));
    let member = |user, role| Action::SetMember {
        project: project_id(1),
        user,
        role,
    };
    submit(&mut state, 10, member(viewer, Role::Viewer)).unwrap();
    let people = |state: &State| {
        let view = state.viewed_by(allan());
        let project = view.project(project_id(1)).unwrap();
        project.people_to_remind(&task(state))
    };
    assert_eq!(people(&state), [allan(), partner()]);

    let assign = |user| Action::SetAssignee {
        task: task_id(1),
        user,
        assigned: true,
    };
    submit(&mut state, 11, assign(partner())).unwrap();
    assert_eq!(people(&state), [partner()]);

    let remove = Action::RemoveMember {
        project: project_id(1),
        user: partner(),
    };
    submit(&mut state, 12, remove).unwrap();
    assert_eq!(people(&state), [allan()]);

    let archive = Action::ArchiveProject {
        project: project_id(1),
        archived: true,
    };
    submit(&mut state, 13, archive).unwrap();
    assert_eq!(people(&state), []);
}

#[test]
fn intervals_outside_the_limits_are_refused() {
    for (minutes_before, nag) in [("40321", "5"), ("0", "4"), ("0", "1441"), ("-1", "5")] {
        let json = format!(r#"{{"minutes_before":{minutes_before},"nag_every_minutes":{nag}}}"#);
        assert!(serde_json::from_str::<Reminder>(&json).is_err(), "{json}");
    }
}
