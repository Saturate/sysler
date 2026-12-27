use std::{collections::BTreeMap, fmt};

use jiff::Timestamp;

use crate::{
    Action, ActionId, Change, Outcome, OutsideCalendar, Project, ProjectChangeKind, ProjectId,
    Submission, Task, TaskChangeKind, TaskId, UserId,
};

#[derive(Debug, Clone, Default)]
pub struct State {
    pub(crate) projects: BTreeMap<ProjectId, Project>,
    pub(crate) tasks: BTreeMap<TaskId, Task>,
    pub(crate) log: Vec<Applied>,
    log_index: BTreeMap<ActionId, usize>,
}

#[derive(Debug, Clone)]
pub(crate) struct Applied {
    pub(crate) submission: Submission,
    pub(crate) outcome: Outcome,
    undone: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotFound,
    NotAllowed,
    LastOwner,
    IdTaken,
    ActionIdReused,
    RepeatNeedsDueDate,
    TaskIsDone,
    TaskInTrash,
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
        self.authorize(&submission)?;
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

    fn applied(&self, id: ActionId) -> Option<&Applied> {
        self.log_index.get(&id).and_then(|at| self.log.get(*at))
    }

    fn mark_undone(&mut self, id: ActionId) {
        let position = self.log_index.get(&id).copied();
        if let Some(applied) = position.and_then(|at| self.log.get_mut(at)) {
            applied.undone = true;
        }
    }

    pub(crate) fn existing(&self, id: TaskId, now: Timestamp) -> Result<&Task, Refusal> {
        self.tasks
            .get(&id)
            .filter(|task| !task.is_gone_from_trash(now))
            .ok_or(Refusal::NotFound)
    }

    pub(crate) fn active(&self, id: TaskId, now: Timestamp) -> Result<&Task, Refusal> {
        let task = self.existing(id, now)?;
        match task.trashed_at {
            Some(_) => Err(Refusal::TaskInTrash),
            None => Ok(task),
        }
    }

    pub(crate) fn existing_project(&self, id: ProjectId) -> Result<&Project, Refusal> {
        self.projects.get(&id).ok_or(Refusal::NotFound)
    }

    pub(crate) fn undoable(&self, action: ActionId, actor: UserId) -> Result<&Outcome, Refusal> {
        self.applied(action)
            .filter(|applied| applied.can_be_undone_by(actor))
            .map(|applied| &applied.outcome)
            .ok_or(Refusal::NothingToUndo)
    }

    fn perform(&mut self, change: &Change) {
        match change {
            Change::Project(change) => match &change.kind {
                ProjectChangeKind::Created(project) => {
                    self.projects.insert(change.project, (**project).clone());
                }
                kind => {
                    if let Some(project) = self.projects.get_mut(&change.project) {
                        project.perform(kind);
                    }
                }
            },
            Change::Task(change) => match &change.kind {
                TaskChangeKind::Created(task) => {
                    self.tasks.insert(change.task, (**task).clone());
                }
                TaskChangeKind::Removed(_) => {
                    self.tasks.remove(&change.task);
                }
                TaskChangeKind::Edited(edit) => {
                    if let Some(task) = self.tasks.get_mut(&change.task) {
                        edit.apply_to(task);
                    }
                }
            },
        }
    }
}

impl Applied {
    fn can_be_undone_by(&self, actor: UserId) -> bool {
        self.submission.actor == actor
            && !self.undone
            && self.outcome.task_changes().next().is_some()
            && !matches!(self.submission.action, Action::Undo { .. })
    }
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
            Self::NotAllowed => "your role in this project does not allow that",
            Self::LastOwner => "a project needs at least one owner",
            Self::IdTaken => "that ID is already in use",
            Self::ActionIdReused => "that action ID was used for something else",
            Self::RepeatNeedsDueDate => "a repeating task needs a due date",
            Self::TaskIsDone => "the task is already done",
            Self::TaskInTrash => "the task is in the trash",
            Self::OutsideCalendar => "the date is outside the supported calendar",
            Self::NothingToUndo => "there is nothing to undo",
            Self::ChangedSince => "it was changed again since, so it cannot be undone",
        })
    }
}

impl std::error::Error for Refusal {}
