#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeSet;

use common::*;
use domain::{
    Action, AppliesTo, Cadence, Conflict, Every, Field, Placement, Rank, Refusal, RepeatRule, Role,
    State, Status, Task, UserId,
};
use uuid::Uuid;

fn stranger() -> UserId {
    UserId::from(Uuid::from_u128(9))
}

fn board() -> State {
    let mut state = home();
    let garden = Action::CreateProject {
        project: project_id(2),
        name: title("Garden"),
    };
    let plants = Action::CreateTask {
        project: project_id(1),
        task: task_id(1),
        title: title("Water plants"),
    };
    for (id, action) in (1..).zip([
        garden,
        plants,
        add_column(1, 1, "To do", "a"),
        add_column(1, 2, "Doing", "m"),
        add_column(2, 3, "Beds", "a"),
        add_label(1, 1, "Urgent"),
        add_label(1, 2, "Outside"),
    ]) {
        submit(&mut state, id, action).unwrap();
    }
    state
}

fn plants(state: &State) -> &Task {
    state.viewed_by(allan()).task(task_id(1)).unwrap()
}

fn move_card(seen: Placement, to: Placement) -> Action {
    Action::MoveCard {
        task: task_id(1),
        placement: edit(seen, to),
        moved_at: at(NOON),
    }
}

fn set_label(label: u128, on: bool) -> Action {
    Action::SetLabel {
        task: task_id(1),
        label: label_id(label),
        on,
    }
}

fn assign(user: UserId, assigned: bool) -> Action {
    Action::SetAssignee {
        task: task_id(1),
        user,
        assigned,
    }
}

fn to_garden() -> Action {
    Action::MoveTask {
        task: task_id(1),
        project: edit(project_id(1), project_id(2)),
    }
}

fn filled_in() -> State {
    let mut state = board();
    for (id, action) in (20..).zip([
        move_card(Placement::default(), in_column(2, "c")),
        set_label(1, true),
        set_label(2, true),
        assign(allan(), true),
        assign(partner(), true),
    ]) {
        submit(&mut state, id, action).unwrap();
    }
    state
}

#[test]
fn a_card_goes_where_it_was_dropped() {
    let mut state = board();
    let drop = move_card(Placement::default(), in_column(2, "c"));
    submit(&mut state, 20, drop).unwrap();
    assert_eq!(plants(&state).placement, in_column(2, "c"));
}

#[test]
fn two_people_dragging_the_same_card_are_told_and_the_last_one_wins() {
    let mut state = board();
    let first = move_card(Placement::default(), in_column(1, "a"));
    let second = move_card(Placement::default(), in_column(2, "a"));
    submit(&mut state, 20, first).unwrap();
    let outcome = submit(&mut state, 21, second).unwrap();
    let field = Field::Placement;
    assert_eq!(outcome.conflicts, [Conflict::Overwrote { field }]);
    assert_eq!(plants(&state).placement, in_column(2, "a"));
}

#[test]
fn a_card_cannot_go_to_a_column_of_another_board() {
    let mut state = board();
    for column in [3, 99] {
        let drop = move_card(Placement::default(), in_column(column, "a"));
        assert_eq!(submit(&mut state, 20, drop), Err(Refusal::NotFound));
    }
}

#[test]
fn a_task_cannot_get_a_label_of_another_project() {
    let mut state = board();
    submit(&mut state, 20, add_label(2, 9, "Private label")).unwrap();
    for label in [9, 99] {
        let result = submit(&mut state, 21, set_label(label, true));
        assert_eq!(result, Err(Refusal::NotFound));
    }
}

#[test]
fn only_members_can_be_assigned() {
    let mut state = board();
    let result = submit(&mut state, 20, assign(stranger(), true));
    assert_eq!(result, Err(Refusal::NotAMember));
    submit(&mut state, 21, assign(partner(), true)).unwrap();
    submit(&mut state, 22, assign(allan(), true)).unwrap();
    let both = BTreeSet::from([allan(), partner()]);
    assert_eq!(plants(&state).assignees, both);
}

#[test]
fn someone_who_left_can_still_be_unassigned() {
    let mut state = board();
    submit(&mut state, 20, assign(partner(), true)).unwrap();
    let leave = Action::RemoveMember {
        project: project_id(1),
        user: partner(),
    };
    submit(&mut state, 21, leave).unwrap();
    submit(&mut state, 22, assign(partner(), false)).unwrap();
    assert!(plants(&state).assignees.is_empty());
}

#[test]
fn labels_added_by_two_people_are_both_kept_and_undone_separately() {
    let mut state = board();
    submit(&mut state, 20, set_label(1, true)).unwrap();
    let theirs = submission(21, partner(), set_label(2, true));
    state.apply(theirs).unwrap();
    let undo = Action::Undo {
        action: action_id(20),
    };
    submit(&mut state, 22, undo).unwrap();
    assert_eq!(plants(&state).labels, BTreeSet::from([label_id(2)]));
}

