#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use common::*;
use domain::{
    Action, AppliesTo, Cadence, ChecklistItemId, DayOfMonth, Due, Every, Outcome, Refusal,
    RepeatRule, State, Status, Task, Unit, Weekdays,
};
use jiff::civil::Weekday;
use uuid::Uuid;

fn monthly_on_31() -> RepeatRule {
    RepeatRule::FromDue {
        every: Every::new(1).unwrap(),
        cadence: Cadence::MonthlyOn {
            day: DayOfMonth::new(31).unwrap(),
        },
    }
}

fn saturdays(every: u16) -> RepeatRule {
    RepeatRule::FromDue {
        every: Every::new(every).unwrap(),
        cadence: Cadence::Weekly {
            days: Weekdays::new([Weekday::Saturday]).unwrap(),
        },
    }
}

fn item(n: u128) -> ChecklistItemId {
    ChecklistItemId::from(Uuid::from_u128(n))
}

fn set_due(seen: Option<Due>, to: Option<Due>) -> Action {
    Action::SetDue {
        task: task_id(1),
        due: edit(seen, to),
        applies_to: AppliesTo::ThisOccurrence,
    }
}

fn set_repeat(seen: Option<RepeatRule>, to: Option<RepeatRule>) -> Action {
    Action::SetRepeat {
        task: task_id(1),
        repeat: edit(seen, to),
    }
}

fn complete(task: domain::TaskId, when: &str) -> Action {
    Action::CompleteTask {
        task,
        completed_at: at(when),
    }
}

fn undo(id: u128) -> Action {
    Action::Undo {
        action: action_id(id),
    }
}

fn add_item(n: u128, text: &str) -> Action {
    Action::AddChecklistItem {
        task: task_id(1),
        item: item(n),
        text: title(text),
    }
}

fn tick(n: u128) -> Action {
    Action::SetChecklistItemDone {
        task: task_id(1),
        item: item(n),
        done: true,
    }
}

fn repeating(due: Due, rule: RepeatRule) -> State {
    let mut state = home();
    let create = Action::CreateTask {
        project: project_id(1),
        task: task_id(1),
        title: title("Clean filter"),
    };
    submit(&mut state, 1, create).unwrap();
    submit(&mut state, 2, set_due(None, Some(due))).unwrap();
    submit(&mut state, 3, set_repeat(None, Some(rule))).unwrap();
    state
}

fn snapshot(state: &State) -> Vec<Task> {
    state.viewed_by(allan()).tasks().cloned().collect()
}

fn open_tasks(state: &State) -> Vec<&Task> {
    state
        .viewed_by(allan())
        .tasks()
        .filter(|task| task.status == Status::Open)
        .collect()
}

fn only_open(state: &State) -> &Task {
    let open = open_tasks(state);
    assert_eq!(open.len(), 1);
    open[0]
}

fn complete_open(state: &mut State, id: u128, when: &str) -> Outcome {
    let task = only_open(state).id;
    submit(state, id, complete(task, when)).unwrap()
}

#[test]
fn completing_a_repeating_task_opens_the_next_one() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    complete_open(&mut state, 10, "2026-12-31T12:00:00Z");
    let next = only_open(&state);
    assert_eq!(next.due, Some(all_day("2027-01-31")));
    assert_eq!(next.title, title("Clean filter"));
    assert!(next.repeat.is_some());
    assert!(matches!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().status,
        Status::Done { .. }
    ));
}

#[test]
fn two_devices_completing_the_same_repeat_create_one_next_task() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    let partner = partner();
    submit(&mut state, 10, complete(task_id(1), "2026-12-31T12:00:00Z")).unwrap();
    let other = submission(11, partner, complete(task_id(1), "2026-12-31T12:05:00Z"));
    let outcome = state.apply(other).unwrap();
    assert_eq!(outcome, Outcome::default());
    assert_eq!(state.viewed_by(allan()).tasks().count(), 2);
}

#[test]
fn the_next_id_is_the_same_wherever_it_is_worked_out() {
    let mut one = repeating(all_day("2026-12-31"), monthly_on_31());
    let mut other = one.clone();
    complete_open(&mut one, 10, "2026-12-31T12:00:00Z");
    complete_open(&mut other, 11, "2026-12-31T13:00:00Z");
    assert_eq!(only_open(&one).id, only_open(&other).id);
}

