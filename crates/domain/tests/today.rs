#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use common::*;
use domain::{Action, AppliesTo, Due, Edit, State, UserId, Zone};
use jiff::civil::date;
use uuid::Uuid;

fn create(project: u128, task: u128, name: &str) -> Action {
    Action::CreateTask {
        project: project_id(project),
        task: task_id(task),
        title: title(name),
    }
}

fn due(task: u128, on: jiff::civil::Date, time: Option<&str>, zone: &str) -> Action {
    Action::SetDue {
        task: task_id(task),
        due: Edit {
            seen: None,
            to: Some(Due {
                date: on,
                time: time.map(|time| time.parse().unwrap()),
                zone: Zone::named(zone).unwrap(),
            }),
        },
        applies_to: AppliesTo::ThisOccurrence,
    }
}

fn whole_day(task: u128, day: i8) -> Action {
    due(task, date(2027, 1, day), None, "Europe/Copenhagen")
}

fn state_after(actions: impl IntoIterator<Item = Action>) -> State {
    let mut state = home();
    for (id, action) in (1..).zip(actions) {
        submit(&mut state, id, action).unwrap();
    }
    state
}

fn today(state: &State, user: UserId, zone: &str) -> (Vec<String>, Vec<String>) {
    let zone = Zone::named(zone).unwrap();
    let today = state.viewed_by(user).due_on(date(2027, 1, 5), &zone);
    let titles = |tasks: Vec<&domain::Task>| {
        tasks
            .into_iter()
            .map(|task| task.title.as_str().to_owned())
            .collect()
    };
    (titles(today.overdue), titles(today.due))
}

#[test]
fn today_has_what_is_due_and_what_is_overdue_oldest_first() {
    let state = state_after([
        create(1, 1, "Late"),
        whole_day(1, 4),
        create(1, 2, "Later still"),
        whole_day(2, 2),
        create(1, 3, "At noon"),
        due(3, date(2027, 1, 5), Some("12:00"), "Europe/Copenhagen"),
        create(1, 4, "Some time today"),
        whole_day(4, 5),
        create(1, 5, "Tomorrow"),
        whole_day(5, 6),
        create(1, 6, "Never"),
    ]);
    let (overdue, due) = today(&state, allan(), "Europe/Copenhagen");
    assert_eq!(overdue, ["Later still", "Late"]);
    assert_eq!(due, ["Some time today", "At noon"]);
}

#[test]
fn a_time_counts_on_the_viewers_day_and_a_whole_day_on_its_own_date() {
    let state = state_after([
        create(1, 1, "Late call"),
        due(1, date(2027, 1, 5), Some("23:30"), "America/New_York"),
        create(1, 2, "Pay rent"),
        due(2, date(2027, 1, 5), None, "America/New_York"),
    ]);
    let (_, due) = today(&state, allan(), "America/New_York");
    assert_eq!(due, ["Pay rent", "Late call"]);
    let (_, due) = today(&state, allan(), "Europe/Copenhagen");
    assert_eq!(due, ["Pay rent"]);
}

#[test]
fn today_leaves_out_what_is_done_deleted_archived_or_somebody_elses() {
    let assign = |task, user| Action::SetAssignee {
        task: task_id(task),
        user,
        assigned: true,
    };
    let state = state_after([
        create(1, 1, "Done"),
        whole_day(1, 5),
        Action::CompleteTask {
            task: task_id(1),
            completed_at: at("2027-01-05T08:00:00Z"),
        },
        create(1, 2, "Deleted"),
        whole_day(2, 5),
        Action::DeleteTask { task: task_id(2) },
        create(1, 3, "Partner's"),
        whole_day(3, 5),
        assign(3, partner()),
        create(1, 4, "Ours"),
        whole_day(4, 5),
        assign(4, partner()),
        assign(4, allan()),
        create(1, 5, "Nobody's"),
        whole_day(5, 5),
        Action::CreateProject {
            project: project_id(2),
            name: title("Old"),
        },
        create(2, 6, "Archived"),
        whole_day(6, 5),
        Action::ArchiveProject {
            project: project_id(2),
            archived: true,
        },
        Action::CreateProject {
            project: project_id(3),
            name: title("Private"),
        },
        create(3, 7, "Surprise"),
        whole_day(7, 5),
    ]);
    let (_, mine) = today(&state, allan(), "Europe/Copenhagen");
    assert_eq!(mine, ["Ours", "Nobody's", "Surprise"]);
    let (_, partners) = today(&state, partner(), "Europe/Copenhagen");
    assert_eq!(partners, ["Partner's", "Ours", "Nobody's"]);
    let (_, strangers) = today(
        &state,
        UserId::from(Uuid::from_u128(9)),
        "Europe/Copenhagen",
    );
    assert_eq!(strangers, [""; 0]);
}

