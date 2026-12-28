use domain::{
    Action, ActionId, Outcome, Project, ProjectId, QuickAddReply, Refusal, State, Submission, Task,
    Title, UserId, Zone, quick_add,
};
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
pub struct DeviceCopy {
    me: UserId,
    projects: Vec<Project>,
    tasks: Vec<Task>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Queued {
    id: ActionId,
    at: Timestamp,
    action: Action,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Reply {
    Accepted { outcome: Outcome },
    Refused { why: Refusal },
}

#[derive(Debug, Serialize)]
pub struct Visible<'a> {
    projects: Vec<&'a Project>,
    tasks: Vec<&'a Task>,
    trash: Vec<&'a Task>,
}

#[derive(Debug, Serialize)]
pub struct DueNow<'a> {
    overdue: Vec<&'a Task>,
    due: Vec<&'a Task>,
    done: Vec<&'a Task>,
}

#[derive(Debug, Deserialize)]
pub struct Typed {
    text: Title,
    at: Timestamp,
    zone: Zone,
    project: Option<ProjectId>,
}

pub struct Planner {
    me: UserId,
    state: State,
}

impl Planner {
    pub fn new(copy: DeviceCopy) -> Self {
        Self {
            me: copy.me,
            state: State::from_parts(copy.projects, copy.tasks, Vec::new()),
        }
    }

    pub fn submit(&mut self, Queued { id, at, action }: Queued) -> Reply {
        let submission = Submission {
            id,
            actor: self.me,
            at,
            action,
        };
        match self.state.apply(submission) {
            Ok(outcome) => Reply::Accepted { outcome },
            Err(why) => Reply::Refused { why },
        }
    }

    pub fn visible(&self, now: Timestamp) -> Visible<'_> {
        let view = self.state.viewed_by(self.me);
        Visible {
            projects: view.projects().collect(),
            tasks: view.tasks().collect(),
            trash: view
                .trash()
                .filter(|task| !task.is_gone_from_trash(now))
                .collect(),
        }
    }

    pub fn due_on(&self, day: Date, zone: &Zone) -> DueNow<'_> {
        let tasks = self.state.viewed_by(self.me).due_on(day, zone);
        DueNow {
            overdue: tasks.overdue,
            due: tasks.due,
            done: tasks.done,
        }
    }

    pub fn quick_add(&self, typed: &Typed) -> QuickAddReply {
        let project = typed
            .project
            .and_then(|id| self.state.viewed_by(self.me).project(id));
        let now = typed.zone.rules().to_datetime(typed.at);
        quick_add(&typed.text, now, &typed.zone).for_board(project.map(|project| &project.board))
    }
}
