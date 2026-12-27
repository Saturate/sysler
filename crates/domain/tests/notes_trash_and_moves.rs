#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeSet;

use common::*;
use domain::{
    Action, AppliesTo, Cadence, Conflict, Every, Field, Refusal, RepeatRule, Role, State, Task,
    UserId,
};
use jiff::SignedDuration;
use uuid::Uuid;

fn with_task() -> State {
    let mut state = home();
    let create = Action::CreateTask {
        project: project_id(1),
        task: task_id(1),
        title: title("Plan holiday"),
    };
    submit(&mut state, 1, create).unwrap();
    state
}

fn write(based_on: u128, text: &str) -> Action {
    Action::EditNotes {
        task: task_id(1),
        based_on: action_id(based_on),
        text: notes(text),
    }
}

fn resolve(versions: &[u128], text: &str) -> Action {
    Action::ResolveNotes {
        task: task_id(1),
        resolves: versions.iter().copied().map(action_id).collect(),
        text: notes(text),
    }
}

fn delete() -> Action {
    Action::DeleteTask { task: task_id(1) }
}

fn restore() -> Action {
    Action::RestoreTask { task: task_id(1) }
}

fn move_to(seen: u128, to: u128) -> Action {
    Action::MoveTask {
        task: task_id(1),
        project: edit(project_id(seen), project_id(to)),
    }
}

fn task(state: &State) -> &Task {
    state.viewed_by(allan()).task(task_id(1)).unwrap()
}

fn all_notes(state: &State) -> Vec<&str> {
    let notes = &task(state).notes;
    std::iter::once(&notes.current)
        .chain(&notes.others)
        .map(|version| version.text.as_str())
        .collect()
}

fn add_project(state: &mut State, id: u128, owner: UserId) {
    let create = Action::CreateProject {
        project: project_id(id),
        name: title("Other"),
    };
    state.apply(submission(2000 + id, owner, create)).unwrap();
}

#[test]
fn a_stale_notes_edit_keeps_both_versions() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    let outcome = submit(&mut state, 3, write(1, "Norway")).unwrap();
    assert_eq!(all_notes(&state), ["Italy", "Norway"]);
    assert_eq!(outcome.conflicts, [Conflict::KeptBothNotes]);
}

#[test]
fn notes_edits_that_follow_each_other_do_not_conflict() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    let outcome = submit(&mut state, 3, write(2, "Italy in May")).unwrap();
    assert_eq!(all_notes(&state), ["Italy in May"]);
    assert!(outcome.conflicts.is_empty());
}

#[test]
fn identical_concurrent_notes_show_no_conflict() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    let outcome = submit(&mut state, 3, write(1, "Italy")).unwrap();
    assert!(outcome.conflicts.is_empty());
    submit(&mut state, 4, write(3, "Italy in May")).unwrap();
    assert_eq!(all_notes(&state), ["Italy in May"]);
}

#[test]
fn several_offline_edits_leave_one_extra_version_not_one_each() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    submit(&mut state, 3, write(1, "Norway")).unwrap();
    let outcome = submit(&mut state, 4, write(3, "Norway by train")).unwrap();
    assert_eq!(all_notes(&state), ["Italy", "Norway by train"]);
    assert!(outcome.conflicts.is_empty());
}

#[test]
fn both_versions_can_be_merged_into_one() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    submit(&mut state, 3, write(1, "Norway")).unwrap();
    submit(&mut state, 4, resolve(&[2, 3], "Italy, then Norway")).unwrap();
    assert_eq!(all_notes(&state), ["Italy, then Norway"]);
}

#[test]
fn merging_does_not_remove_a_version_the_person_never_saw() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    submit(&mut state, 3, write(1, "Norway")).unwrap();
    submit(&mut state, 4, write(2, "Italy in May")).unwrap();
    let outcome = submit(&mut state, 5, resolve(&[2, 3], "Italy, then Norway")).unwrap();
    assert_eq!(outcome.conflicts, [Conflict::KeptBothNotes]);
    assert_eq!(all_notes(&state), ["Italy in May", "Italy, then Norway"]);
}

#[test]
fn identical_concurrent_merges_show_no_conflict() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    submit(&mut state, 3, write(1, "Norway")).unwrap();
    submit(&mut state, 4, resolve(&[2, 3], "Both")).unwrap();
    let outcome = submit(&mut state, 5, resolve(&[2, 3], "Both")).unwrap();
    assert_eq!(all_notes(&state), ["Both"]);
    assert!(outcome.conflicts.is_empty());
}

