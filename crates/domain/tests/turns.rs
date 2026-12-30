#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeSet;

use common::*;
use domain::{
    Action, AppliesTo, Conflict, Every, Field, Refusal, RepeatRule, Role, State, Status, Task,
    TaskId, Turns, Unit, UserId,
};
use uuid::Uuid;

const FIRST_DAY: &str = "2027-01-05";

fn robin() -> UserId {
    UserId::from(Uuid::from_u128(3))
}

fn every_two_weeks() -> RepeatRule {
    RepeatRule::FromCompletion {
        every: Every::new(2).unwrap(),
        unit: Unit::Weeks,
    }
}

fn turns(order: &[UserId], now: UserId) -> Turns {
    Turns::new(order.to_vec(), now).unwrap()
}

fn both(now: UserId) -> Turns {
    turns(&[allan(), partner()], now)
}

fn set_turns(seen: Option<Turns>, to: Option<Turns>) -> Action {
    Action::SetTurns {
        task: task_id(1),
        turns: edit(seen, to),
    }
}

fn member(user: UserId, role: Role) -> Action {
    Action::SetMember {
        project: project_id(1),
        user,
        role,
    }
}

fn leaves(user: UserId) -> Action {
    Action::RemoveMember {
        project: project_id(1),
        user,
    }
}

fn assign(user: UserId, assigned: bool) -> Action {
    Action::SetAssignee {
        task: task_id(1),
        user,
        assigned,
    }
}

fn undo(id: u128) -> Action {
    Action::Undo {
        action: action_id(id),
    }
}

fn dated() -> State {
    let mut state = home();
    let create = Action::CreateTask {
        project: project_id(1),
        task: task_id(1),
        title: title("Clean the bathroom"),
    };
    let due = Action::SetDue {
        task: task_id(1),
        due: edit(None, Some(all_day(FIRST_DAY))),
        applies_to: AppliesTo::ThisOccurrence,
    };
    submit(&mut state, 1, create).unwrap();
    submit(&mut state, 2, due).unwrap();
    submit(&mut state, 3, member(robin(), Role::Editor)).unwrap();
    state
}

fn repeating() -> State {
    let mut state = dated();
    let repeat = Action::SetRepeat {
        task: task_id(1),
        repeat: edit(None, Some(every_two_weeks())),
    };
    submit(&mut state, 4, repeat).unwrap();
    state
}

fn taking_turns(first: Turns) -> State {
    let mut state = repeating();
    submit(&mut state, 5, set_turns(None, Some(first))).unwrap();
    state
}

fn task(state: &State, id: TaskId) -> &Task {
    state.viewed_by(allan()).task(id).unwrap()
}

fn open(state: &State) -> &Task {
    let mut open = state
        .viewed_by(allan())
        .tasks()
        .filter(|task| task.status == Status::Open);
    let only = open.next().unwrap();
    assert!(open.next().is_none());
    only
}

fn complete(state: &mut State, id: u128, by: UserId) {
    let action = Action::CompleteTask {
        task: open(state).id,
        completed_at: at(NOON),
    };
    state.apply(submission(id, by, action)).unwrap();
}

fn turns_of(task: &Task) -> Option<&Turns> {
    task.repeat.as_ref()?.turns.as_ref()
}

fn assert_turn_of(state: &State, user: UserId) {
    let task = open(state);
    assert_eq!(turns_of(task).unwrap().now(), user);
    assert_eq!(task.assignees, BTreeSet::from([user]));
}

#[test]
fn each_occurrence_goes_to_the_next_person_and_then_starts_over() {
    let mut state = taking_turns(turns(&[allan(), partner(), robin()], allan()));
    assert_turn_of(&state, allan());
    for (id, by, next) in [
        (10, allan(), partner()),
        (11, partner(), robin()),
        (12, robin(), allan()),
    ] {
        complete(&mut state, id, by);
        assert_turn_of(&state, next);
    }
}

#[test]
fn ticking_it_off_for_somebody_still_counts_as_their_turn() {
    let mut state = taking_turns(both(allan()));
    complete(&mut state, 10, partner());
    assert_turn_of(&state, partner());
}

#[test]
fn somebody_who_takes_a_turn_is_followed_by_the_person_after_them() {
    let mut state = taking_turns(both(allan()));
    let takes_it = set_turns(Some(both(allan())), Some(both(partner())));
    state.apply(submission(10, partner(), takes_it)).unwrap();
    assert_turn_of(&state, partner());
    complete(&mut state, 11, partner());
    assert_turn_of(&state, allan());
}