#[test]
fn completing_a_task_moved_back_a_cycle_still_creates_the_next() {
    let mut state = repeating(all_day("2026-12-19"), saturdays(1));
    complete_open(&mut state, 10, "2026-12-19T12:00:00Z");
    let second = only_open(&state).id;
    let move_back = Action::SetDue {
        task: second,
        due: edit(Some(all_day("2026-12-26")), Some(all_day("2026-12-19"))),
        applies_to: AppliesTo::ThisOccurrence,
    };
    submit(&mut state, 11, move_back).unwrap();
    complete_open(&mut state, 12, "2026-12-19T13:00:00Z");
    assert_ne!(only_open(&state).id, second);
    assert_eq!(state.viewed_by(allan()).tasks().count(), 3);
}

#[test]
fn checklist_resets_on_the_next_occurrence() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    submit(&mut state, 4, add_item(1, "Unplug")).unwrap();
    submit(&mut state, 5, add_item(2, "Rinse")).unwrap();
    submit(&mut state, 6, tick(1)).unwrap();
    complete_open(&mut state, 10, "2026-12-31T12:00:00Z");

    let next = only_open(&state);
    assert_eq!(next.checklist.len(), 2);
    assert!(next.checklist.iter().all(|item| !item.done));
    assert!(state.viewed_by(allan()).task(task_id(1)).unwrap().checklist[0].done);
}

#[test]
fn undoing_a_completed_repeat_restores_the_original_date() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    submit(&mut state, 4, add_item(1, "Unplug")).unwrap();
    submit(&mut state, 5, tick(1)).unwrap();
    let before = snapshot(&state);
    complete_open(&mut state, 10, "2026-12-31T12:00:00Z");
    submit(&mut state, 11, undo(10)).unwrap();
    assert_eq!(snapshot(&state), before);
    assert_eq!(only_open(&state).due, Some(all_day("2026-12-31")));
}

#[test]
fn a_task_can_be_completed_again_after_an_undo() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    complete_open(&mut state, 10, "2026-12-31T12:00:00Z");
    submit(&mut state, 11, undo(10)).unwrap();
    complete_open(&mut state, 12, "2026-12-31T12:30:00Z");
    assert_eq!(state.viewed_by(allan()).tasks().count(), 2);
    assert_eq!(only_open(&state).due, Some(all_day("2027-01-31")));
}

#[test]
fn undo_is_refused_when_the_next_task_was_already_worked_on() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    complete_open(&mut state, 10, "2026-12-31T12:00:00Z");
    let rename = Action::SetTitle {
        task: only_open(&state).id,
        title: edit(title("Clean filter"), title("Replace filter")),
    };
    submit(&mut state, 11, rename).unwrap();
    let before = snapshot(&state);
    assert_eq!(submit(&mut state, 12, undo(10)), Err(Refusal::ChangedSince));
    assert_eq!(snapshot(&state), before);
}

#[test]
fn undo_leaves_later_changes_to_other_fields_alone() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    let rename = Action::SetTitle {
        task: task_id(1),
        title: edit(title("Clean filter"), title("Replace filter")),
    };
    submit(&mut state, 4, rename).unwrap();
    submit(&mut state, 5, add_item(1, "Unplug")).unwrap();
    submit(&mut state, 6, undo(4)).unwrap();
    let task = state.viewed_by(allan()).task(task_id(1)).unwrap();
    assert_eq!(task.title, title("Clean filter"));
    assert_eq!(task.checklist.len(), 1);
}

#[test]
fn an_action_is_undone_once() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    complete_open(&mut state, 10, "2026-12-31T12:00:00Z");
    submit(&mut state, 11, undo(10)).unwrap();
    complete_open(&mut state, 12, "2026-12-31T12:30:00Z");
    assert_eq!(
        submit(&mut state, 13, undo(10)),
        Err(Refusal::NothingToUndo)
    );
}

#[test]
fn you_can_only_undo_your_own_actions() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    let partner = partner();
    let theirs = state.apply(submission(20, partner, undo(3)));
    let unknown = state.apply(submission(21, partner, undo(999)));
    assert_eq!(theirs, Err(Refusal::NothingToUndo));
    assert_eq!(unknown, theirs);
}

#[test]
fn undoing_a_removed_checklist_item_puts_it_back_in_place() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    for (n, text) in [(1, "Unplug"), (2, "Rinse"), (3, "Dry")] {
        submit(&mut state, 3 + n, add_item(n, text)).unwrap();
    }
    let before = snapshot(&state);
    let remove = Action::RemoveChecklistItem {
        task: task_id(1),
        item: item(2),
    };
    submit(&mut state, 10, remove).unwrap();
    assert_eq!(
        state
            .viewed_by(allan())
            .task(task_id(1))
            .unwrap()
            .checklist
            .len(),
        2
    );
    submit(&mut state, 11, undo(10)).unwrap();
    assert_eq!(snapshot(&state), before);
}

