use std::collections::BTreeSet;

use jiff::{
    SignedDuration, Timestamp,
    civil::{Date, Time},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ChecklistItem, LabelId, Notes, OutsideCalendar, Placement, Project, ProjectId, Reminder,
    Repeat, TaskId, Title, UserId, Zone,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Task {
    pub id: TaskId,
    pub project: ProjectId,
    pub title: Title,
    pub notes: Notes,
    pub status: Status,
    pub due: Option<Due>,
    pub repeat: Option<Repeat>,
    pub priority: Priority,
    #[serde(default)]
    #[schema(required = true)]
    pub reminder: Option<Reminder>,
    #[serde(default)]
    #[schema(required = true)]
    pub reminder_set_by: Option<UserId>,
    pub checklist: Vec<ChecklistItem>,
    #[serde(default)]
    #[schema(required = true)]
    pub placement: Placement,
    #[serde(default)]
    #[schema(required = true)]
    pub labels: BTreeSet<LabelId>,
    #[serde(default)]
    #[schema(required = true)]
    pub assignees: BTreeSet<UserId>,
    #[schema(value_type = Option<String>, format = DateTime)]
    pub trashed_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Due {
    #[schema(value_type = String, format = Date)]
    pub date: Date,
    #[schema(value_type = Option<String>, example = "08:00:00")]
    pub time: Option<Time>,
    pub zone: Zone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Status {
    Open,
    Done {
        #[schema(value_type = String, format = DateTime)]
        at: Timestamp,
        by: UserId,
    },
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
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

    pub fn is_gone_from_trash(&self, now: Timestamp) -> bool {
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
            reminder: None,
            reminder_set_by: None,
            checklist: Vec::new(),
            placement: Placement::default(),
            labels: BTreeSet::new(),
            assignees: BTreeSet::new(),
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

    pub(crate) fn with_the_next_turn(mut self, project: &Project) -> Self {
        let Some(turns) = self
            .repeat
            .as_mut()
            .and_then(|repeat| repeat.turns.as_mut())
        else {
            return self;
        };
        let next = turns.next(project);
        if let Some(next) = next {
            *turns = turns.given_to(next);
        }
        self.assignees = next.into_iter().collect();
        self
    }
}

impl Due {
    pub fn instant(&self) -> Result<Timestamp, OutsideCalendar> {
        let time = self.time.unwrap_or(Time::midnight());
        Ok(self
            .zone
            .rules()
            .to_timestamp(self.date.to_datetime(time))?)
    }

    pub fn is_after(&self, moment: Timestamp) -> Result<bool, OutsideCalendar> {
        match self.time {
            Some(_) => Ok(self.instant()? > moment),
            None => Ok(self.date > self.zone.rules().to_datetime(moment).date()),
        }
    }

    pub(crate) fn seen_from(&self, zone: &Zone) -> (Date, Option<Time>) {
        match (self.time, self.instant()) {
            (Some(_), Ok(instant)) => {
                let local = zone.rules().to_datetime(instant);
                (local.date(), Some(local.time()))
            }
            _ => (self.date, self.time),
        }
    }

    pub(crate) fn on(&self, date: Date) -> Self {
        Self {
            date,
            ..self.clone()
        }
    }
}
