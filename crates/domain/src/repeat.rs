use std::{fmt, iter};

use jiff::{
    Span, Timestamp,
    civil::{Date, Weekday},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::Due;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "from", rename_all = "snake_case", deny_unknown_fields)]
pub enum RepeatRule {
    #[serde(rename = "due")]
    FromDue { every: Every, cadence: Cadence },
    #[serde(rename = "completion")]
    FromCompletion { every: Every, unit: Unit },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Cadence {
    Daily,
    Weekly { days: Weekdays },
    MonthlyOn { day: DayOfMonth },
    MonthlyOnLastDay,
    YearlyOn(DayOfYear),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Days,
    Weeks,
    Months,
    Years,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "u16", into = "u16")]
#[schema(value_type = u16, minimum = 1, maximum = 1000)]
pub struct Every(u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "Vec<WeekdayName>", into = "Vec<WeekdayName>")]
#[schema(value_type = Vec<WeekdayName>, min_items = 1)]
pub struct Weekdays([bool; 7]);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "i8", into = "i8")]
#[schema(value_type = i8, minimum = 1, maximum = 31)]
pub struct DayOfMonth(i8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "MonthAndDay")]
pub struct DayOfYear {
    month: i8,
    day: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WeekdayName {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MonthAndDay {
    month: i8,
    day: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidRepeat(&'static str);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideCalendar;

const LEAP_YEAR: i16 = 2028;

impl Every {
    pub const MAX: u16 = 1000;

    pub fn new(count: u16) -> Option<Self> {
        (1..=Self::MAX).contains(&count).then_some(Self(count))
    }

    pub fn get(self) -> u16 {
        self.0
    }
}

impl Weekdays {
    pub fn new(days: impl IntoIterator<Item = Weekday>) -> Option<Self> {
        let mut chosen = [false; 7];
        for day in days {
            for (slot, weekday) in chosen.iter_mut().zip(monday_to_sunday()) {
                *slot |= weekday == day;
            }
        }
        chosen.contains(&true).then_some(Self(chosen))
    }

    fn replacing(self, old: Weekday, new: Weekday) -> Self {
        let days = self.iter().map(|day| if day == old { new } else { day });
        Self::new(days).unwrap_or(self)
    }

    pub fn iter(self) -> impl Iterator<Item = Weekday> {
        monday_to_sunday()
            .zip(self.0)
            .filter_map(|(day, chosen)| chosen.then_some(day))
    }
}

impl DayOfMonth {
    pub fn new(day: i8) -> Option<Self> {
        (1..=31).contains(&day).then_some(Self(day))
    }

    pub fn get(self) -> i8 {
        self.0
    }
}

impl DayOfYear {
    pub fn new(month: i8, day: i8) -> Option<Self> {
        Date::new(LEAP_YEAR, month, day)
            .is_ok()
            .then_some(Self { month, day })
    }

    pub fn month(self) -> i8 {
        self.month
    }

    pub fn day(self) -> i8 {
        self.day
    }
}

impl RepeatRule {
    pub(crate) fn moved(self, from: Date, to: Date) -> Self {
        match self {
            Self::FromCompletion { .. } => self,
            Self::FromDue { every, cadence } => Self::FromDue {
                every,
                cadence: cadence.moved(from, to),
            },
        }
    }

    pub fn first_due(&self, start: &Due) -> Result<Due, OutsideCalendar> {
        let date = match self {
            Self::FromCompletion { .. } => start.date,
            Self::FromDue { cadence, .. } => {
                first_match(*cadence, Every(1), start.date, start.date, |date| {
                    Ok(date >= start.date)
                })?
            }
        };
        Ok(start.on(date))
    }

    pub fn next_due(&self, due: &Due, completed: Timestamp) -> Result<Due, OutsideCalendar> {
        let done_on = due.zone.rules().to_datetime(completed).date();
        let date = match self {
            Self::FromCompletion { every, unit } => {
                done_on.checked_add(unit.span(every.0.into())?)?
            }
            Self::FromDue { every, cadence } => {
                first_match(*cadence, *every, due.date, done_on, |date| {
                    Ok(date > due.date && due.on(date).is_after(completed)?)
                })?
            }
        };
        Ok(due.on(date))
    }
}

fn first_match(
    cadence: Cadence,
    every: Every,
    anchor: Date,
    not_before: Date,
    accept: impl Fn(Date) -> Result<bool, OutsideCalendar>,
) -> Result<Date, OutsideCalendar> {
    let every = i64::from(every.0);
    let mut cycle = cadence.units_between(anchor, not_before).max(0) / every;
    loop {
        for date in cadence.dates_in_period(anchor, cycle * every)? {
            if accept(date)? {
                return Ok(date);
            }
        }
        cycle += 1;
    }
}

impl Cadence {
    fn moved(self, from: Date, to: Date) -> Self {
        match self {
            Self::Daily => self,
            Self::Weekly { days } => Self::Weekly {
                days: days.replacing(from.weekday(), to.weekday()),
            },
            Self::MonthlyOnLastDay if to == to.last_of_month() => self,
            Self::MonthlyOnLastDay | Self::MonthlyOn { .. } => Self::MonthlyOn {
                day: DayOfMonth(to.day()),
            },
            Self::YearlyOn(_) => Self::YearlyOn(DayOfYear {
                month: to.month(),
                day: to.day(),
            }),
        }
    }

    fn units_between(self, anchor: Date, other: Date) -> i64 {
        match self {
            Self::Daily => days_between(anchor, other),
            Self::Weekly { .. } => days_between(anchor, other)
                .saturating_add(monday_offset(anchor))
                .div_euclid(7),
            Self::MonthlyOn { .. } | Self::MonthlyOnLastDay => {
                12 * years_between(anchor, other) + i64::from(other.month() - anchor.month())
            }
            Self::YearlyOn(_) => years_between(anchor, other),
        }
    }

    fn dates_in_period(self, anchor: Date, offset: i64) -> Result<Vec<Date>, OutsideCalendar> {
        match self {
            Self::Daily => Ok(vec![anchor.checked_add(Unit::Days.span(offset)?)?]),
            Self::Weekly { days: weekdays } => {
                let monday_days = 7 * offset - monday_offset(anchor);
                weekdays
                    .iter()
                    .map(|day| {
                        let days = monday_days + i64::from(day.to_monday_zero_offset());
                        Ok(anchor.checked_add(Unit::Days.span(days)?)?)
                    })
                    .collect()
            }
            Self::MonthlyOn {
                day: DayOfMonth(day),
            } => {
                let month = anchor
                    .first_of_month()
                    .checked_add(Unit::Months.span(offset)?)?;
                Ok(vec![clamped(month, day)?])
            }
            Self::MonthlyOnLastDay => {
                let month = anchor
                    .first_of_month()
                    .checked_add(Unit::Months.span(offset)?)?;
                Ok(vec![month.last_of_month()])
            }
            Self::YearlyOn(DayOfYear { month, day }) => {
                let year = anchor
                    .first_of_year()
                    .checked_add(Unit::Years.span(offset)?)?;
                Ok(vec![clamped(Date::new(year.year(), month, 1)?, day)?])
            }
        }
    }
}

impl Unit {
    fn span(self, count: i64) -> Result<Span, OutsideCalendar> {
        let span = Span::new();
        Ok(match self {
            Self::Days => span.try_days(count),
            Self::Weeks => span.try_weeks(count),
            Self::Months => span.try_months(count),
            Self::Years => span.try_years(count),
        }?)
    }
}

fn clamped(month: Date, day: i8) -> Result<Date, OutsideCalendar> {
    Ok(Date::new(
        month.year(),
        month.month(),
        day.min(month.days_in_month()),
    )?)
}

fn days_between(from: Date, to: Date) -> i64 {
    from.duration_until(to).as_hours() / 24
}

fn years_between(from: Date, to: Date) -> i64 {
    i64::from(to.year()) - i64::from(from.year())
}

fn monday_offset(date: Date) -> i64 {
    date.weekday().to_monday_zero_offset().into()
}

fn monday_to_sunday() -> impl Iterator<Item = Weekday> {
    iter::successors(Some(Weekday::Monday), |day| Some(day.next())).take(7)
}

impl From<jiff::Error> for OutsideCalendar {
    fn from(_: jiff::Error) -> Self {
        Self
    }
}

impl fmt::Display for OutsideCalendar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the date is outside the supported calendar")
    }
}

impl std::error::Error for OutsideCalendar {}

impl From<WeekdayName> for Weekday {
    fn from(name: WeekdayName) -> Self {
        match name {
            WeekdayName::Monday => Self::Monday,
            WeekdayName::Tuesday => Self::Tuesday,
            WeekdayName::Wednesday => Self::Wednesday,
            WeekdayName::Thursday => Self::Thursday,
            WeekdayName::Friday => Self::Friday,
            WeekdayName::Saturday => Self::Saturday,
            WeekdayName::Sunday => Self::Sunday,
        }
    }
}

impl From<Weekday> for WeekdayName {
    fn from(day: Weekday) -> Self {
        match day {
            Weekday::Monday => Self::Monday,
            Weekday::Tuesday => Self::Tuesday,
            Weekday::Wednesday => Self::Wednesday,
            Weekday::Thursday => Self::Thursday,
            Weekday::Friday => Self::Friday,
            Weekday::Saturday => Self::Saturday,
            Weekday::Sunday => Self::Sunday,
        }
    }
}

impl TryFrom<Vec<WeekdayName>> for Weekdays {
    type Error = InvalidRepeat;

    fn try_from(days: Vec<WeekdayName>) -> Result<Self, InvalidRepeat> {
        Self::new(days.into_iter().map(Weekday::from))
            .ok_or(InvalidRepeat("choose at least one weekday"))
    }
}

impl From<Weekdays> for Vec<WeekdayName> {
    fn from(days: Weekdays) -> Self {
        days.iter().map(WeekdayName::from).collect()
    }
}

impl TryFrom<u16> for Every {
    type Error = InvalidRepeat;

    fn try_from(count: u16) -> Result<Self, InvalidRepeat> {
        Self::new(count).ok_or(InvalidRepeat("the interval must be from 1 to 1000"))
    }
}

impl From<Every> for u16 {
    fn from(every: Every) -> Self {
        every.0
    }
}

impl TryFrom<i8> for DayOfMonth {
    type Error = InvalidRepeat;

    fn try_from(day: i8) -> Result<Self, InvalidRepeat> {
        Self::new(day).ok_or(InvalidRepeat("the day must be from 1 to 31"))
    }
}

impl From<DayOfMonth> for i8 {
    fn from(day: DayOfMonth) -> Self {
        day.0
    }
}

impl TryFrom<MonthAndDay> for DayOfYear {
    type Error = InvalidRepeat;

    fn try_from(date: MonthAndDay) -> Result<Self, InvalidRepeat> {
        Self::new(date.month, date.day).ok_or(InvalidRepeat("no such day of the year"))
    }
}

impl fmt::Display for InvalidRepeat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for InvalidRepeat {}
