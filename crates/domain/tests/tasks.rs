#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use common::*;
use domain::{
    Action, AppliesTo, Conflict, Field, Priority, Refusal, State, Status, Swap, TaskChangeKind,
    TaskEdit, Title, UserId,
};
use uuid::Uuid;

fn create(task: u128, text: &str) -> Action {
    Action::CreateTask {
        project: project_id(1),
        task: task_id(task),
        title: title(text),
    }
}

fn rename(seen: &str, to: &str) -> Action {
    Action::SetTitle {
        task: task_id(1),
        title: edit(title(seen), title(to)),
    }
}

fn with_task() -> State {
    let mut state = home();
    submit(&mut state, 1, create(1, "Water plants")).unwrap();
    state
}

#[test]
fn a_new_task_is_open_with_no_due_date() {
    let state = with_task();
    let task = state.viewed_by(allan()).task(task_id(1)).unwrap();
    assert_eq!(task.title, title("Water plants"));
    assert_eq!(task.status, Status::Open);
    assert_eq!(task.due, None);
}

#[test]
fn resent_create_makes_one_task() {
    let mut state = home();
    let first = submit(&mut state, 1, create(1, "Water plants"));
    let resent = submit(&mut state, 1, create(1, "Water plants"));
    assert!(first.is_ok());
    assert_eq!(first, resent);
    assert_eq!(state.viewed_by(allan()).tasks().count(), 1);
}

#[test]
fn resending_an_old_edit_does_not_undo_a_newer_one() {
    let mut state = with_task();
    submit(&mut state, 2, rename("Water plants", "Water the plants")).unwrap();
    submit(
        &mut state,
        3,
        rename("Water the plants", "Water the cactus"),
    )
    .unwrap();
    submit(&mut state, 2, rename("Water plants", "Water the plants")).unwrap();
    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().title,
        title("Water the cactus")
    );
}

#[test]
fn an_action_id_cannot_be_reused_for_something_else() {
    let mut state = with_task();
    assert_eq!(
        submit(&mut state, 1, create(2, "Other")),
        Err(Refusal::ActionIdReused)
    );
}

#[test]
fn another_person_cannot_read_a_result_by_replaying_its_action_id() {
    let mut state = with_task();
    let stranger = UserId::from(Uuid::from_u128(99));
    let replay = submission(1, stranger, create(1, "Water plants"));
    assert_eq!(state.apply(replay), Err(Refusal::ActionIdReused));
}

#[test]
fn a_task_id_cannot_be_taken_twice() {
    let mut state = with_task();
    assert_eq!(
        submit(&mut state, 2, create(1, "Other")),
        Err(Refusal::IdTaken)
    );
    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().title,
        title("Water plants")
    );
}

#[test]
fn changes_to_different_fields_are_both_kept() {
    let mut state = with_task();
    submit(&mut state, 2, rename("Water plants", "Water the cactus")).unwrap();
    let outcome = submit(
        &mut state,
        3,
        Action::SetDue {
            task: task_id(1),
            due: edit(None, Some(all_day("2027-01-08"))),
            applies_to: AppliesTo::ThisOccurrence,
        },
    )
    .unwrap();
    let task = state.viewed_by(allan()).task(task_id(1)).unwrap();
    assert_eq!(task.title, title("Water the cactus"));
    assert_eq!(task.due, Some(all_day("2027-01-08")));
    assert!(outcome.conflicts.is_empty());
}

#[test]
fn the_last_edit_to_a_field_wins_and_history_keeps_the_old_value() {
    let mut state = with_task();
    submit(&mut state, 2, rename("Water plants", "Water the cactus")).unwrap();
    let outcome = submit(&mut state, 3, rename("Water plants", "Water the ferns")).unwrap();

    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().title,
        title("Water the ferns")
    );
    assert_eq!(
        outcome.conflicts,
        [Conflict::Overwrote {
            field: Field::Title
        }]
    );

    let last = state.viewed_by(allan()).history(task_id(1)).last().unwrap();
    assert_eq!(last.submission.actor, allan());
    assert_eq!(
        last.change.kind,
        TaskChangeKind::Edited(TaskEdit::Title(Swap {
            from: title("Water the cactus"),
            to: title("Water the ferns"),
        }))
    );
}

#[test]
fn identical_concurrent_edits_show_no_conflict() {
    let mut state = with_task();
    submit(&mut state, 2, rename("Water plants", "Water the cactus")).unwrap();
    let outcome = submit(&mut state, 3, rename("Water plants", "Water the cactus")).unwrap();
    assert!(outcome.conflicts.is_empty());
    assert!(outcome.changes.is_empty());
}

#[test]
fn completing_records_who_and_when() {
    let mut state = with_task();
    let complete = Action::CompleteTask {
        task: task_id(1),
        completed_at: at("2027-01-05T09:00:00Z"),
    };
    submit(&mut state, 2, complete).unwrap();
    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().status,
        Status::Done {
            at: at("2027-01-05T09:00:00Z"),
            by: allan(),
        }
    );
}

#[test]
fn a_phone_with_a_fast_clock_cannot_complete_in_the_future() {
    let mut state = with_task();
    let complete = Action::CompleteTask {
        task: task_id(1),
        completed_at: at("2030-01-01T00:00:00Z"),
    };
    submit(&mut state, 2, complete).unwrap();
    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().status,
        Status::Done {
            at: at(NOON),
            by: allan(),
        }
    );
}

#[test]
fn completing_twice_keeps_the_first_completion() {
    let mut state = with_task();
    for (id, hour) in [(2, "09"), (3, "10")] {
        let complete = Action::CompleteTask {
            task: task_id(1),
            completed_at: at(&format!("2027-01-05T{hour}:00:00Z")),
        };
        assert!(
            submit(&mut state, id, complete)
                .unwrap()
                .conflicts
                .is_empty()
        );
    }
    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().status,
        Status::Done {
            at: at("2027-01-05T09:00:00Z"),
            by: allan(),
        }
    );
}

#[test]
fn a_completed_task_can_be_reopened() {
    let mut state = with_task();
    let complete = Action::CompleteTask {
        task: task_id(1),
        completed_at: at(NOON),
    };
    submit(&mut state, 2, complete).unwrap();
    submit(&mut state, 3, Action::ReopenTask { task: task_id(1) }).unwrap();
    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().status,
        Status::Open
    );
}

#[test]
fn priority_can_be_set() {
    let mut state = with_task();
    let urgent = Action::SetPriority {
        task: task_id(1),
        priority: edit(Priority::Normal, Priority::High),
    };
    submit(&mut state, 2, urgent).unwrap();
    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().priority,
        Priority::High
    );
}

#[test]
fn a_refused_action_changes_nothing_and_can_be_sent_again() {
    let mut state = home();
    let early = rename("Water plants", "Water the cactus");
    assert_eq!(submit(&mut state, 2, early.clone()), Err(Refusal::NotFound));
    submit(&mut state, 1, create(1, "Water plants")).unwrap();
    assert!(submit(&mut state, 2, early).is_ok());
}

#[test]
fn titles_are_trimmed_and_never_blank_or_huge() {
    assert_eq!(Title::new("  Milk ").unwrap().as_str(), "Milk");
    assert!(Title::new(" \n ").is_err());
    assert!(Title::new(&"æ".repeat(Title::MAX_CHARS)).is_ok());
    assert!(Title::new(&"æ".repeat(Title::MAX_CHARS + 1)).is_err());
}
