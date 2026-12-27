use crate::{ChecklistChange, Due, Priority, Repeat, Status, Task, TaskId, Title};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    pub changes: Vec<Change>,
    pub conflicts: Vec<Conflict>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub task: TaskId,
    pub kind: ChangeKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeKind {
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Swap<T> {
    pub from: T,
    pub to: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    Overwrote(Field),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Due,
    Repeat,
    Priority,
    ChecklistItem,
}

impl<T: Clone> Swap<T> {
    pub(crate) fn inverse(&self) -> Self {
        Self {
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

impl Change {
    pub(crate) fn inverse(&self) -> Self {
        Self {
            task: self.task,
            kind: match &self.kind {
                ChangeKind::Created(task) => ChangeKind::Removed(task.clone()),
                ChangeKind::Removed(task) => ChangeKind::Created(task.clone()),
                ChangeKind::Edited(edit) => ChangeKind::Edited(edit.inverse()),
            },
        }
    }

    pub(crate) fn starts_from(&self, current: Option<&Task>) -> bool {
        match (&self.kind, current) {
            (ChangeKind::Created(_), None) => true,
            (ChangeKind::Removed(expected), Some(task)) => **expected == *task,
            (ChangeKind::Edited(edit), Some(task)) => edit.starts_from(task),
            _ => false,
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
        }
    }
}

impl Outcome {
    pub(crate) fn changed(task: TaskId, edit: TaskEdit) -> Self {
        Self::default().and(task, ChangeKind::Edited(edit))
    }

    pub(crate) fn and(mut self, task: TaskId, kind: ChangeKind) -> Self {
        self.changes.push(Change { task, kind });
        self
    }

    pub(crate) fn overwriting(mut self, field: Field, overwrites: bool) -> Self {
        if overwrites {
            self.conflicts.push(Conflict::Overwrote(field));
        }
        self
    }
}