#[test]
fn a_dragged_card_in_the_done_column_ends_the_turn_too() {
    let mut state = taking_turns(both(allan()));
    submit(&mut state, 10, add_column(1, 1, "Done", "m")).unwrap();
    let done = Action::SetDoneColumn {
        project: project_id(1),
        column: edit(None, Some(column_id(1))),
    };
    submit(&mut state, 11, done).unwrap();
    let drag = Action::MoveCard {
        task: task_id(1),
        placement: edit(domain::Placement::default(), in_column(1, "a")),
        moved_at: at(NOON),
    };
    submit(&mut state, 12, drag).unwrap();
    assert_turn_of(&state, partner());
}

#[test]
fn being_late_does_not_cost_anybody_a_turn() {
    let mut state = taking_turns(both(allan()));
    let mut late = submission(
        10,
        allan(),
        Action::CompleteTask {
            task: task_id(1),
            completed_at: at("2027-03-20T12:00:00Z"),
        },
    );
    late.at = at("2027-03-20T12:00:00Z");
    state.apply(late).unwrap();
    assert_turn_of(&state, partner());
}

#[test]
fn somebody_who_helps_once_does_not_change_the_order() {
    let mut state = taking_turns(both(allan()));
    submit(&mut state, 10, assign(partner(), true)).unwrap();
    let with_robin = turns(&[allan(), partner(), robin()], allan());
    submit(
        &mut state,
        11,
        set_turns(Some(both(allan())), Some(with_robin)),
    )
    .unwrap();
    assert_eq!(open(&state).assignees, BTreeSet::from([allan(), partner()]));
    complete(&mut state, 12, allan());
    assert_turn_of(&state, partner());
}

#[test]
fn undoing_a_completion_gives_the_turn_back() {
    let mut state = taking_turns(both(allan()));
    let before = open(&state).clone();
    complete(&mut state, 10, allan());
    submit(&mut state, 11, undo(10)).unwrap();
    assert_eq!(*open(&state), before);
}

#[test]
fn undoing_a_change_of_turns_puts_the_assignees_back() {
    let mut state = repeating();
    submit(&mut state, 5, assign(robin(), true)).unwrap();
    let before = open(&state).clone();
    submit(&mut state, 6, set_turns(None, Some(both(allan())))).unwrap();
    assert_turn_of(&state, allan());
    submit(&mut state, 7, undo(6)).unwrap();
    assert_eq!(*open(&state), before);
}

#[test]
fn whoever_left_or_only_looks_is_passed_over() {
    let everyone = turns(&[allan(), partner(), robin()], allan());
    for change in [leaves(partner()), member(partner(), Role::Viewer)] {
        let mut state = taking_turns(everyone.clone());
        submit(&mut state, 10, change).unwrap();
        complete(&mut state, 11, allan());
        assert_turn_of(&state, robin());
        complete(&mut state, 12, robin());
        assert_turn_of(&state, allan());
    }
}

#[test]
fn the_last_person_left_does_it_every_time() {
    let mut state = taking_turns(both(allan()));
    submit(&mut state, 10, leaves(partner())).unwrap();
    complete(&mut state, 11, allan());
    assert_turn_of(&state, allan());
}

#[test]
fn when_everybody_in_the_order_left_the_next_one_is_for_nobody() {
    let mut state = taking_turns(turns(&[partner(), robin()], partner()));
    submit(&mut state, 10, leaves(partner())).unwrap();
    submit(&mut state, 11, leaves(robin())).unwrap();
    complete(&mut state, 12, allan());
    assert!(open(&state).assignees.is_empty());
}

#[test]
fn a_turn_can_be_taken_over_from_somebody_who_left() {
    let mut state = taking_turns(both(partner()));
    submit(&mut state, 10, leaves(partner())).unwrap();
    let takes_it = set_turns(Some(both(partner())), Some(both(allan())));
    submit(&mut state, 11, takes_it).unwrap();
    assert_turn_of(&state, allan());
}

#[test]
fn only_people_who_can_change_the_project_take_turns() {
    let mut state = repeating();
    submit(&mut state, 5, member(robin(), Role::Viewer)).unwrap();
    let stranger = UserId::from(Uuid::from_u128(9));
    for unable in [robin(), stranger] {
        let order = turns(&[allan(), unable], allan());
        assert_eq!(
            submit(&mut state, 6, set_turns(None, Some(order))),
            Err(Refusal::CannotTakeTurns)
        );
    }
    submit(&mut state, 7, set_turns(None, Some(both(allan())))).unwrap();
    submit(&mut state, 8, leaves(partner())).unwrap();
    assert_eq!(
        submit(
            &mut state,
            9,
            set_turns(Some(both(allan())), Some(both(partner())))
        ),
        Err(Refusal::CannotTakeTurns)
    );
}

