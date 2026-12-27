use std::collections::BTreeSet;

use jiff::Timestamp;

use crate::{
    ActionId, ChecklistItemId, Due, Priority, ProjectId, RepeatRule, Role, TaskId, Title, UserId,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    pub id: ActionId,
    pub actor: UserId,
    pub at: Timestamp,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit<T> {
    pub seen: T,
    pub to: T,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppliesTo {
    ThisOccurrence,
    WholeSeries,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    CreateProject {
        project: ProjectId,
        name: Title,
    },
    RenameProject {
        project: ProjectId,
        name: Edit<Title>,
    },
    ArchiveProject {
        project: ProjectId,
        archived: bool,
    },
    SetMember {
        project: ProjectId,
        user: UserId,
        role: Role,
    },
    RemoveMember {
        project: ProjectId,
        user: UserId,
    },
    CreateTask {
        project: ProjectId,
        task: TaskId,
        title: Title,
    },
    SetTitle {
        task: TaskId,
        title: Edit<Title>,
    },
    SetDue {
        task: TaskId,
        due: Edit<Option<Due>>,
        applies_to: AppliesTo,
    },
    SetRepeat {
        task: TaskId,
        repeat: Edit<Option<RepeatRule>>,
    },
    SetPriority {
        task: TaskId,
        priority: Edit<Priority>,
    },
    CompleteTask {
        task: TaskId,
        completed_at: Timestamp,
    },
    ReopenTask {
        task: TaskId,
    },
    AddChecklistItem {
        task: TaskId,
        item: ChecklistItemId,
        text: Title,
    },
    RenameChecklistItem {
        task: TaskId,
        item: ChecklistItemId,
        text: Edit<Title>,
    },
    SetChecklistItemDone {
        task: TaskId,
        item: ChecklistItemId,
        done: bool,
    },
    RemoveChecklistItem {
        task: TaskId,
        item: ChecklistItemId,
    },
    EditNotes {
        task: TaskId,
        based_on: ActionId,
        text: String,
    },
    ResolveNotes {
        task: TaskId,
        resolves: BTreeSet<ActionId>,
        text: String,
    },
    MoveTask {
        task: TaskId,
        project: Edit<ProjectId>,
    },
    DeleteTask {
        task: TaskId,
    },
    RestoreTask {
        task: TaskId,
    },
    Undo {
        action: ActionId,
    },
}