fn move_item(n: u128, after: Option<u128>) -> Action {
    Action::MoveChecklistItem {
        task: task_id(1),
        item: item(n),
        after: after.map(item),
    }
}

fn unplug_rinse_dry() -> State {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    for (n, text) in [(1, "Unplug"), (2, "Rinse"), (3, "Dry")] {
        submit(&mut state, 3 + n, add_item(n, text)).unwrap();
    }
    state
}

fn steps(task: &Task) -> Vec<&str> {
    task.checklist
        .iter()
        .map(|item| item.text.as_str())
        .collect()
}

#[test]
fn a_checklist_item_goes_first_or_right_after_another() {
    for (moved, after, expected) in [
        (3, None, ["Dry", "Unplug", "Rinse"]),
        (3, Some(1), ["Unplug", "Dry", "Rinse"]),
        (1, Some(2), ["Rinse", "Unplug", "Dry"]),
        (1, Some(3), ["Rinse", "Dry", "Unplug"]),
    ] {
        let mut state = unplug_rinse_dry();
        submit(&mut state, 10, move_item(moved, after)).unwrap();
        assert_eq!(steps(only_open(&state)), expected);
    }
}

#[test]
fn moving_a_checklist_item_to_where_it_is_changes_nothing() {
    for (moved, after) in [(1, None), (2, Some(1)), (2, Some(2))] {
        let mut state = unplug_rinse_dry();
        let outcome = submit(&mut state, 10, move_item(moved, after)).unwrap();
        assert_eq!(outcome, Outcome::default(), "{moved} after {after:?}");
    }
}

#[test]
fn a_moved_checklist_item_stays_ticked() {
    let mut state = unplug_rinse_dry();
    submit(&mut state, 10, tick(3)).unwrap();
    submit(&mut state, 11, move_item(3, None)).unwrap();
    assert_eq!(steps(only_open(&state)), ["Dry", "Unplug", "Rinse"]);
    assert!(only_open(&state).checklist[0].done);
}

#[test]
fn a_checklist_item_cannot_go_after_one_that_was_removed() {
    let mut state = unplug_rinse_dry();
    let remove = Action::RemoveChecklistItem {
        task: task_id(1),
        item: item(2),
    };
    submit(&mut state, 10, remove).unwrap();
    for lost in [move_item(1, Some(2)), move_item(2, Some(1))] {
        assert_eq!(submit(&mut state, 11, lost), Err(Refusal::NotFound));
    }
    assert_eq!(steps(only_open(&state)), ["Unplug", "Dry"]);
}

#[test]
fn undoing_a_moved_checklist_item_puts_it_back_and_keeps_what_was_added() {
    let mut state = unplug_rinse_dry();
    submit(&mut state, 10, move_item(3, None)).unwrap();
    submit(&mut state, 11, add_item(4, "Plug in")).unwrap();
    submit(&mut state, 12, undo(10)).unwrap();
    assert_eq!(
        steps(only_open(&state)),
        ["Unplug", "Rinse", "Dry", "Plug in"]
    );
}

#[test]
fn a_moved_checklist_item_that_moved_again_is_not_put_back() {
    let mut state = unplug_rinse_dry();
    submit(&mut state, 10, move_item(3, None)).unwrap();
    submit(&mut state, 11, move_item(3, Some(1))).unwrap();
    assert_eq!(submit(&mut state, 12, undo(10)), Err(Refusal::ChangedSince));
}

#[test]
fn the_next_occurrence_keeps_the_order_of_the_checklist() {
    let mut state = unplug_rinse_dry();
    submit(&mut state, 10, move_item(3, None)).unwrap();
    submit(&mut state, 11, complete(task_id(1), NOON)).unwrap();
    assert_ne!(only_open(&state).id, task_id(1));
    assert_eq!(steps(only_open(&state)), ["Dry", "Unplug", "Rinse"]);
}

#[test]
fn a_checklist_item_can_be_renamed() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    submit(&mut state, 4, add_item(1, "Unplug")).unwrap();
    let rename = Action::RenameChecklistItem {
        task: task_id(1),
        item: item(1),
        text: edit(title("Unplug"), title("Switch off")),
    };
    submit(&mut state, 5, rename).unwrap();
    assert_eq!(
        state.viewed_by(allan()).task(task_id(1)).unwrap().checklist[0].text,
        title("Switch off")
    );
}

