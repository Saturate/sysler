use jiff::{
    Timestamp,
    civil::{Date, Time},
    tz::TimeZone,
};

use crate::{OutsideCalendar, TaskId, Title, UserId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: TaskId,
    pub title: Title,
    pub status: Status,
    pub due: Option<Due>,
    pub priority: Priority,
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

impl Task {
    pub(crate) fn new(id: TaskId, title: Title) -> Self {
        Self {
            id,
            title,
            status: Status::Open,
            due: None,
            priority: Priority::default(),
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