#[test]
fn a_deleted_task_leaves_the_list_and_can_be_restored_as_it_was() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    let before = task(&state).clone();
    submit(&mut state, 3, delete()).unwrap();
    assert_eq!(state.viewed_by(allan()).tasks().count(), 0);
    assert_eq!(state.viewed_by(allan()).trash().count(), 1);
    submit(&mut state, 4, restore()).unwrap();
    assert_eq!(*task(&state), before);
}

#[test]
fn a_stale_client_cannot_bring_back_a_deleted_task() {
    let mut state = with_task();
    submit(&mut state, 2, delete()).unwrap();
    let rename = Action::SetTitle {
        task: task_id(1),
        title: edit(title("Plan holiday"), title("Plan summer")),
    };
    assert_eq!(submit(&mut state, 3, rename), Err(Refusal::TaskInTrash));
    let create_again = Action::CreateTask {
        project: project_id(1),
        task: task_id(1),
        title: title("Plan holiday"),
    };
    assert_eq!(submit(&mut state, 4, create_again), Err(Refusal::IdTaken));
    assert_eq!(state.viewed_by(allan()).tasks().count(), 0);
}

#[test]
fn a_stale_client_cannot_roll_back_newer_data() {
    let mut state = with_task();
    let old_queue = [
        (2, write(1, "Italy")),
        (
            3,
            Action::SetDue {
                task: task_id(1),
                due: edit(None, Some(all_day("2027-05-01"))),
                applies_to: AppliesTo::ThisOccurrence,
            },
        ),
    ];
    for (id, action) in old_queue.clone() {
        submit(&mut state, id, action).unwrap();
    }
    submit(&mut state, 4, write(2, "Norway")).unwrap();
    let newer_due = Action::SetDue {
        task: task_id(1),
        due: edit(Some(all_day("2027-05-01")), Some(all_day("2027-06-01"))),
        applies_to: AppliesTo::ThisOccurrence,
    };
    submit(&mut state, 5, newer_due).unwrap();
    let newest = task(&state).clone();
    for (id, action) in old_queue {
        submit(&mut state, id, action).unwrap();
    }
    assert_eq!(*task(&state), newest);
}

#[test]
fn the_trash_keeps_a_task_for_30_days() {
    let day = |days: i64| {
        at(NOON)
            .checked_add(SignedDuration::from_hours(24 * days))
            .unwrap()
    };
    let restore_on = |days: i64| {
        let mut state = with_task();
        submit(&mut state, 2, delete()).unwrap();
        let mut late = submission(3, allan(), restore());
        late.at = day(days);
        state.apply(late)
    };
    assert!(restore_on(30).is_ok());
    assert_eq!(restore_on(31), Err(Refusal::NotFound));
}

#[test]
fn deleting_can_be_undone() {
    let mut state = with_task();
    let before = task(&state).clone();
    submit(&mut state, 2, delete()).unwrap();
    let undo = Action::Undo {
        action: action_id(2),
    };
    submit(&mut state, 3, undo).unwrap();
    assert_eq!(*task(&state), before);
}

#[test]
fn an_older_action_cannot_be_undone_while_the_task_is_in_the_trash() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    submit(&mut state, 3, delete()).unwrap();
    let undo = Action::Undo {
        action: action_id(2),
    };
    assert_eq!(submit(&mut state, 4, undo), Err(Refusal::TaskInTrash));
}

#[test]
fn deleting_a_repeating_task_stops_it_until_it_is_restored() {
    let mut state = with_task();
    let due = Action::SetDue {
        task: task_id(1),
        due: edit(None, Some(all_day("2027-01-05"))),
        applies_to: AppliesTo::ThisOccurrence,
    };
    let daily = RepeatRule::FromDue {
        every: Every::new(1).unwrap(),
        cadence: Cadence::Daily,
    };
    let repeat = Action::SetRepeat {
        task: task_id(1),
        repeat: edit(None, Some(daily)),
    };
    submit(&mut state, 2, due).unwrap();
    submit(&mut state, 3, repeat).unwrap();
    submit(&mut state, 4, delete()).unwrap();
    assert_eq!(state.viewed_by(allan()).tasks().count(), 0);
    submit(&mut state, 5, restore()).unwrap();
    assert!(task(&state).repeat.is_some());
}

