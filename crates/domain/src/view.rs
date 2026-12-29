use std::collections::BTreeMap;

use jiff::civil::{Date, Time};

use crate::{
    Project, ProjectId, State, Status, Submission, Task, TaskChange, TaskChangeKind, TaskEdit,
    TaskId, UserId, Zone,
};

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

#[derive(Debug)]
pub struct DueTasks<'a> {
    pub overdue: Vec<&'a Task>,
    pub due: Vec<&'a Task>,
    pub done: Vec<&'a Task>,
}

#[derive(Debug, Default)]
pub struct DayTasks<'a> {
    pub due: Vec<&'a Task>,
    pub done: Vec<&'a Task>,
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

    pub fn due_on(self, day: Date, zone: &Zone) -> DueTasks<'a> {
        let (overdue, due) = self
            .open_by_due(zone)
            .into_iter()
            .filter(|((date, _), _)| *date <= day)
            .partition::<Vec<_>, _>(|((date, _), _)| *date < day);
        let tasks = |dated: Vec<(_, &'a Task)>| dated.into_iter().map(|(_, task)| task).collect();
        let done = self.done_by_day(zone);
        DueTasks {
            overdue: tasks(overdue),
            due: tasks(due),
            done: done
                .into_iter()
                .filter(|(date, _)| *date == day)
                .map(|(_, task)| task)
                .collect(),
        }
    }

    pub fn days(self, from: Date, to: Date, zone: &Zone) -> BTreeMap<Date, DayTasks<'a>> {
        let mut days: BTreeMap<Date, DayTasks<'a>> = BTreeMap::new();
        let is_shown = |date: &Date| (from..=to).contains(date);
        for ((date, _), task) in self.open_by_due(zone) {
            if is_shown(&date) {
                days.entry(date).or_default().due.push(task);
            }
        }
        for (date, task) in self.done_by_day(zone) {
            if is_shown(&date) {
                days.entry(date).or_default().done.push(task);
            }
        }
        days
    }

    fn open_by_due(self, zone: &Zone) -> Vec<((Date, Option<Time>), &'a Task)> {
        let mut dated: Vec<_> = self
            .tasks()
            .filter(|task| task.status == Status::Open && self.is_for_the_viewer(task))
            .filter_map(|task| Some((task.due.as_ref()?.seen_from(zone), task)))
            .collect();
        dated.sort_by_key(|(due, task)| (*due, task.id));
        dated
    }

    fn done_by_day(self, zone: &Zone) -> Vec<(Date, &'a Task)> {
        let mut done: Vec<_> = self
            .tasks()
            .filter(|task| self.is_for_the_viewer(task))
            .filter_map(|task| match task.status {
                Status::Done { at, .. } => Some((at, task)),
                Status::Open => None,
            })
            .collect();
        done.sort_by_key(|(at, task)| (*at, task.id));
        done.into_iter()
            .map(|(at, task)| (zone.rules().to_datetime(at).date(), task))
            .collect()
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
                .filter(move |change| change.task == task && self.can_see_all_of(change))
                .map(|change| HistoryEntry {
                    submission: &applied.submission,
                    change,
                })
        })
    }

    fn can_see_all_of(self, change: &TaskChange) -> bool {
        self.can_see(change.project)
            && match &change.kind {
                TaskChangeKind::Edited(TaskEdit::Project(moved)) => {
                    self.can_see(moved.from) && self.can_see(moved.to)
                }
                _ => true,
            }
    }

    fn is_for_the_viewer(self, task: &Task) -> bool {
        let is_archived = self
            .project(task.project)
            .is_none_or(|project| project.archived);
        let is_theirs = task.assignees.is_empty() || task.assignees.contains(&self.viewer);
        is_theirs && !is_archived
    }

    fn can_see(self, project: ProjectId) -> bool {
        self.state.role_in(project, self.viewer).is_some()
    }
}
