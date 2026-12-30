use std::collections::BTreeSet;

use jiff::{Timestamp, civil::Time};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use crate::{
    ActionId, ChecklistItemId, ColumnId, Due, LabelId, NotesText, Placement, Priority, ProjectId,
    Rank, RemindWhenUnassigned, Reminder, RepeatRule, Role, TaskId, Title, Turns, UserId,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Submission {
    pub id: ActionId,
    pub actor: UserId,
    #[schema(value_type = String, format = DateTime)]
    pub at: Timestamp,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Edit<T> {
    #[serde(deserialize_with = "must_be_present")]
    #[schema(required = true)]
    pub seen: T,
    #[serde(deserialize_with = "must_be_present")]
    #[schema(required = true)]
    pub to: T,
}

fn must_be_present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    T::deserialize(deserializer)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AppliesTo {
    ThisOccurrence,
    WholeSeries,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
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
    AddColumn {
        project: ProjectId,
        column: ColumnId,
        name: Title,
        rank: Rank,
    },
    RenameColumn {
        project: ProjectId,
        column: ColumnId,
        name: Edit<Title>,
    },
    MoveColumn {
        project: ProjectId,
        column: ColumnId,
        rank: Edit<Rank>,
    },
    RemoveColumn {
        project: ProjectId,
        column: ColumnId,
    },
    SetDoneColumn {
        project: ProjectId,
        column: Edit<Option<ColumnId>>,
    },
    SetUnassignedReminders {
        project: ProjectId,
        remind: Edit<RemindWhenUnassigned>,
    },
    SetWholeDayReminderTime {
        project: ProjectId,
        #[schema(value_type = Edit<String>)]
        time: Edit<Time>,
    },
    AddLabel {
        project: ProjectId,
        label: LabelId,
        name: Title,
    },
    RenameLabel {
        project: ProjectId,
        label: LabelId,
        name: Edit<Title>,
    },
    RemoveLabel {
        project: ProjectId,
        label: LabelId,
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
    SetTurns {
        task: TaskId,
        turns: Edit<Option<Turns>>,
    },
    SetPriority {
        task: TaskId,
        priority: Edit<Priority>,
    },
    SetReminder {
        task: TaskId,
        reminder: Edit<Option<Reminder>>,
    },
    CompleteTask {
        task: TaskId,
        #[schema(value_type = String, format = DateTime)]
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
    MoveChecklistItem {
        task: TaskId,
        item: ChecklistItemId,
        #[serde(deserialize_with = "must_be_present")]
        #[schema(required = true)]
        after: Option<ChecklistItemId>,
    },
    RemoveChecklistItem {
        task: TaskId,
        item: ChecklistItemId,
    },
    EditNotes {
        task: TaskId,
        based_on: ActionId,
        text: NotesText,
    },
    ResolveNotes {
        task: TaskId,
        resolves: BTreeSet<ActionId>,
        text: NotesText,
    },
    MoveTask {
        task: TaskId,
        project: Edit<ProjectId>,
    },
    MoveCard {
        task: TaskId,
        placement: Edit<Placement>,
        #[schema(value_type = String, format = DateTime)]
        moved_at: Timestamp,
    },
    SetLabel {
        task: TaskId,
        label: LabelId,
        on: bool,
    },
    SetAssignee {
        task: TaskId,
        user: UserId,
        assigned: bool,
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct References {
    pub projects: BTreeSet<ProjectId>,
    pub tasks: BTreeSet<TaskId>,
    pub undoes: Option<ActionId>,
}

impl Action {
    pub fn changes_access(&self) -> bool {
        matches!(self, Self::SetMember { .. } | Self::RemoveMember { .. })
    }

    pub fn references(&self) -> References {
        let mut references = References::default();
        match self {
            Self::CreateProject { project, .. }
            | Self::RenameProject { project, .. }
            | Self::ArchiveProject { project, .. }
            | Self::SetMember { project, .. }
            | Self::RemoveMember { project, .. }
            | Self::AddColumn { project, .. }
            | Self::RenameColumn { project, .. }
            | Self::MoveColumn { project, .. }
            | Self::RemoveColumn { project, .. }
            | Self::SetDoneColumn { project, .. }
            | Self::SetUnassignedReminders { project, .. }
            | Self::SetWholeDayReminderTime { project, .. }
            | Self::AddLabel { project, .. }
            | Self::RenameLabel { project, .. }
            | Self::RemoveLabel { project, .. } => {
                references.projects.insert(*project);
            }
            Self::CreateTask { project, task, .. } => {
                references.projects.insert(*project);
                references.tasks.insert(*task);
            }
            Self::MoveTask { task, project } => {
                references.projects.insert(project.to);
                references.tasks.insert(*task);
            }
            Self::SetTitle { task, .. }
            | Self::SetDue { task, .. }
            | Self::SetRepeat { task, .. }
            | Self::SetTurns { task, .. }
            | Self::SetPriority { task, .. }
            | Self::SetReminder { task, .. }
            | Self::CompleteTask { task, .. }
            | Self::ReopenTask { task }
            | Self::AddChecklistItem { task, .. }
            | Self::RenameChecklistItem { task, .. }
            | Self::SetChecklistItemDone { task, .. }
            | Self::MoveChecklistItem { task, .. }
            | Self::RemoveChecklistItem { task, .. }
            | Self::EditNotes { task, .. }
            | Self::ResolveNotes { task, .. }
            | Self::MoveCard { task, .. }
            | Self::SetLabel { task, .. }
            | Self::SetAssignee { task, .. }
            | Self::DeleteTask { task }
            | Self::RestoreTask { task } => {
                references.tasks.insert(*task);
            }
            Self::Undo { action } => references.undoes = Some(*action),
        }
        references
    }
}
