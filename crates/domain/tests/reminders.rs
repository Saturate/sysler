#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use common::*;
use domain::{
    Action, AppliesTo, Conflict, Due, Every, Field, MinutesBefore, NagInterval, Notice, NoticeKind,
    Project, Refusal, RemindWhenUnassigned, Reminded, Reminder, ReminderSettings, RepeatRule, Role,
    State, Task, Unit, UserId,
};
use jiff::civil::time;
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
    task.notice(&ReminderSettings::default(), last, at(now))
        .map(|notice| notice.kind)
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
        task.notice(
            &ReminderSettings::default(),
            None,
            at("2027-01-05T06:30:00Z")
        ),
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

fn who(seen: RemindWhenUnassigned, to: RemindWhenUnassigned) -> Action {
    Action::SetUnassignedReminders {
        project: project_id(1),
        remind: edit(seen, to),
    }
}

fn project(state: &State) -> Project {
    let view = state.viewed_by(allan());
    view.project(project_id(1)).unwrap().clone()
}

#[test]
fn each_project_chooses_who_is_reminded_when_nobody_is_assigned() {
    use RemindWhenUnassigned::{Everyone, Nobody, WhoeverSetIt};
    let mut state = reminded_task(all_day("2027-01-05"), reminder(0, None));
    let by_partner = submission(10, partner(), set_reminder(Some(reminder(5, None))));
    state.apply(by_partner).unwrap();
    let people = |state: &State| project(state).people_to_remind(&task(state));
    assert_eq!(people(&state), [allan(), partner()]);
    submit(&mut state, 11, who(Everyone, WhoeverSetIt)).unwrap();
    assert_eq!(people(&state), [partner()]);
    submit(&mut state, 12, who(WhoeverSetIt, Nobody)).unwrap();
    assert_eq!(people(&state), []);

    let assign = Action::SetAssignee {
        task: task_id(1),
        user: allan(),
        assigned: true,
    };
    submit(&mut state, 13, assign).unwrap();
    assert_eq!(people(&state), [allan()]);
}

#[test]
fn everyone_is_reminded_when_whoever_set_the_reminder_has_left() {
    let mut state = reminded_task(all_day("2027-01-05"), reminder(0, None));
    let by_partner = submission(10, partner(), set_reminder(Some(reminder(5, None))));
    state.apply(by_partner).unwrap();
    let whoever = who(
        RemindWhenUnassigned::Everyone,
        RemindWhenUnassigned::WhoeverSetIt,
    );
    submit(&mut state, 11, whoever).unwrap();
    let remove = Action::RemoveMember {
        project: project_id(1),
        user: partner(),
    };
    submit(&mut state, 12, remove).unwrap();
    assert_eq!(project(&state).people_to_remind(&task(&state)), [allan()]);
}

#[test]
fn undoing_a_reminder_change_gives_it_back_to_whoever_set_it_before() {
    let mut state = reminded_task(all_day("2027-01-05"), reminder(0, None));
    let before = task(&state);
    assert_eq!(before.reminder_set_by, Some(allan()));
    let by_partner = submission(10, partner(), set_reminder(Some(reminder(5, None))));
    state.apply(by_partner).unwrap();
    assert_eq!(task(&state).reminder_set_by, Some(partner()));
    let undo = Action::Undo {
        action: action_id(10),
    };
    state.apply(submission(11, partner(), undo)).unwrap();
    assert_eq!(task(&state), before);
    submit(&mut state, 12, set_reminder(None)).unwrap();
    assert_eq!(task(&state).reminder_set_by, None);
}