#[test]
fn setting_a_repeat_moves_the_due_date_to_a_chosen_weekday() {
    let state = repeating(all_day("2027-01-06"), saturdays(1));
    assert_eq!(only_open(&state).due, Some(all_day("2027-01-09")));
}

#[test]
fn moving_one_occurrence_does_not_shift_the_series() {
    let mut state = repeating(all_day("2027-01-02"), saturdays(2));
    submit(
        &mut state,
        4,
        set_due(Some(all_day("2027-01-02")), Some(all_day("2027-01-04"))),
    )
    .unwrap();
    complete_open(&mut state, 10, "2027-01-04T12:00:00Z");
    assert_eq!(only_open(&state).due, Some(all_day("2027-01-16")));
}

#[test]
fn an_occurrence_postponed_past_the_next_one_skips_it() {
    let mut state = repeating(all_day("2027-01-02"), saturdays(1));
    submit(
        &mut state,
        4,
        set_due(Some(all_day("2027-01-02")), Some(all_day("2027-01-12"))),
    )
    .unwrap();
    complete_open(&mut state, 10, "2027-01-04T12:00:00Z");
    assert_eq!(only_open(&state).due, Some(all_day("2027-01-16")));
}

#[test]
fn an_offline_completion_counts_from_when_it_was_done_not_when_it_synced() {
    let ten_days_after = RepeatRule::FromCompletion {
        every: Every::new(10).unwrap(),
        unit: Unit::Days,
    };
    let mut state = repeating(all_day("2027-01-01"), ten_days_after);
    complete_open(&mut state, 10, "2027-01-02T12:00:00Z");
    assert_eq!(only_open(&state).due, Some(all_day("2027-01-12")));
}

#[test]
fn a_repeat_needs_a_due_date() {
    let mut state = repeating(all_day("2027-01-02"), saturdays(1));
    let clear = set_due(Some(all_day("2027-01-02")), None);
    assert_eq!(
        submit(&mut state, 4, clear.clone()),
        Err(Refusal::RepeatNeedsDueDate)
    );
    submit(&mut state, 5, set_repeat(Some(saturdays(1)), None)).unwrap();
    submit(&mut state, 4, clear).unwrap();
    let again = set_repeat(None, Some(saturdays(1)));
    assert_eq!(
        submit(&mut state, 6, again),
        Err(Refusal::RepeatNeedsDueDate)
    );
}

#[test]
fn reopening_an_old_occurrence_does_not_start_a_second_series() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    complete_open(&mut state, 10, "2026-12-31T12:00:00Z");
    submit(&mut state, 11, Action::ReopenTask { task: task_id(1) }).unwrap();
    submit(&mut state, 12, complete(task_id(1), "2027-01-02T12:00:00Z")).unwrap();
    assert_eq!(state.viewed_by(allan()).tasks().count(), 2);
}

#[test]
fn a_finished_task_cannot_be_given_a_repeat() {
    let mut state = repeating(all_day("2026-12-31"), monthly_on_31());
    complete_open(&mut state, 10, "2026-12-31T12:00:00Z");
    let again = set_repeat(None, Some(monthly_on_31()));
    assert_eq!(submit(&mut state, 11, again), Err(Refusal::TaskIsDone));
}

#[test]
fn undoing_the_due_date_is_refused_once_a_repeat_depends_on_it() {
    let mut state = repeating(all_day("2027-01-09"), saturdays(1));
    let before = snapshot(&state);
    assert_eq!(submit(&mut state, 4, undo(2)), Err(Refusal::ChangedSince));
    assert_eq!(snapshot(&state), before);
}

#[test]
fn a_removed_repeat_does_not_come_back_without_a_due_date() {
    let mut state = repeating(all_day("2027-01-09"), saturdays(1));
    submit(&mut state, 4, set_repeat(Some(saturdays(1)), None)).unwrap();
    submit(&mut state, 5, set_due(Some(all_day("2027-01-09")), None)).unwrap();
    assert_eq!(submit(&mut state, 6, undo(4)), Err(Refusal::ChangedSince));
}

#[test]
fn a_removed_repeat_does_not_come_back_on_a_finished_task() {
    let mut state = repeating(all_day("2027-01-09"), saturdays(1));
    submit(&mut state, 4, set_repeat(Some(saturdays(1)), None)).unwrap();
    submit(&mut state, 5, complete(task_id(1), NOON)).unwrap();
    assert_eq!(submit(&mut state, 6, undo(4)), Err(Refusal::ChangedSince));
}

fn set_series_due(seen: Due, to: Due) -> Action {
    Action::SetDue {
        task: task_id(1),
        due: edit(Some(seen), Some(to)),
        applies_to: AppliesTo::WholeSeries,
    }
}

