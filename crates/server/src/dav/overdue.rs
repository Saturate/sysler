use domain::{Due, Zone};
use jiff::{
    Timestamp,
    civil::{Date, Time},
};

use crate::store::EarliestDue;

const KEEPS_ITS_DATE: &str = "-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overdue {
    KeepsItsDate,
    IsShownOnTheDayOf(Timestamp),
}

impl Overdue {
    pub fn shown(self, due: &Due) -> Due {
        match self.today_if_past(&due.zone, due.date) {
            Some(date) => Due {
                date,
                time: None,
                zone: due.zone.clone(),
            },
            None => due.clone(),
        }
    }

    pub fn has_shown(self, due: &Due, on: &Due) -> bool {
        let shown = self.shown(due);
        let is_a_day_it_followed_along =
            on.time.is_none() && (due.date..=shown.date).contains(&on.date);
        shown != *due && (on == due || is_a_day_it_followed_along)
    }

    pub fn since_the_last_move<'a>(self, dues: impl IntoIterator<Item = &'a EarliestDue>) -> Self {
        let Self::IsShownOnTheDayOf(_) = self else {
            return self;
        };
        let moved_at = dues.into_iter().filter_map(|EarliestDue { zone, date }| {
            let today = self.today_if_past(zone, *date)?;
            let midnight = today.to_datetime(Time::midnight());
            zone.rules().to_timestamp(midnight).ok()
        });
        Self::IsShownOnTheDayOf(moved_at.max().unwrap_or(Timestamp::UNIX_EPOCH))
    }

    pub fn written(self) -> String {
        match self {
            Self::KeepsItsDate => KEEPS_ITS_DATE.to_owned(),
            Self::IsShownOnTheDayOf(moment) => moment.as_second().to_string(),
        }
    }

    pub fn read(text: &str) -> Option<Self> {
        if text == KEEPS_ITS_DATE {
            return Some(Self::KeepsItsDate);
        }
        let moment = Timestamp::from_second(text.parse().ok()?).ok()?;
        Some(Self::IsShownOnTheDayOf(moment))
    }

    fn today_if_past(self, zone: &Zone, date: Date) -> Option<Date> {
        match self {
            Self::KeepsItsDate => None,
            Self::IsShownOnTheDayOf(moment) => {
                Some(zone.date_at(moment)).filter(|today| date < *today)
            }
        }
    }
}
