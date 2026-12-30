use std::collections::BTreeSet;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ChecklistChange, ChecklistMove, Due, LabelId, Notes, Placement, Priority, ProjectChange,
    ProjectId, References, Reminder, Repeat, Status, Task, TaskId, Title, UserId,
};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
pub struct Outcome {
    pub changes: Vec<Change>,
    pub conflicts: Vec<Conflict>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "of", rename_all = "snake_case")]
pub enum Change {
    Project(ProjectChange),
    Task(TaskChange),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct TaskChange {
    pub project: ProjectId,
    pub task: TaskId,
    pub kind: TaskChangeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TaskChangeKind {
    Created(Box<Task>),
    Removed(Box<Task>),
    Edited(TaskEdit),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "field", rename_all = "snake_case")]
pub enum TaskEdit {
    Title(Swap<Title>),
    Due(Swap<Option<Due>>),
    Repeat(Swap<Option<Repeat>>),
    Priority(Swap<Priority>),
    Reminder(Swap<Option<Reminder>>),
    ReminderSetBy(Swap<Option<UserId>>),
    Status(Swap<Status>),
    Checklist(ChecklistChange),
    ChecklistOrder(ChecklistMove),
    Notes(Swap<Notes>),
    Project(Swap<ProjectId>),
    Placement(Swap<Placement>),
    Label {
        label: LabelId,
        on: Swap<bool>,
    },
    Assignee {
        user: UserId,
        assigned: Swap<bool>,
    },
    #[schema(value_type = Swap<Option<String>>)]
    Trashed(Swap<Option<Timestamp>>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Swap<T> {
    pub from: T,
    pub to: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Conflict {
    Overwrote { field: Field },
    KeptBothNotes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Title,
    Due,
    Repeat,
    Turns,
    Priority,
    Reminder,
    ChecklistItem,
    ProjectName,
    Project,
    Placement,
    ColumnName,
    ColumnOrder,
    DoneColumn,
    LabelName,
    UnassignedReminders,
    WholeDayReminderTime,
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
            Self::Reminder(swap) => Self::Reminder(swap.inverse()),
            Self::ReminderSetBy(swap) => Self::ReminderSetBy(swap.inverse()),
            Self::Status(swap) => Self::Status(swap.inverse()),
            Self::Checklist(change) => Self::Checklist(change.inverse()),
            Self::ChecklistOrder(moved) => Self::ChecklistOrder(moved.inverse()),
            Self::Notes(swap) => Self::Notes(swap.inverse()),
            Self::Project(swap) => Self::Project(swap.inverse()),
            Self::Placement(swap) => Self::Placement(swap.inverse()),
            Self::Label { label, on } => Self::Label {
                label: *label,
                on: on.inverse(),
            },
            Self::Assignee { user, assigned } => Self::Assignee {
                user: *user,
                assigned: assigned.inverse(),
            },
            Self::Trashed(swap) => Self::Trashed(swap.inverse()),
        }
    }

    fn starts_from(&self, task: &Task) -> bool {
        match self {
            Self::Title(swap) => swap.from == task.title,
            Self::Due(swap) => swap.from == task.due,
            Self::Repeat(swap) => swap.from == task.repeat,
            Self::Priority(swap) => swap.from == task.priority,
            Self::Reminder(swap) => swap.from == task.reminder,
            Self::ReminderSetBy(swap) => swap.from == task.reminder_set_by,
            Self::Status(swap) => swap.from == task.status,
            Self::Checklist(change) => change.starts_from(&task.checklist),
            Self::ChecklistOrder(moved) => moved.starts_from(&task.checklist),
            Self::Notes(swap) => swap.from == task.notes,
            Self::Project(swap) => swap.from == task.project,
            Self::Placement(swap) => swap.from == task.placement,
            Self::Label { label, on } => on.from == task.labels.contains(label),
            Self::Assignee { user, assigned } => assigned.from == task.assignees.contains(user),
            Self::Trashed(swap) => swap.from == task.trashed_at,
        }
    }

    pub(crate) fn apply_to(&self, task: &mut Task) {
        match self {
            Self::Title(swap) => task.title = swap.to.clone(),
            Self::Due(swap) => task.due = swap.to.clone(),
            Self::Repeat(swap) => task.repeat = swap.to.clone(),
            Self::Priority(swap) => task.priority = swap.to,
            Self::Reminder(swap) => task.reminder = swap.to,
            Self::ReminderSetBy(swap) => task.reminder_set_by = swap.to,
            Self::Status(swap) => task.status = swap.to,
            Self::Checklist(change) => change.apply_to(&mut task.checklist),
            Self::ChecklistOrder(moved) => moved.apply_to(&mut task.checklist),
            Self::Notes(swap) => task.notes = swap.to.clone(),
            Self::Project(swap) => task.project = swap.to,
            Self::Placement(swap) => task.placement = swap.to.clone(),
            Self::Label { label, on } => set_membership(&mut task.labels, *label, on.to),
            Self::Assignee { user, assigned } => {
                set_membership(&mut task.assignees, *user, assigned.to);
            }
            Self::Trashed(swap) => task.trashed_at = swap.to,
        }
    }
}

fn set_membership<T: Ord>(set: &mut BTreeSet<T>, item: T, belongs: bool) {
    if belongs {
        set.insert(item);
    } else {
        set.remove(&item);
    }
}

impl Outcome {
    pub fn references(&self) -> References {
        let mut references = References::default();
        for change in &self.changes {
            match change {
                Change::Project(change) => {
                    references.projects.insert(change.project);
                }
                Change::Task(change) => {
                    references.projects.insert(change.project);
                    references.tasks.insert(change.task);
                    if let TaskChangeKind::Edited(TaskEdit::Project(moved)) = &change.kind {
                        references.projects.extend([moved.from, moved.to]);
                    }
                }
            }
        }
        references
    }

    pub fn touched_tasks(&self) -> BTreeSet<(ProjectId, TaskId)> {
        self.task_changes()
            .flat_map(|change| {
                let moved = match &change.kind {
                    TaskChangeKind::Edited(TaskEdit::Project(moved)) => vec![moved.from, moved.to],
                    _ => vec![change.project],
                };
                moved.into_iter().map(|project| (project, change.task))
            })
            .collect()
    }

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
            self.conflicts.push(Conflict::Overwrote { field });
        }
        self
    }
}