fn next_after_moving_series(rule: RepeatRule, from: Due, to: Due, done: &str) -> Option<Due> {
    let mut state = repeating(from.clone(), rule);
    submit(&mut state, 4, set_series_due(from, to)).unwrap();
    complete_open(&mut state, 10, done);
    only_open(&state).due.clone()
}

#[test]
fn a_new_time_for_one_occurrence_returns_to_the_old_time() {
    let mut state = repeating(due_at("2027-01-02", "08:00"), saturdays(1));
    let later = set_due(
        Some(due_at("2027-01-02", "08:00")),
        Some(due_at("2027-01-02", "09:00")),
    );
    submit(&mut state, 4, later).unwrap();
    complete_open(&mut state, 10, "2027-01-02T12:00:00Z");
    assert_eq!(only_open(&state).due, Some(due_at("2027-01-09", "08:00")));
}

#[test]
fn a_new_time_for_the_whole_series_is_kept() {
    let next = next_after_moving_series(
        saturdays(1),
        due_at("2027-01-02", "08:00"),
        due_at("2027-01-02", "09:00"),
        "2027-01-02T12:00:00Z",
    );
    assert_eq!(next, Some(due_at("2027-01-09", "09:00")));
}

#[test]
fn moving_the_whole_series_to_another_weekday_keeps_that_weekday() {
    let next = next_after_moving_series(
        saturdays(2),
        all_day("2027-01-02"),
        all_day("2027-01-03"),
        "2027-01-03T12:00:00Z",
    );
    assert_eq!(next, Some(all_day("2027-01-17")));
}

#[test]
fn moving_a_series_with_two_weekdays_only_replaces_the_moved_one() {
    let rule = RepeatRule::FromDue {
        every: Every::new(1).unwrap(),
        cadence: Cadence::Weekly {
            days: Weekdays::new([Weekday::Monday, Weekday::Thursday]).unwrap(),
        },
    };
    let mut state = repeating(all_day("2026-12-31"), rule);
    submit(
        &mut state,
        4,
        set_series_due(all_day("2026-12-31"), all_day("2027-01-01")),
    )
    .unwrap();
    complete_open(&mut state, 10, "2027-01-01T12:00:00Z");
    assert_eq!(only_open(&state).due, Some(all_day("2027-01-04")));
    complete_open(&mut state, 11, "2027-01-04T12:00:00Z");
    assert_eq!(only_open(&state).due, Some(all_day("2027-01-08")));
}

#[test]
fn moving_a_monthly_series_changes_its_day_of_the_month() {
    let next = next_after_moving_series(
        monthly_on_31(),
        all_day("2026-12-31"),
        all_day("2027-01-05"),
        "2027-01-05T12:00:00Z",
    );
    assert_eq!(next, Some(all_day("2027-02-05")));
}

#[test]
fn a_new_time_for_the_series_in_february_does_not_lose_the_31st() {
    let mut state = repeating(all_day("2027-02-28"), monthly_on_31());
    submit(
        &mut state,
        4,
        set_series_due(all_day("2027-02-28"), due_at("2027-02-28", "09:00")),
    )
    .unwrap();
    let mut done = submission(10, allan(), complete(task_id(1), "2027-02-28T12:00:00Z"));
    done.at = at("2027-02-28T12:00:00Z");
    state.apply(done).unwrap();
    assert_eq!(only_open(&state).due, Some(due_at("2027-03-31", "09:00")));
}

#[test]
fn a_new_series_time_does_not_make_a_moved_date_permanent() {
    let mut state = repeating(due_at("2027-01-02", "08:00"), saturdays(1));
    let sunday = due_at("2027-01-03", "08:00");
    submit(
        &mut state,
        4,
        set_due(Some(due_at("2027-01-02", "08:00")), Some(sunday.clone())),
    )
    .unwrap();
    submit(
        &mut state,
        5,
        set_series_due(sunday, due_at("2027-01-03", "09:00")),
    )
    .unwrap();
    complete_open(&mut state, 10, "2027-01-03T12:00:00Z");
    assert_eq!(only_open(&state).due, Some(due_at("2027-01-09", "09:00")));
}

#[test]
fn moving_the_whole_series_can_be_undone() {
    let mut state = repeating(all_day("2027-01-02"), saturdays(1));
    let before = snapshot(&state);
    submit(
        &mut state,
        4,
        set_series_due(all_day("2027-01-02"), all_day("2027-01-03")),
    )
    .unwrap();
    submit(&mut state, 5, undo(4)).unwrap();
    assert_eq!(snapshot(&state), before);
}