#[test]
fn turns_need_a_repeat_and_go_away_with_it() {
    let mut state = dated();
    let start = set_turns(None, Some(both(allan())));
    assert_eq!(
        submit(&mut state, 5, start.clone()),
        Err(Refusal::TurnsNeedRepeat)
    );
    let mut state = taking_turns(both(allan()));
    let stop = Action::SetRepeat {
        task: task_id(1),
        repeat: edit(Some(every_two_weeks()), None),
    };
    submit(&mut state, 10, stop).unwrap();
    assert_eq!(turns_of(open(&state)), None);
    assert_eq!(open(&state).assignees, BTreeSet::from([allan()]));
}

#[test]
fn a_finished_occurrence_cannot_be_given_turns() {
    let mut state = taking_turns(both(allan()));
    complete(&mut state, 10, allan());
    assert_eq!(
        submit(&mut state, 11, set_turns(None, Some(both(partner())))),
        Err(Refusal::TaskIsDone)
    );
    assert_eq!(
        task(&state, task_id(1)).assignees,
        BTreeSet::from([allan()])
    );
}

#[test]
fn stopping_the_turns_leaves_the_task_with_whoever_has_it() {
    let mut state = taking_turns(both(allan()));
    submit(&mut state, 10, set_turns(Some(both(allan())), None)).unwrap();
    assert_eq!(turns_of(open(&state)), None);
    complete(&mut state, 11, allan());
    assert_eq!(open(&state).assignees, BTreeSet::from([allan()]));
}

#[test]
fn a_new_rule_or_a_new_date_keeps_the_turns() {
    let mut state = taking_turns(both(partner()));
    let monthly = RepeatRule::FromCompletion {
        every: Every::new(1).unwrap(),
        unit: Unit::Months,
    };
    let rule = Action::SetRepeat {
        task: task_id(1),
        repeat: edit(Some(every_two_weeks()), Some(monthly)),
    };
    let move_series = Action::SetDue {
        task: task_id(1),
        due: edit(Some(all_day(FIRST_DAY)), Some(all_day("2027-01-09"))),
        applies_to: AppliesTo::WholeSeries,
    };
    submit(&mut state, 10, rule).unwrap();
    submit(&mut state, 11, move_series).unwrap();
    assert_turn_of(&state, partner());
}

#[test]
fn two_people_changing_the_turns_are_told_about_it() {
    let mut state = taking_turns(both(allan()));
    let takes_it = set_turns(Some(both(allan())), Some(both(partner())));
    submit(&mut state, 10, takes_it).unwrap();
    let everyone = turns(&[allan(), partner(), robin()], allan());
    let stale = set_turns(Some(both(allan())), Some(everyone));
    let outcome = submit(&mut state, 11, stale).unwrap();
    let overwrote = Conflict::Overwrote {
        field: Field::Turns,
    };
    assert_eq!(outcome.conflicts, [overwrote]);
}

fn moved_to_a_project_with(others: &[(UserId, Role)], first: Turns) -> State {
    let mut state = taking_turns(first);
    let garden = Action::CreateProject {
        project: project_id(2),
        name: title("Garden"),
    };
    submit(&mut state, 10, garden).unwrap();
    for (id, (user, role)) in (11..).zip(others) {
        let share = Action::SetMember {
            project: project_id(2),
            user: *user,
            role: *role,
        };
        submit(&mut state, id, share).unwrap();
    }
    let to_garden = Action::MoveTask {
        task: task_id(1),
        project: edit(project_id(1), project_id(2)),
    };
    submit(&mut state, 20, to_garden).unwrap();
    state
}

#[test]
fn moving_to_another_project_keeps_only_those_who_can_change_it() {
    let everyone = turns(&[allan(), partner(), robin()], partner());
    let roles = [(partner(), Role::Viewer), (robin(), Role::Editor)];
    let state = moved_to_a_project_with(&roles, everyone.clone());
    assert_eq!(
        turns_of(open(&state)),
        Some(&turns(&[allan(), robin()], robin()))
    );
    assert_turn_of(&state, robin());

    let mut alone = moved_to_a_project_with(&[], everyone);
    assert_eq!(turns_of(open(&alone)), None);
    submit(&mut alone, 21, undo(20)).unwrap();
    assert_turn_of(&alone, partner());
}
