use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    Board, Column, ColumnId, LabelId, ProjectId, RemindWhenUnassigned, ReminderSettings, Swap,
    Task, Title, UserId,
};
use jiff::civil::Time;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Project {
    pub id: ProjectId,
    pub name: Title,
    pub archived: bool,
    #[schema(value_type = HashMap<String, Role>)]
    members: BTreeMap<UserId, Role>,
    #[serde(default)]
    #[schema(required = true)]
    pub board: Board,
    #[serde(default)]
    #[schema(required = true)]
    pub reminders: ReminderSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Viewer,
    Editor,
    Owner,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ProjectChange {
    pub project: ProjectId,
    pub kind: ProjectChangeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProjectChangeKind {
    Created(Box<Project>),
    Name(Swap<Title>),
    Archived(Swap<bool>),
    Member {
        user: UserId,
        role: Swap<Option<Role>>,
    },
    Column {
        column: ColumnId,
        swap: Swap<Option<Column>>,
    },
    DoneColumn(Swap<Option<ColumnId>>),
    UnassignedReminders(Swap<RemindWhenUnassigned>),
    #[schema(value_type = Swap<String>)]
    WholeDayReminderTime(Swap<Time>),
    Label {
        label: LabelId,
        name: Swap<Option<Title>>,
    },
}

impl Project {
    pub(crate) fn new(id: ProjectId, name: Title, owner: UserId) -> Self {
        Self {
            id,
            name,
            archived: false,
            members: BTreeMap::from([(owner, Role::Owner)]),
            board: Board::default(),
            reminders: ReminderSettings::default(),
        }
    }

    pub fn from_parts(
        id: ProjectId,
        name: Title,
        archived: bool,
        members: impl IntoIterator<Item = (UserId, Role)>,
        board: Board,
        reminders: ReminderSettings,
    ) -> Self {
        Self {
            id,
            name,
            archived,
            members: members.into_iter().collect(),
            board,
            reminders,
        }
    }

    pub fn role_of(&self, user: UserId) -> Option<Role> {
        self.members.get(&user).copied()
    }

    pub fn lets_change_tasks(&self, user: UserId) -> bool {
        self.role_of(user) >= Some(Role::Editor)
    }

    pub fn members(&self) -> impl Iterator<Item = (UserId, Role)> {
        self.members.iter().map(|(user, role)| (*user, *role))
    }

    pub fn people_to_remind(&self, task: &Task) -> Vec<UserId> {
        if self.archived {
            return Vec::new();
        }
        let assigned = task.assignees.iter().copied();
        let still_here: Vec<_> = assigned
            .filter(|user| self.role_of(*user).is_some())
            .collect();
        if !still_here.is_empty() {
            return still_here;
        }
        let set_by = task
            .reminder_set_by
            .filter(|user| self.role_of(*user).is_some());
        match (self.reminders.when_unassigned, set_by) {
            (RemindWhenUnassigned::Nobody, _) => Vec::new(),
            (RemindWhenUnassigned::WhoeverSetIt, Some(user)) => vec![user],
            (RemindWhenUnassigned::WhoeverSetIt, None) | (RemindWhenUnassigned::Everyone, _) => {
                self.members()
                    .filter(|(_, role)| *role >= Role::Editor)
                    .map(|(user, _)| user)
                    .collect()
            }
        }
    }

    pub(crate) fn is_only_owner(&self, user: UserId) -> bool {
        self.members()
            .filter(|(_, role)| *role == Role::Owner)
            .map(|(owner, _)| owner)
            .eq([user])
    }

    pub(crate) fn perform(&mut self, change: &ProjectChangeKind) {
        match change {
            ProjectChangeKind::Created(project) => *self = (**project).clone(),
            ProjectChangeKind::Name(swap) => self.name = swap.to.clone(),
            ProjectChangeKind::Archived(swap) => self.archived = swap.to,
            ProjectChangeKind::Member { user, role } => {
                match role.to {
                    Some(role) => self.members.insert(*user, role),
                    None => self.members.remove(user),
                };
            }
            ProjectChangeKind::Column { column, swap } => {
                match &swap.to {
                    Some(to) => self.board.columns.insert(*column, to.clone()),
                    None => self.board.columns.remove(column),
                };
            }
            ProjectChangeKind::DoneColumn(swap) => self.board.done_column = swap.to,
            ProjectChangeKind::UnassignedReminders(swap) => {
                self.reminders.when_unassigned = swap.to;
            }
            ProjectChangeKind::WholeDayReminderTime(swap) => {
                self.reminders.whole_day_tasks_at = swap.to;
            }
            ProjectChangeKind::Label { label, name } => {
                match &name.to {
                    Some(to) => self.board.labels.insert(*label, to.clone()),
                    None => self.board.labels.remove(label),
                };
            }
        }
    }
}
