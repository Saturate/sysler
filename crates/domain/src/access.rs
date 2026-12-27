use crate::{Action, ProjectId, Refusal, Role, State, Submission, TaskId, UserId};

impl State {
    pub(crate) fn authorize(&self, submission: &Submission) -> Result<(), Refusal> {
        let actor = submission.actor;
        match &submission.action {
            Action::CreateProject { .. } => Ok(()),
            Action::RenameProject { project, .. }
            | Action::ArchiveProject { project, .. }
            | Action::SetMember { project, .. } => self.require(actor, *project, Role::Owner),
            Action::RemoveMember { project, user } => {
                let needed = if *user == actor {
                    Role::Viewer
                } else {
                    Role::Owner
                };
                self.require(actor, *project, needed)
            }
            Action::CreateTask { project, .. } => self.require(actor, *project, Role::Editor),
            Action::SetTitle { task, .. }
            | Action::SetDue { task, .. }
            | Action::SetRepeat { task, .. }
            | Action::SetPriority { task, .. }
            | Action::CompleteTask { task, .. }
            | Action::ReopenTask { task }
            | Action::AddChecklistItem { task, .. }
            | Action::RenameChecklistItem { task, .. }
            | Action::SetChecklistItemDone { task, .. }
            | Action::RemoveChecklistItem { task, .. } => self.require_task_editor(actor, *task),
            Action::Undo { action } => self
                .undoable(*action, actor)?
                .task_changes()
                .try_for_each(|change| self.require_task_editor(actor, change.task)),
        }
    }

    fn require_task_editor(&self, actor: UserId, task: TaskId) -> Result<(), Refusal> {
        self.require(actor, self.existing(task)?.project, Role::Editor)
    }

    fn require(&self, actor: UserId, project: ProjectId, needed: Role) -> Result<(), Refusal> {
        match self.role_in(project, actor) {
            None => Err(Refusal::NotFound),
            Some(role) if role < needed => Err(Refusal::NotAllowed),
            Some(_) => Ok(()),
        }
    }

    pub(crate) fn role_in(&self, project: ProjectId, user: UserId) -> Option<Role> {
        self.projects.get(&project)?.role_of(user)
    }
}
