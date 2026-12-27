use std::{collections::BTreeMap, fmt};

use crate::{
    Action, ActionId, Change, ChangeKind, Conflict, Edit, Field, Outcome, Status, Submission, Swap,
    Task, TaskId,
};

#[derive(Debug, Clone, Default)]
pub struct State {
    tasks: BTreeMap<TaskId, Task>,
    log: Vec<Applied>,
    log_index: BTreeMap<ActionId, usize>,
}

#[derive(Debug, Clone)]
struct Applied {
    submission: Submission,
    outcome: Outcome,
}

#[derive(Debug, Clone, Copy)]
pub struct HistoryEntry<'a> {
    pub submission: &'a Submission,
    pub change: &'a Change,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotFound,
    IdTaken,
    ActionIdReused,
}

impl State {
    pub fn apply(&mut self, submission: Submission) -> Result<Outcome, Refusal> {
        if let Some(first) = self.applied(submission.id) {
            let is_resend = first.submission.actor == submission.actor
                && first.submission.action == submission.action;
            return if is_resend {
                Ok(first.outcome.clone())
            } else {
                Err(Refusal::ActionIdReused)
            };
        }
        let outcome = self.plan(&submission)?;
        for change in &outcome.changes {
            self.perform(change);
        }
        self.log_index.insert(submission.id, self.log.len());
        self.log.push(Applied {
            submission,
            outcome: outcome.clone(),
        });
        Ok(outcome)
    }

    pub fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.get(&id)
    }

    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.tasks.values()
    }

    pub fn history(&self, task: TaskId) -> impl Iterator<Item = HistoryEntry<'_>> {
        self.log.iter().flat_map(move |applied| {
            applied
                .outcome
                .changes
                .iter()
                .filter(move |change| change.task == task)
                .map(|change| HistoryEntry {
                    submission: &applied.submission,
                    change,
                })
        })
    }

    fn applied(&self, id: ActionId) -> Option<&Applied> {
        self.log_index.get(&id).and_then(|at| self.log.get(*at))
    }

    fn existing(&self, id: TaskId) -> Result<&Task, Refusal> {
        self.tasks.get(&id).ok_or(Refusal::NotFound)
    }

    fn plan(&self, submission: &Submission) -> Result<Outcome, Refusal> {
        match &submission.action {
            Action::CreateTask { task, title } => {
                if self.tasks.contains_key(task) {
                    return Err(Refusal::IdTaken);
                }
                let created = Task::new(*task, title.clone());
                Ok(changed(*task, ChangeKind::Created(Box::new(created))))
            }
            Action::SetTitle { task, title } => {
                let current = &self.existing(*task)?.title;
                Ok(edited(
                    *task,
                    current,
                    title,
                    Field::Title,
                    ChangeKind::Title,
                ))
            }
            Action::SetDue { task, due } => {
                let current = &self.existing(*task)?.due;
                Ok(edited(*task, current, due, Field::Due, ChangeKind::Due))
            }
            Action::SetPriority { task, priority } => {
                let current = &self.existing(*task)?.priority;
                Ok(edited(
                    *task,
                    current,
                    priority,
                    Field::Priority,
                    ChangeKind::Priority,
                ))
            }
            Action::CompleteTask { task, completed_at } => match self.existing(*task)?.status {
                Status::Done { .. } => Ok(Outcome::default()),
                Status::Open => Ok(changed(
                    *task,
                    ChangeKind::Status(Swap {
                        from: Status::Open,
                        to: Status::Done {
                            at: (*completed_at).min(submission.at),
                            by: submission.actor,
                        },
                    }),
                )),
            },
            Action::ReopenTask { task } => match self.existing(*task)?.status {
                Status::Open => Ok(Outcome::default()),
                from @ Status::Done { .. } => Ok(changed(
                    *task,
                    ChangeKind::Status(Swap {
                        from,
                        to: Status::Open,
                    }),
                )),
            },
        }
    }

    fn perform(&mut self, change: &Change) {
        if let ChangeKind::Created(task) = &change.kind {
            self.tasks.insert(change.task, (**task).clone());
            return;
        }
        let Some(task) = self.tasks.get_mut(&change.task) else {
            return;
        };
        match &change.kind {
            ChangeKind::Created(_) => {}
            ChangeKind::Title(swap) => task.title = swap.to.clone(),
            ChangeKind::Due(swap) => task.due = swap.to.clone(),
            ChangeKind::Priority(swap) => task.priority = swap.to,
            ChangeKind::Status(swap) => task.status = swap.to,
        }
    }
}

fn changed(task: TaskId, kind: ChangeKind) -> Outcome {
    Outcome {
        changes: vec![Change { task, kind }],
        conflicts: Vec::new(),
    }
}

fn edited<T: Clone + PartialEq>(
    task: TaskId,
    current: &T,
    edit: &Edit<T>,
    field: Field,
    kind: fn(Swap<T>) -> ChangeKind,
) -> Outcome {
    if *current == edit.to {
        return Outcome::default();
    }
    let swap = Swap {
        from: current.clone(),
        to: edit.to.clone(),
    };
    let mut outcome = changed(task, kind(swap));
    if *current != edit.seen {
        outcome.conflicts.push(Conflict::Overwrote(field));
    }
    outcome
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "not found",
            Self::IdTaken => "that ID is already in use",
            Self::ActionIdReused => "that action ID was used for something else",
        })
    }
}

impl std::error::Error for Refusal {}
