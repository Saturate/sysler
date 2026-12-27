use std::{collections::BTreeMap, fmt};

use jiff::Timestamp;

use crate::{
    Action, ActionId, Change, ChangeKind, ChecklistChange, ChecklistItem, ChecklistItemId, Edit,
    Field, Outcome, OutsideCalendar, Repeat, RepeatRule, SeriesId, Status, Submission, Swap, Task,
    TaskEdit, TaskId, UserId,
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
    undone: bool,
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
    RepeatNeedsDueDate,
    TaskIsDone,
    OutsideCalendar,
    NothingToUndo,
    ChangedSince,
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
        if let Action::Undo { action } = &submission.action {
            self.mark_undone(*action);
        }
        self.log_index.insert(submission.id, self.log.len());
        self.log.push(Applied {
            submission,
            outcome: outcome.clone(),
            undone: false,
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

    fn mark_undone(&mut self, id: ActionId) {
        let position = self.log_index.get(&id).copied();
        if let Some(applied) = position.and_then(|at| self.log.get_mut(at)) {
            applied.undone = true;
        }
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
                let created = ChangeKind::Created(Box::new(Task::new(*task, title.clone())));
                Ok(Outcome::default().and(*task, created))
            }
            Action::SetTitle { task, title } => {
                let task = self.existing(*task)?;
                Ok(edited(
                    task.id,
                    &task.title,
                    title,
                    Field::Title,
                    TaskEdit::Title,
                ))
            }
            Action::SetDue { task, due } => {
                let task = self.existing(*task)?;
                if task.repeat.is_some() && due.to.is_none() {
                    return Err(Refusal::RepeatNeedsDueDate);
                }
                Ok(edited(task.id, &task.due, due, Field::Due, TaskEdit::Due))
            }
            Action::SetRepeat { task, repeat } => {
                set_repeat(self.existing(*task)?, repeat, submission.id)
            }
            Action::SetPriority { task, priority } => {
                let task = self.existing(*task)?;
                Ok(edited(
                    task.id,
                    &task.priority,
                    priority,
                    Field::Priority,
                    TaskEdit::Priority,
                ))
            }
            Action::CompleteTask { task, completed_at } => {
                let completed_at = (*completed_at).min(submission.at);
                self.complete(self.existing(*task)?, completed_at, submission.actor)
            }
            Action::ReopenTask { task } => {
                let task = self.existing(*task)?;
                Ok(match task.status {
                    Status::Open => Outcome::default(),
                    from @ Status::Done { .. } => {
                        let to = Status::Open;
                        Outcome::changed(task.id, TaskEdit::Status(Swap { from, to }))
                    }
                })
            }
            Action::AddChecklistItem { task, item, text } => {
                let task = self.existing(*task)?;
                if task.checklist.iter().any(|existing| existing.id == *item) {
                    return Err(Refusal::IdTaken);
                }
                let added = ChecklistItem {
                    id: *item,
                    text: text.clone(),
                    done: false,
                };
                Ok(checklist_changed(
                    task,
                    *item,
                    task.checklist.len(),
                    None,
                    Some(added),
                ))
            }
            Action::RenameChecklistItem { task, item, text } => {
                let task = self.existing(*task)?;
                let (position, current) = checklist_item(task, *item)?;
                let renamed = ChecklistItem {
                    text: text.to.clone(),
                    ..current.clone()
                };
                let overwrites = current.text != text.seen && current.text != text.to;
                Ok(
                    checklist_changed(task, *item, position, Some(current), Some(renamed))
                        .overwriting(Field::ChecklistItem, overwrites),
                )
            }
            Action::SetChecklistItemDone { task, item, done } => {
                let task = self.existing(*task)?;
                let (position, current) = checklist_item(task, *item)?;
                let ticked = ChecklistItem {
                    done: *done,
                    ..current.clone()
                };
                Ok(checklist_changed(
                    task,
                    *item,
                    position,
                    Some(current),
                    Some(ticked),
                ))
            }
            Action::RemoveChecklistItem { task, item } => {
                let task = self.existing(*task)?;
                let (position, current) = checklist_item(task, *item)?;
                Ok(checklist_changed(
                    task,
                    *item,
                    position,
                    Some(current),
                    None,
                ))
            }
            Action::Undo { action } => self.undo(*action, submission.actor),
        }
    }

    fn complete(&self, task: &Task, at: Timestamp, by: UserId) -> Result<Outcome, Refusal> {
        if task.status != Status::Open {
            return Ok(Outcome::default());
        }
        let done = TaskEdit::Status(Swap {
            from: Status::Open,
            to: Status::Done { at, by },
        });
        let outcome = Outcome::changed(task.id, done);
        let (Some(repeat), Some(due)) = (&task.repeat, &task.due) else {
            return Ok(outcome);
        };
        let upcoming = repeat.after(due, at)?;
        let next = task.following(upcoming.task_id_following(task.id), upcoming);
        if self.tasks.contains_key(&next.id) {
            return Err(Refusal::IdTaken);
        }
        let handed_over = TaskEdit::Repeat(Swap {
            from: Some(repeat.clone()),
            to: None,
        });
        Ok(outcome
            .and(task.id, ChangeKind::Edited(handed_over))
            .and(next.id, ChangeKind::Created(Box::new(next))))
    }

    fn undo(&self, action: ActionId, actor: UserId) -> Result<Outcome, Refusal> {
        let applied = self
            .applied(action)
            .filter(|applied| applied.can_be_undone_by(actor))
            .ok_or(Refusal::NothingToUndo)?;
        let changes: Vec<Change> = applied
            .outcome
            .changes
            .iter()
            .rev()
            .map(Change::inverse)
            .collect();
        let is_current = |change: &Change| change.starts_from(self.tasks.get(&change.task));
        if !changes.iter().all(is_current) {
            return Err(Refusal::ChangedSince);
        }
        Ok(Outcome {
            changes,
            conflicts: Vec::new(),
        })
    }

    fn perform(&mut self, change: &Change) {
        match &change.kind {
            ChangeKind::Created(task) => {
                self.tasks.insert(change.task, (**task).clone());
            }
            ChangeKind::Removed(_) => {
                self.tasks.remove(&change.task);
            }
            ChangeKind::Edited(edit) => {
                if let Some(task) = self.tasks.get_mut(&change.task) {
                    edit.apply_to(task);
                }
            }
        }
    }
}

