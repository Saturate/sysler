use jiff::Timestamp;

use crate::{
    ChecklistChange, Due, Notes, Priority, ProjectChange, ProjectId, Repeat, Status, Task, TaskId,
    Title,
};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    pub changes: Vec<Change>,
    pub conflicts: Vec<Conflict>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Project(ProjectChange),
    Task(TaskChange),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskChange {
    pub project: ProjectId,
    pub task: TaskId,
    pub kind: TaskChangeKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskChangeKind {
    Created(Box<Task>),
    Removed(Box<Task>),
    Edited(TaskEdit),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskEdit {
    Title(Swap<Title>),
    Due(Swap<Option<Due>>),
    Repeat(Swap<Option<Repeat>>),
    Priority(Swap<Priority>),
    Status(Swap<Status>),
    Checklist(ChecklistChange),
    Notes(Swap<Notes>),
    Project(Swap<ProjectId>),
    Trashed(Swap<Option<Timestamp>>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swap<T> {
    pub from: T,
    pub to: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    Overwrote(Field),
    KeptBothNotes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Due,
    Repeat,
    Priority,
    ChecklistItem,
    ProjectName,
    Project,
}

impl<T: Clone> Swap<T> {
    pub(crate) fn inverse(&self) -> Self {
        Self {
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

impl TaskChange {
    pub(crate) fn inverse(&self, project: ProjectId) -> Self {
        Self {
            project,
            task: self.task,
            kind: match &self.kind {
                TaskChangeKind::Created(task) => TaskChangeKind::Removed(task.clone()),
                TaskChangeKind::Removed(task) => TaskChangeKind::Created(task.clone()),
                TaskChangeKind::Edited(edit) => TaskChangeKind::Edited(edit.inverse()),
            },
        }
    }

    pub(crate) fn is_about_trash(&self) -> bool {
        matches!(self.kind, TaskChangeKind::Edited(TaskEdit::Trashed(_)))
    }

    pub(crate) fn starts_from(&self, current: &Task) -> bool {
        match &self.kind {
            TaskChangeKind::Created(_) => false,
            TaskChangeKind::Removed(expected) => **expected == *current,
            TaskChangeKind::Edited(edit) => edit.starts_from(current),
        }
    }
}

impl TaskEdit {
    fn inverse(&self) -> Self {
        match self {
            Self::Title(swap) => Self::Title(swap.inverse()),
            Self::Due(swap) => Self::Due(swap.inverse()),
            Self::Repeat(swap) => Self::Repeat(swap.inverse()),
            Self::Priority(swap) => Self::Priority(swap.inverse()),
            Self::Status(swap) => Self::Status(swap.inverse()),
            Self::Checklist(change) => Self::Checklist(change.inverse()),
            Self::Notes(swap) => Self::Notes(swap.inverse()),
            Self::Project(swap) => Self::Project(swap.inverse()),
            Self::Trashed(swap) => Self::Trashed(swap.inverse()),
        }
    }

    fn starts_from(&self, task: &Task) -> bool {
        match self {
            Self::Title(swap) => swap.from == task.title,
            Self::Due(swap) => swap.from == task.due,
            Self::Repeat(swap) => swap.from == task.repeat,
            Self::Priority(swap) => swap.from == task.priority,
            Self::Status(swap) => swap.from == task.status,
            Self::Checklist(change) => change.starts_from(&task.checklist),
            Self::Notes(swap) => swap.from == task.notes,
            Self::Project(swap) => swap.from == task.project,
            Self::Trashed(swap) => swap.from == task.trashed_at,
        }
    }

    pub(crate) fn apply_to(&self, task: &mut Task) {
        match self {
            Self::Title(swap) => task.title = swap.to.clone(),
            Self::Due(swap) => task.due = swap.to.clone(),
            Self::Repeat(swap) => task.repeat = swap.to.clone(),
            Self::Priority(swap) => task.priority = swap.to,
            Self::Status(swap) => task.status = swap.to,
            Self::Checklist(change) => change.apply_to(&mut task.checklist),
            Self::Notes(swap) => task.notes = swap.to.clone(),
            Self::Project(swap) => task.project = swap.to,
            Self::Trashed(swap) => task.trashed_at = swap.to,
        }
    }
}

impl Outcome {
    pub fn task_changes(&self) -> impl DoubleEndedIterator<Item = &TaskChange> {
        self.changes.iter().filter_map(|change| match change {
            Change::Task(change) => Some(change),
            Change::Project(_) => None,
        })
    }

    pub(crate) fn changed(task: &Task, edit: TaskEdit) -> Self {
        Self::default().editing(task, edit)
    }

    pub(crate) fn editing(self, task: &Task, edit: TaskEdit) -> Self {
        self.with(task, TaskChangeKind::Edited(edit))
    }

    pub(crate) fn creating(self, task: Task) -> Self {
        self.with(&task, TaskChangeKind::Created(Box::new(task.clone())))
    }

    fn with(mut self, task: &Task, kind: TaskChangeKind) -> Self {
        self.changes.push(Change::Task(TaskChange {
            project: task.project,
            task: task.id,
            kind,
        }));
        self
    }

    pub(crate) fn overwriting(mut self, field: Field, overwrites: bool) -> Self {
        if overwrites {
            self.conflicts.push(Conflict::Overwrote(field));
        }
        self
    }
}