#[test]
fn each_project_chooses_when_whole_day_tasks_remind() {
    let whole_day = task(&reminded_task(all_day("2027-01-05"), reminder(30, None)));
    let timed = task(&reminded_task(
        due_at("2027-01-05", "08:00"),
        reminder(30, None),
    ));
    let evening = ReminderSettings {
        whole_day_tasks_at: time(17, 0, 0, 0),
        ..ReminderSettings::default()
    };
    assert_eq!(
        whole_day.notice(&evening, None, at("2027-01-05T15:29:59Z")),
        None
    );
    assert!(
        whole_day
            .notice(&evening, None, at("2027-01-05T15:30:00Z"))
            .is_some()
    );
    assert!(
        timed
            .notice(&evening, None, at("2027-01-05T06:30:00Z"))
            .is_some()
    );
}

#[test]
fn changing_the_whole_day_time_does_not_remind_again_about_the_same_day() {
    let whole_day = |date, before| task(&reminded_task(all_day(date), reminder(before, None)));
    let last = sent("2027-01-04T08:00:00Z", "2027-01-04T08:00:00Z");
    for hour in [7, 17] {
        let settings = ReminderSettings {
            whole_day_tasks_at: time(hour, 0, 0, 0),
            ..ReminderSettings::default()
        };
        let evening = at("2027-01-05T20:00:00Z");
        let same_day = whole_day("2027-01-04", 0);
        assert_eq!(same_day.notice(&settings, last, evening), None, "{hour}");
        let day_before = whole_day("2027-01-05", 24 * 60);
        assert_eq!(day_before.notice(&settings, last, evening), None, "{hour}");
        let moved = whole_day("2027-01-05", 0);
        assert!(moved.notice(&settings, last, evening).is_some(), "{hour}");
    }
}

#[test]
fn reminder_settings_report_when_they_replace_a_newer_choice() {
    use RemindWhenUnassigned::{Everyone, Nobody, WhoeverSetIt};
    let mut state = home();
    let overwrote = |field| [Conflict::Overwrote { field }];
    let first = submit(&mut state, 10, who(Everyone, Nobody)).unwrap();
    assert_eq!(first.conflicts, []);
    let second = submit(&mut state, 11, who(Everyone, WhoeverSetIt)).unwrap();
    assert_eq!(second.conflicts, overwrote(Field::UnassignedReminders));
    let at_hour = |seen, to| Action::SetWholeDayReminderTime {
        project: project_id(1),
        time: edit(time(seen, 0, 0, 0), time(to, 0, 0, 0)),
    };
    let first = submit(&mut state, 12, at_hour(9, 17)).unwrap();
    assert_eq!(first.conflicts, []);
    let second = submit(&mut state, 13, at_hour(9, 8)).unwrap();
    assert_eq!(second.conflicts, overwrote(Field::WholeDayReminderTime));
    let expected = ReminderSettings {
        when_unassigned: WhoeverSetIt,
        whole_day_tasks_at: time(8, 0, 0, 0),
    };
    assert_eq!(project(&state).reminders, expected);
}

#[test]
fn projects_and_tasks_saved_before_reminder_settings_can_still_be_read() {
    let state = reminded_task(all_day("2027-01-05"), reminder(0, None));
    let mut old = serde_json::to_value(project(&state)).unwrap();
    old.as_object_mut().unwrap().remove("reminders").unwrap();
    let read: Project = serde_json::from_value(old).unwrap();
    assert_eq!(read, project(&state));
    let mut old = serde_json::to_value(task(&state)).unwrap();
    old.as_object_mut()
        .unwrap()
        .remove("reminder_set_by")
        .unwrap();
    let read: Task = serde_json::from_value(old).unwrap();
    assert_eq!(read.reminder_set_by, None);
    let after_migration: ReminderSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(after_migration, ReminderSettings::default());
}

#[test]
fn intervals_outside_the_limits_are_refused() {
    for (minutes_before, nag) in [("40321", "5"), ("0", "4"), ("0", "1441"), ("-1", "5")] {
        let json = format!(r#"{{"minutes_before":{minutes_before},"nag_every_minutes":{nag}}}"#);
        assert!(serde_json::from_str::<Reminder>(&json).is_err(), "{json}");
    }
}
