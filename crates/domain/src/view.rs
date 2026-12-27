use crate::{Project, ProjectId, State, Submission, Task, TaskChange, TaskId, UserId};

#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    state: &'a State,
    viewer: UserId,
}

#[derive(Debug, Clone, Copy)]
pub struct HistoryEntry<'a> {
    pub submission: &'a Submission,
    pub change: &'a TaskChange,
}

impl State {
    pub fn viewed_by(&self, viewer: UserId) -> View<'_> {
        View {
            state: self,
            viewer,
        }
    }
}

impl<'a> View<'a> {
    pub fn project(self, id: ProjectId) -> Option<&'a Project> {
        self.state.projects.get(&id).filter(|_| self.can_see(id))
    }

    pub fn projects(self) -> impl Iterator<Item = &'a Project> {
        self.state
            .projects
            .values()
            .filter(move |project| self.can_see(project.id))
    }

    pub fn task(self, id: TaskId) -> Option<&'a Task> {
        self.state
            .tasks
            .get(&id)
            .filter(|task| self.can_see(task.project))
    }

    pub fn tasks(self) -> impl Iterator<Item = &'a Task> {
        self.state
            .tasks
            .values()
            .filter(move |task| task.trashed_at.is_none() && self.can_see(task.project))
    }

    pub fn trash(self) -> impl Iterator<Item = &'a Task> {
        self.state
            .tasks
            .values()
            .filter(move |task| task.trashed_at.is_some() && self.can_see(task.project))
    }

    pub fn history(self, task: TaskId) -> impl Iterator<Item = HistoryEntry<'a>> {
        self.state.log.iter().flat_map(move |applied| {
            applied
                .outcome
                .task_changes()
                .filter(move |change| change.task == task && self.can_see(change.project))
                .map(|change| HistoryEntry {
                    submission: &applied.submission,
                    change,
                })
        })
    }

    fn can_see(self, project: ProjectId) -> bool {
        self.state.role_in(project, self.viewer).is_some()
    }
}
