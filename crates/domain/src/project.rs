use std::collections::BTreeMap;

use crate::{ProjectId, Swap, Title, UserId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub name: Title,
    pub archived: bool,
    members: BTreeMap<UserId, Role>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Viewer,
    Editor,
    Owner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectChange {
    pub project: ProjectId,
    pub kind: ProjectChangeKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectChangeKind {
    Created(Box<Project>),
    Name(Swap<Title>),
    Archived(Swap<bool>),
    Member {
        user: UserId,
        role: Swap<Option<Role>>,
    },
}

impl Project {
    pub(crate) fn new(id: ProjectId, name: Title, owner: UserId) -> Self {
        Self {
            id,
            name,
            archived: false,
            members: BTreeMap::from([(owner, Role::Owner)]),
        }
    }

    pub fn role_of(&self, user: UserId) -> Option<Role> {
        self.members.get(&user).copied()
    }

    pub fn members(&self) -> impl Iterator<Item = (UserId, Role)> {
        self.members.iter().map(|(user, role)| (*user, *role))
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
        }
    }
}
