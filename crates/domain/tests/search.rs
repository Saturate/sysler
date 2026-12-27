#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use common::*;
use domain::{Action, State, UserId};

fn create(project: u128, task: u128, name: &str) -> Action {
    Action::CreateTask {
        project: project_id(project),
        task: task_id(task),
        title: title(name),
    }
}

fn found(state: &State, user: UserId, text: &str) -> Vec<String> {
    let found = state.viewed_by(user).search(text);
    found
        .iter()
        .map(|task| task.title.as_str().to_owned())
        .collect()
}

fn tasks() -> State {
    let mut state = home();
    let private = Action::CreateProject {
        project: project_id(2),
        name: title("Private"),
    };
    let note = Action::EditNotes {
        task: task_id(2),
        based_on: action_id(3),
        text: notes("Ask Søren about the ÆBLETRÆ"),
    };
    let step = Action::AddChecklistItem {
        task: task_id(1),
        item: uuid::Uuid::from_u128(1).into(),
        text: title("Fill the can"),
    };
    let label = Action::SetLabel {
        task: task_id(1),
        label: label_id(1),
        on: true,
    };
    for (id, action) in (1..).zip([
        private,
        create(1, 1, "Water plants"),
        create(1, 2, "Garden day"),
        create(2, 3, "Buy plants as a surprise"),
        add_label(1, 1, "Urgent"),
        note,
        step,
        label,
    ]) {
        submit(&mut state, id, action).unwrap();
    }
    state
}

#[test]
fn search_never_returns_another_persons_private_task() {
    let state = tasks();
    assert_eq!(found(&state, partner(), "plants"), ["Water plants"]);
    assert_eq!(found(&state, allan(), "plants").len(), 2);
    assert!(found(&state, partner(), "surprise").is_empty());
}

#[test]
fn search_looks_in_titles_notes_steps_and_labels_and_ignores_case() {
    let state = tasks();
    for (text, expected) in [
        ("WATER", "Water plants"),
        ("æbletræ", "Garden day"),
        ("søren day", "Garden day"),
        ("fill", "Water plants"),
        ("urgent", "Water plants"),
    ] {
        assert_eq!(found(&state, partner(), text), [expected], "{text}");
    }
}

#[test]
fn every_word_must_match_and_an_empty_search_finds_nothing() {
    let state = tasks();
    for text in ["water garden", "", "  ", "%", "_"] {
        assert!(found(&state, allan(), text).is_empty(), "{text}");
    }
}

#[test]
fn the_most_useful_matches_come_first_and_trash_is_left_out() {
    let mut state = tasks();
    let complete = Action::CompleteTask {
        task: task_id(4),
        completed_at: at(NOON),
    };
    let trash = Action::DeleteTask { task: task_id(3) };
    let note = Action::EditNotes {
        task: task_id(2),
        based_on: action_id(6),
        text: notes("Move the plants"),
    };
    let done = create(1, 4, "All plants done");
    for (id, action) in (20..).zip([done, complete, trash, note]) {
        submit(&mut state, id, action).unwrap();
    }
    assert_eq!(
        found(&state, allan(), "plants"),
        ["Water plants", "Garden day", "All plants done"]
    );
}
