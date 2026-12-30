use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Due, OutsideCalendar, RepeatRule, SeriesId, TaskId, Turns};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Repeat {
    pub series: SeriesId,
    pub rule: RepeatRule,
    pub scheduled: Due,
    #[serde(default)]
    #[schema(required = true)]
    pub turns: Option<Turns>,
}

impl Repeat {
    pub(crate) fn after(&self, due: &Due, completed: Timestamp) -> Result<Self, OutsideCalendar> {
        let passed = match self.rule {
            RepeatRule::FromDue { .. } => completed.max(due.instant()?),
            RepeatRule::FromCompletion { .. } => completed,
        };
        Ok(Self {
            scheduled: self.rule.next_due(&self.scheduled, passed)?,
            ..self.clone()
        })
    }

    pub(crate) fn moved(&self, from: &Due, to: &Due) -> Self {
        if from.date == to.date {
            return Self {
                scheduled: to.on(self.scheduled.date),
                ..self.clone()
            };
        }
        Self {
            series: self.series,
            rule: self.rule.moved(self.scheduled.date, to.date),
            scheduled: to.clone(),
            turns: self.turns.clone(),
        }
    }

    pub(crate) fn task_id_following(&self, completed: TaskId) -> TaskId {
        let name = format!("{}/{}", completed.as_uuid(), self.scheduled.date);
        TaskId::from(Uuid::new_v5(&self.series.as_uuid(), name.as_bytes()))
    }
}
