use jiff::Timestamp;

use crate::{ActionId, Due, Priority, TaskId, Title, UserId};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    CreateTask {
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
}