impl Applied {
    fn can_be_undone_by(&self, actor: UserId) -> bool {
        self.submission.actor == actor
            && !self.undone
            && !self.outcome.changes.is_empty()
            && !matches!(self.submission.action, Action::Undo { .. })
    }
}

fn set_repeat(
    task: &Task,
    edit: &Edit<Option<RepeatRule>>,
    action: ActionId,
) -> Result<Outcome, Refusal> {
    let current = task.repeat.as_ref().map(|repeat| repeat.rule);
    let overwrites = current != edit.seen && current != edit.to;
    let mut outcome = Outcome::default();
    let repeat = match edit.to {
        None => None,
        Some(_) if task.status != Status::Open => return Err(Refusal::TaskIsDone),
        Some(rule) => {
            let due = task.due.as_ref().ok_or(Refusal::RepeatNeedsDueDate)?;
            let scheduled = rule.first_due(due)?;
            if scheduled != *due {
                outcome = Outcome::changed(
                    task.id,
                    TaskEdit::Due(Swap {
                        from: Some(due.clone()),
                        to: Some(scheduled.clone()),
                    }),
                );
            }
            Some(Repeat {
                series: task
                    .repeat
                    .as_ref()
                    .map_or_else(|| SeriesId::from(action.as_uuid()), |repeat| repeat.series),
                rule,
                scheduled,
            })
        }
    };
    if repeat != task.repeat {
        let swap = Swap {
            from: task.repeat.clone(),
            to: repeat,
        };
        outcome = outcome.and(task.id, ChangeKind::Edited(TaskEdit::Repeat(swap)));
    }
    Ok(outcome.overwriting(Field::Repeat, overwrites))
}

fn checklist_item(task: &Task, id: ChecklistItemId) -> Result<(usize, &ChecklistItem), Refusal> {
    task.checklist
        .iter()
        .enumerate()
        .find(|(_, item)| item.id == id)
        .ok_or(Refusal::NotFound)
}

fn checklist_changed(
    task: &Task,
    item: ChecklistItemId,
    position: usize,
    from: Option<&ChecklistItem>,
    to: Option<ChecklistItem>,
) -> Outcome {
    if from == to.as_ref() {
        return Outcome::default();
    }
    let swap = Swap {
        from: from.cloned(),
        to,
    };
    let change = ChecklistChange {
        item,
        position,
        swap,
    };
    Outcome::changed(task.id, TaskEdit::Checklist(change))
}

fn edited<T: Clone + PartialEq>(
    task: TaskId,
    current: &T,
    edit: &Edit<T>,
    field: Field,
    kind: fn(Swap<T>) -> TaskEdit,
) -> Outcome {
    if *current == edit.to {
        return Outcome::default();
    }
    let swap = Swap {
        from: current.clone(),
        to: edit.to.clone(),
    };
    Outcome::changed(task, kind(swap)).overwriting(field, *current != edit.seen)
}

impl From<OutsideCalendar> for Refusal {
    fn from(_: OutsideCalendar) -> Self {
        Self::OutsideCalendar
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "not found",
            Self::IdTaken => "that ID is already in use",
            Self::ActionIdReused => "that action ID was used for something else",
            Self::RepeatNeedsDueDate => "a repeating task needs a due date",
            Self::TaskIsDone => "the task is already done",
            Self::OutsideCalendar => "the date is outside the supported calendar",
            Self::NothingToUndo => "there is nothing to undo",
            Self::ChangedSince => "it was changed again since, so it cannot be undone",
        })
    }
}

impl std::error::Error for Refusal {}
