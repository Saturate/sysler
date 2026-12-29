use std::collections::BTreeMap;

use domain::{
    Action, ActionId, Applied, DayTasks, InvalidRank, Outcome, Project, ProjectId, QuickAddReply,
    Rank, Refusal, State, Submission, Task, Title, UserId, Zone, quick_add,
};
use jiff::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
pub struct DeviceCopy {
    me: UserId,
    projects: Vec<Project>,
    tasks: Vec<Task>,
    recent: Vec<Sent>,
}

#[derive(Debug, Deserialize)]
pub struct Sent {
    #[serde(flatten)]
    queued: Queued,
    outcome: Outcome,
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

#[derive(Debug, Serialize)]
pub struct Day<'a> {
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

pub fn rank_between(
    left: Option<&str>,
    right: Option<&str>,
) -> Result<Option<String>, InvalidRank> {
    let left = left.map(Rank::new).transpose()?;
    let right = right.map(Rank::new).transpose()?;
    Ok(Rank::between(left.as_ref(), right.as_ref()).map(String::from))
}

impl Queued {
    fn submitted_by(self, actor: UserId) -> Submission {
        Submission {
            id: self.id,
            actor,
            at: self.at,
            action: self.action,
        }
    }
}

pub struct Planner {
    me: UserId,
    state: State,
}

impl Planner {
    pub fn new(copy: DeviceCopy) -> Self {
        let me = copy.me;
        let recent = copy.recent.into_iter().map(|sent| Applied {
            submission: sent.queued.submitted_by(me),
            outcome: sent.outcome,
            undone: false,
        });
        Self {
            me,
            state: State::from_parts(copy.projects, copy.tasks, recent.collect()),
        }
    }

    pub fn submit(&mut self, queued: Queued) -> Reply {
        match self.state.apply(queued.submitted_by(self.me)) {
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

    pub fn days(&self, from: Date, to: Date, zone: &Zone) -> BTreeMap<Date, Day<'_>> {
        let days = self.state.viewed_by(self.me).days(from, to, zone);
        days.into_iter()
            .map(|(date, DayTasks { due, done })| (date, Day { due, done }))
            .collect()
    }

    pub fn search(&self, text: &str) -> Vec<&Task> {
        self.state.viewed_by(self.me).search(text)
    }

    pub fn quick_add(&self, typed: &Typed) -> QuickAddReply {
        let project = typed
            .project
            .and_then(|id| self.state.viewed_by(self.me).project(id));
        let now = typed.zone.rules().to_datetime(typed.at);
        quick_add(&typed.text, now, &typed.zone).for_board(project.map(|project| &project.board))
    }
}
