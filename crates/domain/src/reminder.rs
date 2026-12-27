use std::fmt;

use jiff::{SignedDuration, Timestamp, civil::Time};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{Due, OutsideCalendar, Status, Task};

const WHOLE_DAY_TASKS_START_AT: Time = Time::constant(9, 0, 0, 0);
const LATE_AFTER: SignedDuration = SignedDuration::from_mins(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Reminder {
    pub minutes_before: MinutesBefore,
    #[serde(default)]
    #[schema(required = true)]
    pub nag_every_minutes: Option<NagInterval>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "u16", into = "u16")]
#[schema(value_type = u16, maximum = 40320, example = 30)]
pub struct MinutesBefore(u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "u16", into = "u16")]
#[schema(value_type = u16, minimum = 5, maximum = 1440, example = 60)]
pub struct NagInterval(u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidReminder(&'static str);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminded {
    pub about: Timestamp,
    pub at: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notice {
    pub about: Timestamp,
    pub kind: NoticeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    OnTime,
    Late,
    Nag,
}

impl MinutesBefore {
    pub const FOUR_WEEKS: u16 = 4 * 7 * 24 * 60;

    pub fn new(minutes: u16) -> Option<Self> {
        (minutes <= Self::FOUR_WEEKS).then_some(Self(minutes))
    }
}

impl NagInterval {
    pub const SHORTEST: u16 = 5;
    pub const ONE_DAY: u16 = 24 * 60;

    pub fn new(minutes: u16) -> Option<Self> {
        (Self::SHORTEST..=Self::ONE_DAY)
            .contains(&minutes)
            .then_some(Self(minutes))
    }
}

impl Reminder {
    fn moment(&self, due: &Due) -> Result<Timestamp, OutsideCalendar> {
        let start = Due {
            time: Some(due.time.unwrap_or(WHOLE_DAY_TASKS_START_AT)),
            ..due.clone()
        };
        let before = SignedDuration::from_mins(i64::from(self.minutes_before.0));
        Ok(start.instant()?.checked_sub(before)?)
    }
}

impl Task {
    pub fn notice(&self, last: Option<Reminded>, now: Timestamp) -> Option<Notice> {
        let (Some(reminder), Some(due)) = (&self.reminder, &self.due) else {
            return None;
        };
        if self.status != Status::Open || self.trashed_at.is_some() {
            return None;
        }
        let about = reminder.moment(due).ok()?;
        let overdue = now.duration_since(about);
        if overdue.is_negative() {
            return None;
        }
        let kind = match last.filter(|last| last.about == about) {
            None if overdue > LATE_AFTER => NoticeKind::Late,
            None => NoticeKind::OnTime,
            Some(last) => {
                let every = SignedDuration::from_mins(i64::from(reminder.nag_every_minutes?.0));
                if now.duration_since(last.at) < every {
                    return None;
                }
                NoticeKind::Nag
            }
        };
        Some(Notice { about, kind })
    }
}

impl TryFrom<u16> for MinutesBefore {
    type Error = InvalidReminder;

    fn try_from(minutes: u16) -> Result<Self, InvalidReminder> {
        Self::new(minutes).ok_or(InvalidReminder("remind at most four weeks before"))
    }
}

impl TryFrom<u16> for NagInterval {
    type Error = InvalidReminder;

    fn try_from(minutes: u16) -> Result<Self, InvalidReminder> {
        Self::new(minutes).ok_or(InvalidReminder("nag every 5 to 1440 minutes"))
    }
}

impl From<MinutesBefore> for u16 {
    fn from(minutes: MinutesBefore) -> Self {
        minutes.0
    }
}

impl From<NagInterval> for u16 {
    fn from(minutes: NagInterval) -> Self {
        minutes.0
    }
}

impl fmt::Display for InvalidReminder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for InvalidReminder {}
