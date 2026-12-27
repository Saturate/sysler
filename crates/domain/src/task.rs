use jiff::{
    SignedDuration, Timestamp,
    civil::{Date, Time},
    tz::TimeZone,
};

use crate::{ChecklistItem, Notes, OutsideCalendar, ProjectId, Repeat, TaskId, Title, UserId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: TaskId,
    pub project: ProjectId,
    pub title: Title,
    pub notes: Notes,
    pub status: Status,
    pub due: Option<Due>,
    pub repeat: Option<Repeat>,
    pub priority: Priority,
    pub checklist: Vec<ChecklistItem>,
    pub trashed_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    pub date: Date,
    pub time: Option<Time>,
    pub zone: TimeZone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Open,
    Done { at: Timestamp, by: UserId },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
}

const TRASH_KEEPS: SignedDuration = SignedDuration::from_hours(30 * 24);

impl Task {
    pub(crate) fn has_what_its_repeat_needs(&self) -> bool {
        self.repeat.is_none() || (self.due.is_some() && self.status == Status::Open)
    }

    pub(crate) fn is_gone_from_trash(&self, now: Timestamp) -> bool {
        self.trashed_at
            .is_some_and(|trashed| now.duration_since(trashed) > TRASH_KEEPS)
    }

    pub(crate) fn new(id: TaskId, project: ProjectId, title: Title, notes: Notes) -> Self {
        Self {
            id,
            project,
            title,
            notes,
            trashed_at: None,
            status: Status::Open,
            due: None,
            repeat: None,
            checklist: Vec::new(),
            priority: Priority::default(),
        }
    }

    pub(crate) fn following(&self, id: TaskId, repeat: Repeat) -> Self {
        Self {
            id,
            status: Status::Open,
            due: Some(repeat.scheduled.clone()),
            repeat: Some(repeat),
            checklist: self
                .checklist
                .iter()
                .map(|item| ChecklistItem {
                    done: false,
                    ..item.clone()
                })
                .collect(),
            ..self.clone()
        }
    }
}

impl Due {
    pub fn instant(&self) -> Result<Timestamp, OutsideCalendar> {
        let time = self.time.unwrap_or(Time::midnight());
        Ok(self.zone.to_timestamp(self.date.to_datetime(time))?)
    }

    pub fn is_after(&self, moment: Timestamp) -> Result<bool, OutsideCalendar> {
        match self.time {
            Some(_) => Ok(self.instant()? > moment),
            None => Ok(self.date > self.zone.to_datetime(moment).date()),
        }
    }

    pub(crate) fn on(&self, date: Date) -> Self {
        Self {
            date,
            ..self.clone()
        }
    }
}