#[test]
fn moving_a_task_changes_who_can_see_it() {
    let mut state = with_task();
    add_project(&mut state, 2, allan());
    assert!(state.viewed_by(partner()).task(task_id(1)).is_some());
    submit(&mut state, 2, move_to(1, 2)).unwrap();
    assert_eq!(task(&state).project, project_id(2));
    assert!(state.viewed_by(partner()).task(task_id(1)).is_none());
}

#[test]
fn moving_needs_access_to_the_target_project() {
    let mut state = with_task();
    add_project(&mut state, 2, partner());
    assert_eq!(submit(&mut state, 2, move_to(1, 2)), Err(Refusal::NotFound));
    assert_eq!(
        submit(&mut state, 2, move_to(1, 77)),
        Err(Refusal::NotFound)
    );
    let share = Action::SetMember {
        project: project_id(2),
        user: allan(),
        role: Role::Viewer,
    };
    state.apply(submission(3, partner(), share)).unwrap();
    assert_eq!(
        submit(&mut state, 2, move_to(1, 2)),
        Err(Refusal::NotAllowed)
    );
    assert_eq!(task(&state).project, project_id(1));
}

#[test]
fn undoing_a_move_needs_access_to_the_original_project() {
    let mut state = with_task();
    add_project(&mut state, 2, allan());
    let share = |user| Action::SetMember {
        project: project_id(2),
        user,
        role: Role::Editor,
    };
    submit(&mut state, 2, share(partner())).unwrap();
    state
        .apply(submission(3, partner(), move_to(1, 2)))
        .unwrap();
    let remove = Action::RemoveMember {
        project: project_id(1),
        user: partner(),
    };
    submit(&mut state, 4, remove).unwrap();
    let undo = Action::Undo {
        action: action_id(3),
    };
    assert_eq!(
        state.apply(submission(5, partner(), undo)),
        Err(Refusal::NotFound)
    );
    assert_eq!(task(&state).project, project_id(2));
}

#[test]
fn sharing_a_moved_task_does_not_reveal_its_private_past() {
    let mut state = home();
    add_project(&mut state, 2, allan());
    let create = Action::CreateTask {
        project: project_id(2),
        task: task_id(1),
        title: title("Buy ring"),
    };
    submit(&mut state, 1, create).unwrap();
    let rename = |seen, to| Action::SetTitle {
        task: task_id(1),
        title: edit(title(seen), title(to)),
    };
    submit(&mut state, 2, rename("Buy ring", "Buy groceries")).unwrap();
    submit(&mut state, 3, move_to(2, 1)).unwrap();
    submit(&mut state, 4, rename("Buy groceries", "Buy milk")).unwrap();
    assert_eq!(state.viewed_by(partner()).history(task_id(1)).count(), 1);
    assert_eq!(state.viewed_by(allan()).history(task_id(1)).count(), 4);
}

#[test]
fn moving_to_two_places_at_once_reports_the_conflict() {
    let mut state = with_task();
    add_project(&mut state, 2, allan());
    add_project(&mut state, 3, allan());
    submit(&mut state, 2, move_to(1, 2)).unwrap();
    let outcome = submit(&mut state, 3, move_to(1, 3)).unwrap();
    assert_eq!(
        outcome.conflicts,
        [Conflict::Overwrote {
            field: Field::Project
        }]
    );
    assert_eq!(task(&state).project, project_id(3));
}

#[test]
fn a_stranger_cannot_tell_a_hidden_task_from_a_missing_one_when_moving() {
    let mut state = with_task();
    let stranger = UserId::from(Uuid::from_u128(9));
    add_project(&mut state, 9, stranger);
    let hidden = state.apply(submission(50, stranger, move_to(1, 9)));
    let missing = Action::MoveTask {
        task: task_id(404),
        project: edit(project_id(1), project_id(9)),
    };
    assert_eq!(hidden, state.apply(submission(51, stranger, missing)));
}

#[test]
fn resolving_with_no_versions_is_kept_as_an_extra_version() {
    let mut state = with_task();
    submit(&mut state, 2, write(1, "Italy")).unwrap();
    let blind = Action::ResolveNotes {
        task: task_id(1),
        resolves: BTreeSet::new(),
        text: notes("Norway"),
    };
    submit(&mut state, 3, blind).unwrap();
    assert_eq!(all_notes(&state), ["Italy", "Norway"]);
}
