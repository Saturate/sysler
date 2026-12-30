use crate::{
    Action, ProjectId, Refusal, Role, State, Submission, TaskChangeKind, TaskEdit, TaskId, UserId,
};

impl State {
    pub(crate) fn authorize(&self, submission: &Submission) -> Result<(), Refusal> {
        let actor = submission.actor;
        match &submission.action {
            Action::CreateProject { .. } => Ok(()),
            Action::RenameProject { project, .. }
            | Action::ArchiveProject { project, .. }
            | Action::SetUnassignedReminders { project, .. }
            | Action::SetWholeDayReminderTime { project, .. }
            | Action::SetMember { project, .. } => self.require(actor, *project, Role::Owner),
            Action::RemoveMember { project, user } => {
                let needed = if *user == actor {
                    Role::Viewer
                } else {
                    Role::Owner
                };
                self.require(actor, *project, needed)
            }
            Action::CreateTask { project, .. }
            | Action::AddColumn { project, .. }
            | Action::RenameColumn { project, .. }
            | Action::MoveColumn { project, .. }
            | Action::RemoveColumn { project, .. }
            | Action::SetDoneColumn { project, .. }
            | Action::AddLabel { project, .. }
            | Action::RenameLabel { project, .. }
            | Action::RemoveLabel { project, .. } => self.require(actor, *project, Role::Editor),
            Action::SetTitle { task, .. }
            | Action::SetDue { task, .. }
            | Action::SetRepeat { task, .. }
            | Action::SetTurns { task, .. }
            | Action::SetPriority { task, .. }
            | Action::SetReminder { task, .. }
            | Action::CompleteTask { task, .. }
            | Action::ReopenTask { task }
            | Action::AddChecklistItem { task, .. }
            | Action::RenameChecklistItem { task, .. }
            | Action::SetChecklistItemDone { task, .. }
            | Action::MoveChecklistItem { task, .. }
            | Action::RemoveChecklistItem { task, .. }
            | Action::EditNotes { task, .. }
            | Action::ResolveNotes { task, .. }
            | Action::MoveCard { task, .. }
            | Action::SetLabel { task, .. }
            | Action::SetAssignee { task, .. }
            | Action::DeleteTask { task }
            | Action::RestoreTask { task } => self.require_task_editor(submission, *task),
            Action::Undo { action } => {
                self.undoable(*action, actor)?
                    .task_changes()
                    .try_for_each(|change| {
                        self.require_task_editor(submission, change.task)?;
                        match &change.kind {
                            TaskChangeKind::Edited(TaskEdit::Project(moved)) => {
                                self.require(actor, moved.from, Role::Editor)
                            }
                            _ => Ok(()),
                        }
                    })
            }
            Action::MoveTask { task, project } => {
                self.require_task_editor(submission, *task)?;
                self.require(actor, project.to, Role::Editor)
            }
        }
    }

    fn require_task_editor(&self, submission: &Submission, task: TaskId) -> Result<(), Refusal> {
        let project = self.existing(task, submission.at)?.project;
        self.require(submission.actor, project, Role::Editor)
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
