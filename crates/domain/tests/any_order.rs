#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeMap;

use common::*;
use domain::{
    Action, AppliesTo, Cadence, ChecklistItemId, DayOfMonth, Every, MinutesBefore, NagInterval,
    Placement, Priority, Reminder, RepeatRule, State, Status, Submission, Task, TaskId, Turns,
    Unit, UserId,
};
use jiff::SignedDuration;
use proptest::prelude::*;
use uuid::Uuid;

const TASKS: u128 = 3;

fn item(n: u128) -> ChecklistItemId {
    ChecklistItemId::from(Uuid::from_u128(n))
}

fn stranger() -> UserId {
    UserId::from(Uuid::from_u128(9))
}

fn two_projects() -> State {
    let mut state = home();
    let private = Action::CreateProject {
        project: project_id(2),
        name: title("Private"),
    };
    submit(&mut state, 1003, private).unwrap();
    submit(&mut state, 1004, add_column(1, 1, "To do", "a")).unwrap();
    submit(&mut state, 1006, add_column(1, 2, "Done", "z")).unwrap();
    let done = Action::SetDoneColumn {
        project: project_id(1),
        column: edit(None, Some(column_id(2))),
    };
    submit(&mut state, 1007, done).unwrap();
    submit(&mut state, 1005, add_label(1, 1, "Urgent")).unwrap();
    for n in 1..=TASKS {
        let create = Action::CreateTask {
            project: project_id(1),
            task: task_id(n),
            title: title("Start"),
        };
        submit(&mut state, 1010 + n, create).unwrap();
    }
    state
}

fn tasks_or_followups() -> impl Strategy<Value = usize> {
    0_usize..8
}

struct Build(Box<dyn Fn(TaskId) -> Action>);

impl std::fmt::Debug for Build {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (self.0)(task_id(0)).fmt(f)
    }
}

fn build(action: impl Fn(TaskId) -> Action + 'static) -> Build {
    Build(Box::new(action))
}