#[test]
fn what_was_finished_today_stays_in_sight_until_midnight_where_the_viewer_is() {
    let complete = |task, completed: &str| Action::CompleteTask {
        task: task_id(task),
        completed_at: at(completed),
    };
    let state = state_after([
        create(1, 1, "Last"),
        complete(1, "2027-01-05T20:00:00Z"),
        create(1, 2, "First"),
        whole_day(2, 2),
        complete(2, "2027-01-04T23:30:00Z"),
        create(1, 3, "Yesterday"),
        whole_day(3, 5),
        complete(3, "2027-01-04T22:30:00Z"),
        create(1, 4, "Partner's"),
        Action::SetAssignee {
            task: task_id(4),
            user: partner(),
            assigned: true,
        },
        complete(4, "2027-01-05T08:00:00Z"),
        create(1, 5, "Open"),
    ]);
    let finished = |user, zone| {
        let zone = Zone::named(zone).unwrap();
        let today = state.viewed_by(user).due_on(date(2027, 1, 5), &zone);
        let titles = today.done.into_iter().map(|task| task.title.as_str());
        titles.map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(finished(allan(), "Europe/Copenhagen"), ["First", "Last"]);
    assert_eq!(
        finished(partner(), "Europe/Copenhagen"),
        ["First", "Partner's", "Last"]
    );
    assert_eq!(finished(allan(), "America/New_York"), ["Last"]);
}

#[test]
fn a_run_of_days_shows_each_day_as_that_day_does_itself() {
    let complete = |task, completed: &str| Action::CompleteTask {
        task: task_id(task),
        completed_at: at(completed),
    };
    let state = state_after([
        create(1, 1, "Before"),
        whole_day(1, 3),
        create(1, 2, "First day"),
        whole_day(2, 4),
        create(1, 3, "Late in New York"),
        due(3, date(2027, 1, 5), Some("23:00"), "America/New_York"),
        create(1, 4, "Finished early"),
        whole_day(4, 9),
        complete(4, "2027-01-05T08:00:00Z"),
        create(1, 5, "Last day"),
        whole_day(5, 7),
        create(1, 6, "After"),
        whole_day(6, 8),
        create(1, 7, "No date"),
    ]);
    let zone = Zone::named("Europe/Copenhagen").unwrap();
    let view = state.viewed_by(allan());
    let days = view.days(date(2027, 1, 4), date(2027, 1, 7), &zone);
    let titles = |tasks: &[&domain::Task]| {
        let titles = tasks.iter().map(|task| task.title.as_str().to_owned());
        titles.collect::<Vec<_>>()
    };
    let shown: Vec<_> = days
        .iter()
        .map(|(day, tasks)| (day.day(), titles(&tasks.due), titles(&tasks.done)))
        .collect();
    let named = |title: &str| vec![title.to_owned()];
    assert_eq!(
        shown,
        [
            (4, named("First day"), vec![]),
            (5, vec![], named("Finished early")),
            (6, named("Late in New York"), vec![]),
            (7, named("Last day"), vec![]),
        ]
    );
    for (day, tasks) in days {
        let alone = view.due_on(day, &zone);
        assert_eq!(titles(&tasks.due), titles(&alone.due));
        assert_eq!(titles(&tasks.done), titles(&alone.done));
    }
}