#[test]
fn moving_to_another_project_leaves_behind_what_does_not_exist_there() {
    let mut state = filled_in();
    submit(&mut state, 30, to_garden()).unwrap();
    let moved = plants(&state);
    assert_eq!(moved.placement, Placement::default());
    assert!(moved.labels.is_empty());
    assert_eq!(moved.assignees, BTreeSet::from([allan()]));
}

#[test]
fn undoing_a_move_brings_back_column_labels_and_people() {
    let mut state = filled_in();
    let before = plants(&state).clone();
    submit(&mut state, 30, to_garden()).unwrap();
    let undo = Action::Undo {
        action: action_id(30),
    };
    submit(&mut state, 31, undo).unwrap();
    assert_eq!(*plants(&state), before);
}

fn with_done_column() -> State {
    let mut state = board();
    let choose = Action::SetDoneColumn {
        project: project_id(1),
        column: edit(None, Some(column_id(3))),
    };
    assert_eq!(submit(&mut state, 90, choose), Err(Refusal::NotFound));
    let choose = Action::SetDoneColumn {
        project: project_id(1),
        column: edit(None, Some(column_id(4))),
    };
    submit(&mut state, 91, add_column(1, 4, "Done", "0")).unwrap();
    submit(&mut state, 92, choose).unwrap();
    state
}

fn complete() -> Action {
    Action::CompleteTask {
        task: task_id(1),
        completed_at: at(NOON),
    }
}

fn make_daily(state: &mut State) {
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
    submit(state, 80, due).unwrap();
    submit(state, 81, repeat).unwrap();
}

fn undo(action: u128) -> Action {
    Action::Undo {
        action: action_id(action),
    }
}

fn is_done(state: &State) -> bool {
    matches!(plants(state).status, Status::Done { .. })
}

#[test]
fn dragging_to_the_done_column_completes_the_task_and_dragging_out_reopens_it() {
    let mut state = with_done_column();
    let into = move_card(Placement::default(), in_column(4, "a"));
    submit(&mut state, 20, into).unwrap();
    assert!(is_done(&state));
    let within = move_card(in_column(4, "a"), in_column(4, "b"));
    submit(&mut state, 21, within).unwrap();
    assert!(is_done(&state));
    let out = move_card(in_column(4, "b"), in_column(2, "a"));
    submit(&mut state, 22, out).unwrap();
    assert!(!is_done(&state));
    assert_eq!(plants(&state).placement, in_column(2, "a"));
}

#[test]
fn completing_a_task_elsewhere_moves_its_card_and_reopening_moves_it_back() {
    let mut state = with_done_column();
    submit(&mut state, 20, complete()).unwrap();
    assert_eq!(plants(&state).placement, in_column(4, ""));
    submit(&mut state, 21, Action::ReopenTask { task: task_id(1) }).unwrap();
    assert!(!is_done(&state));
    assert_eq!(plants(&state).placement, in_column(1, ""));
}

#[test]
fn an_ordinary_column_does_not_complete_or_reopen_anything() {
    let mut state = board();
    let first = move_card(Placement::default(), in_column(1, "a"));
    submit(&mut state, 20, first).unwrap();
    assert!(!is_done(&state));
    submit(&mut state, 21, complete()).unwrap();
    assert_eq!(plants(&state).placement, in_column(1, "a"));
    let second = move_card(in_column(1, "a"), in_column(2, "a"));
    submit(&mut state, 22, second).unwrap();
    assert!(is_done(&state));
}

#[test]
fn dragging_a_repeating_task_to_done_creates_the_next_one_and_undo_restores_it() {
    let mut state = with_done_column();
    make_daily(&mut state);
    let before = plants(&state).clone();
    let into = move_card(Placement::default(), in_column(4, "a"));
    submit(&mut state, 20, into).unwrap();
    assert_eq!(state.viewed_by(allan()).tasks().count(), 2);
    submit(&mut state, 21, undo(20)).unwrap();
    assert_eq!(state.viewed_by(allan()).tasks().count(), 1);
    assert_eq!(*plants(&state), before);
}

#[test]
fn an_offline_drag_counts_from_when_it_happened() {
    let mut state = with_done_column();
    let moved_at = at("2027-01-03T09:00:00Z");
    let into = Action::MoveCard {
        task: task_id(1),
        placement: edit(Placement::default(), in_column(4, "a")),
        moved_at,
    };
    submit(&mut state, 20, into).unwrap();
    let by = allan();
    assert_eq!(plants(&state).status, Status::Done { at: moved_at, by });
}

#[test]
fn removing_the_done_column_leaves_the_board_without_one() {
    let mut state = with_done_column();
    let remove = Action::RemoveColumn {
        project: project_id(1),
        column: column_id(4),
    };
    submit(&mut state, 20, remove).unwrap();
    let view = state.viewed_by(allan());
    assert_eq!(view.project(project_id(1)).unwrap().board.done_column, None);
}