fn task_actions() -> impl Strategy<Value = Build> {
    let words = prop::sample::select(vec!["Start", "One", "Two"]);
    let days = prop::sample::select(vec![None, Some("2027-01-05"), Some("2027-01-31")]);
    let repeats = prop::sample::select(vec![
        None,
        Some(RepeatRule::FromDue {
            every: Every::new(1).unwrap(),
            cadence: Cadence::MonthlyOn {
                day: DayOfMonth::new(31).unwrap(),
            },
        }),
        Some(RepeatRule::FromCompletion {
            every: Every::new(3).unwrap(),
            unit: Unit::Days,
        }),
    ]);
    prop_oneof![
        (words.clone(), words.clone()).prop_map(|(seen, to)| -> Build {
            build(move |task| Action::SetTitle {
                task,
                title: edit(title(seen), title(to)),
            })
        }),
        (days, any::<bool>()).prop_map(|(to, whole_series)| -> Build {
            build(move |task| Action::SetDue {
                task,
                due: edit(None, to.map(all_day)),
                applies_to: if whole_series {
                    AppliesTo::WholeSeries
                } else {
                    AppliesTo::ThisOccurrence
                },
            })
        }),
        repeats.prop_map(|to| -> Build {
            build(move |task| Action::SetRepeat {
                task,
                repeat: edit(None, to),
            })
        }),
        prop::option::of(any::<bool>()).prop_map(|now| -> Build {
            let turns = now.map(|is_allan| {
                let now = if is_allan { allan() } else { partner() };
                Turns::new(vec![allan(), partner()], now).unwrap()
            });
            build(move |task| Action::SetTurns {
                task,
                turns: edit(None, turns.clone()),
            })
        }),
        Just(()).prop_map(|()| -> Build {
            build(|task| Action::SetPriority {
                task,
                priority: edit(Priority::Normal, Priority::High),
            })
        }),
        prop::option::of(5_u16..60).prop_map(|minutes| -> Build {
            let to = minutes.map(|minutes| Reminder {
                minutes_before: MinutesBefore::new(minutes).unwrap(),
                nag_every_minutes: NagInterval::new(minutes),
            });
            build(move |task| Action::SetReminder {
                task,
                reminder: edit(None, to),
            })
        }),
        Just(()).prop_map(|()| -> Build {
            build(|task| Action::CompleteTask {
                task,
                completed_at: at(NOON),
            })
        }),
        Just(()).prop_map(|()| -> Build { build(|task| Action::ReopenTask { task }) }),
        Just(()).prop_map(|()| -> Build { build(|task| Action::DeleteTask { task }) }),
        Just(()).prop_map(|()| -> Build { build(|task| Action::RestoreTask { task }) }),
        (1_u128..3, words.clone()).prop_map(|(n, text)| -> Build {
            build(move |task| Action::AddChecklistItem {
                task,
                item: item(n),
                text: title(text),
            })
        }),
        (1_u128..3, any::<bool>()).prop_map(|(n, done)| -> Build {
            build(move |task| Action::SetChecklistItemDone {
                task,
                item: item(n),
                done,
            })
        }),
        (1_u128..3, prop::option::of(1_u128..3)).prop_map(|(n, after)| -> Build {
            build(move |task| Action::MoveChecklistItem {
                task,
                item: item(n),
                after: after.map(item),
            })
        }),
        (1_u128..3).prop_map(|n| -> Build {
            build(move |task| Action::RemoveChecklistItem {
                task,
                item: item(n),
            })
        }),
        (0_u128..40, words).prop_map(|(based_on, text)| -> Build {
            build(move |task| Action::EditNotes {
                task,
                based_on: action_id(based_on),
                text: notes(text),
            })
        }),
        (1_u128..3, prop::sample::select(vec!["a", "m"])).prop_map(|(column, rank)| -> Build {
            build(move |task| Action::MoveCard {
                task,
                placement: edit(Placement::default(), in_column(column, rank)),
                moved_at: at(NOON),
            })
        }),
        any::<bool>().prop_map(|on| -> Build {
            build(move |task| Action::SetLabel {
                task,
                label: label_id(1),
                on,
            })
        }),
        (any::<bool>(), any::<bool>()).prop_map(|(is_allan, assigned)| -> Build {
            build(move |task| Action::SetAssignee {
                task,
                user: if is_allan { allan() } else { partner() },
                assigned,
            })
        }),
        (1_u128..3).prop_map(|to| -> Build {
            build(move |task| Action::MoveTask {
                task,
                project: edit(project_id(1), project_id(to)),
            })
        }),
    ]
}

#[derive(Debug)]
struct Step {
    actor: UserId,
    target: usize,
    build: Build,
    undoes: Option<u128>,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = (
        any::<bool>(),
        tasks_or_followups(),
        task_actions(),
        prop::option::weighted(0.15, 0_u128..40),
    )
        .prop_map(|(is_allan, target, build, undoes)| Step {
            actor: if is_allan { allan() } else { partner() },
            target,
            build,
            undoes,
        });
    prop::collection::vec(step, 1..40)
}

fn everything(state: &State) -> Vec<Task> {
    let view = state.viewed_by(allan());
    view.tasks().chain(view.trash()).cloned().collect()
}

fn to_submission(state: &State, position: usize, step: &Step) -> Submission {
    let existing = everything(state);
    let target = existing
        .get(step.target % existing.len().max(1))
        .map_or(task_id(1), |task| task.id);
    let action = match step.undoes {
        Some(earlier) => Action::Undo {
            action: action_id(earlier),
        },
        None => (step.build.0)(target),
    };
    let hours = SignedDuration::from_hours(i64::try_from(position).unwrap());
    Submission {
        at: at(NOON).checked_add(hours).unwrap(),
        ..submission(position as u128, step.actor, action)
    }
}

fn through_json<T: serde::Serialize + serde::de::DeserializeOwned>(value: &T) -> T {
    serde_json::from_value(serde_json::to_value(value).unwrap()).unwrap()
}

