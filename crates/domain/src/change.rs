use crate::{Due, Priority, Status, Task, TaskId, Title};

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
    Title(Swap<Title>),
    Due(Swap<Option<Due>>),
    Priority(Swap<Priority>),
    Status(Swap<Status>),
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
    Priority,
}