#[test]
fn the_next_occurrence_starts_in_the_first_open_column_with_the_same_labels_and_people() {
    let mut state = with_done_column();
    make_daily(&mut state);
    for (id, action) in (20..).zip([
        move_card(Placement::default(), in_column(2, "c")),
        set_label(1, true),
        assign(partner(), true),
        complete(),
    ]) {
        submit(&mut state, id, action).unwrap();
    }
    let done = plants(&state).clone();
    let view = state.viewed_by(allan());
    let next = view.tasks().find(|task| task.id != done.id).unwrap();
    assert_eq!(done.placement, in_column(4, ""));
    assert_eq!(next.placement, in_column(1, ""));
    assert_eq!(next.labels, BTreeSet::from([label_id(1)]));
    assert_eq!(next.assignees, BTreeSet::from([partner()]));
}

#[test]
fn renaming_a_column_and_moving_it_at_the_same_time_keeps_both() {
    let mut state = board();
    let rename = Action::RenameColumn {
        project: project_id(1),
        column: column_id(1),
        name: edit(title("To do"), title("Soon")),
    };
    let reorder = Action::MoveColumn {
        project: project_id(1),
        column: column_id(1),
        rank: edit(rank("a"), rank("z")),
    };
    assert!(submit(&mut state, 20, rename).unwrap().conflicts.is_empty());
    assert!(
        submit(&mut state, 21, reorder)
            .unwrap()
            .conflicts
            .is_empty()
    );
    let view = state.viewed_by(allan());
    let column = &view.project(project_id(1)).unwrap().board.columns[&column_id(1)];
    assert_eq!((&column.name, &column.rank), (&title("Soon"), &rank("z")));
}

#[test]
fn a_new_board_is_separate_from_every_other_board() {
    let state = board();
    let view = state.viewed_by(allan());
    let columns = |n| view.project(project_id(n)).unwrap().board.columns.len();
    assert_eq!((columns(1), columns(2)), (2, 1));
    let partner = state.viewed_by(partner());
    assert!(partner.project(project_id(2)).is_none());
    let role = view.project(project_id(1)).unwrap().role_of(allan());
    assert_eq!(role, Some(Role::Owner));
}

#[test]
fn ranks_sort_as_plain_text() {
    let mut ranks = [rank("b"), rank("am"), rank(""), rank("a"), rank("0z")];
    ranks.sort();
    assert_eq!(ranks, ["", "0z", "a", "am", "b"].map(rank));
    for invalid in ["A", "a b", "æ", "a-b", &"a".repeat(201)] {
        assert!(Rank::new(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn a_rank_can_be_found_between_any_two_that_leave_room() {
    let between = |left: Option<&str>, right: Option<&str>| {
        let (left, right) = (left.map(rank), right.map(rank));
        let found = Rank::between(left.as_ref(), right.as_ref());
        if let Some(found) = &found {
            assert!(left.is_none_or(|left| left < *found), "{found:?}");
            assert!(right.is_none_or(|right| *found < right), "{found:?}");
        }
        found
    };
    let ends = [
        None,
        Some("0"),
        Some("001"),
        Some("002"),
        Some("a"),
        Some("az"),
        Some("b"),
        Some("zz"),
    ];
    for (position, left) in ends.into_iter().enumerate() {
        for right in ends.into_iter().skip(position + 1).chain([None]) {
            let has_room = right != Some("0");
            assert_eq!(
                between(left, right).is_some(),
                has_room,
                "{left:?} {right:?}"
            );
        }
    }
    for (left, right) in [("a", "a"), ("a", "a0"), ("b", "a")] {
        assert_eq!(between(Some(left), Some(right)), None, "{left} {right}");
    }
}

#[test]
fn a_column_can_be_put_in_the_same_gap_many_times() {
    let (left, mut right) = (rank("001"), rank("002"));
    for _ in 0..200 {
        right = Rank::between(Some(&left), Some(&right)).unwrap();
    }
}

#[test]
fn a_new_task_starts_in_the_first_column_that_does_not_mean_done() {
    let mut state = with_done_column();
    let create = |project: u128, task: u128| Action::CreateTask {
        project: project_id(project),
        task: task_id(task),
        title: title("Buy soil"),
    };
    submit(&mut state, 20, create(1, 2)).unwrap();
    let without_columns = Action::CreateProject {
        project: project_id(3),
        name: title("Attic"),
    };
    submit(&mut state, 21, without_columns).unwrap();
    submit(&mut state, 22, create(3, 3)).unwrap();
    let place = |task| {
        let view = state.viewed_by(allan());
        view.task(task_id(task)).unwrap().placement.clone()
    };
    assert_eq!(place(2), in_column(1, ""));
    assert_eq!(place(3), Placement::default());
}