proptest! {
    #[test]
    fn nothing_is_lost_when_stored_as_json(steps in steps()) {
        let mut state = two_projects();
        for (position, step) in steps.iter().enumerate() {
            let submission = to_submission(&state, position, step);
            prop_assert_eq!(&through_json(&submission), &submission);
            if let Ok(outcome) = state.apply(submission) {
                prop_assert_eq!(&through_json(&outcome), &outcome);
            }
        }
        for task in everything(&state) {
            prop_assert_eq!(&through_json(&task), &task);
        }
    }

    #[test]
    fn any_action_can_be_undone_exactly_or_was_refused(steps in steps()) {
        let mut state = two_projects();
        for (position, step) in steps.iter().enumerate() {
            let before = everything(&state);
            let submission = to_submission(&state, position, step);
            let Ok(outcome) = state.apply(submission.clone()) else {
                prop_assert_eq!(everything(&state), before);
                continue;
            };
            let is_undo = matches!(submission.action, Action::Undo { .. });
            if is_undo || outcome.changes.is_empty() {
                continue;
            }
            let mut undone = state.clone();
            let undo = Submission {
                id: action_id(5000),
                action: Action::Undo { action: submission.id },
                ..submission
            };
            prop_assert!(undone.apply(undo).is_ok());
            prop_assert_eq!(everything(&undone), before);
        }
    }

    #[test]
    fn resending_every_action_changes_nothing(steps in steps()) {
        let mut state = two_projects();
        let mut sent = Vec::new();
        for (position, step) in steps.iter().enumerate() {
            let submission = to_submission(&state, position, step);
            if let Ok(outcome) = state.apply(submission.clone()) {
                sent.push((submission, outcome));
            }
        }
        let settled = everything(&state);
        for (submission, first) in sent {
            prop_assert_eq!(state.apply(submission), Ok(first));
        }
        prop_assert_eq!(everything(&state), settled);
    }

    #[test]
    fn a_series_has_one_live_task_which_is_open_and_has_a_date(steps in steps()) {
        let mut state = two_projects();
        for (position, step) in steps.iter().enumerate() {
            let submission = to_submission(&state, position, step);
            let _ = state.apply(submission);
            let mut live = BTreeMap::new();
            for task in everything(&state) {
                if let Some(repeat) = task.repeat {
                    prop_assert!(task.due.is_some());
                    prop_assert_eq!(task.status, Status::Open);
                    *live.entry(repeat.series).or_insert(0) += 1;
                }
            }
            prop_assert!(live.values().all(|count| *count == 1));
        }
    }

    #[test]
    fn a_stranger_can_neither_change_nor_see_anything(steps in steps()) {
        let mut state = two_projects();
        for (position, step) in steps.iter().enumerate() {
            let submission = to_submission(&state, position, step);
            let intrusion = Submission {
                id: action_id(9000 + position as u128),
                actor: stranger(),
                ..submission.clone()
            };
            prop_assert!(state.apply(intrusion).is_err());
            let _ = state.apply(submission);
            let view = state.viewed_by(stranger());
            prop_assert_eq!(view.projects().count() + view.tasks().count() + view.trash().count(), 0);
        }
    }

    #[test]
    fn edits_to_different_fields_give_the_same_task_in_any_order(
        order in Just(vec![0_u128, 1, 2, 3, 4]).prop_shuffle(),
    ) {
        let task = task_id(1);
        let edits = |n: u128| match n {
            0 => Action::SetTitle { task, title: edit(title("Start"), title("One")) },
            1 => Action::SetDue { task, due: edit(None, Some(all_day("2027-01-05"))), applies_to: AppliesTo::ThisOccurrence },
            2 => Action::SetPriority { task, priority: edit(Priority::Normal, Priority::High) },
            3 => Action::EditNotes { task, based_on: action_id(1011), text: notes("Note") },
            _ => Action::AddChecklistItem { task, item: item(1), text: title("Step") },
        };
        let run = |order: &[u128]| {
            let mut state = two_projects();
            for n in order {
                assert!(submit(&mut state, *n, edits(*n)).unwrap().conflicts.is_empty());
            }
            everything(&state)
        };
        prop_assert_eq!(run(&order), run(&[0, 1, 2, 3, 4]));
    }
}
