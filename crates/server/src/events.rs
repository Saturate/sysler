mod sent;

use std::{
    collections::BTreeMap,
    fmt,
    time::{Duration, Instant},
};

use calcard::{
    Entry, Parser,
    common::timezone::Tz,
    icalendar::{
        ICalendar, ICalendarClassification, ICalendarComponent, ICalendarComponentType,
        ICalendarProperty, ICalendarStatus, ICalendarValue,
        dates::{CalendarEvent, TimeOrDelta},
    },
};
use domain::{CalendarId, Zone};
use jiff::{
    SignedDuration, Timestamp,
    civil::{Date, DateTime, Time},
    tz::TimeZone,
};
use serde::Serialize;
use utoipa::ToSchema;

pub use sent::{NotATask, SentEvent};

const LONGEST_PERIOD_IN_DAYS: i32 = 366;
const MOST_OCCURRENCES: usize = 50_000;
const MOST_EVENTS: usize = 5_000;
const MOST_RULES_IN_A_SERIES: usize = 10;
const MOST_TIMES_A_DAY: usize = 100;
const LONGEST_TEXT: usize = 500;
const ANY_ZONE_DIFFERENCE: SignedDuration = SignedDuration::from_hours(3 * 24);
const TIME_BUDGET: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct Period {
    from: Date,
    to: Date,
    zone: Zone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidPeriod {
    Backwards,
    TooLong,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
pub struct Event {
    pub starts: Moment,
    pub ends: Moment,
    pub title: Option<String>,
    pub location: Option<String>,
    pub is_private: bool,
    pub calendar: CalendarId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
pub struct Moment {
    #[schema(value_type = String, format = Date)]
    pub date: Date,
    #[schema(value_type = Option<String>, example = "08:00:00")]
    pub time: Option<Time>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShownTo {
    Owner,
    Others,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub events: Vec<Event>,
    pub is_incomplete: bool,
}

#[derive(Default)]
struct Contents {
    zones: Vec<ICalendarComponent>,
    series: BTreeMap<String, SameUid>,
    is_incomplete: bool,
}

#[derive(Default)]
struct SameUid {
    events: Vec<ICalendarComponent>,
    rules: usize,
}

struct Clock {
    seconds: i64,
    zone: Tz,
}

enum Ending {
    At(Clock),
    After(SignedDuration),
}

impl Period {
    pub fn new(from: Date, to: Date, zone: Zone) -> Result<Self, InvalidPeriod> {
        if from > to {
            return Err(InvalidPeriod::Backwards);
        }
        if from.until(to).map_or(i32::MAX, |span| span.get_days()) >= LONGEST_PERIOD_IN_DAYS {
            return Err(InvalidPeriod::TooLong);
        }
        Ok(Self { from, to, zone })
    }

    fn seconds_safely_after(&self) -> i64 {
        let end = self.to.saturating_add(ANY_ZONE_DIFFERENCE);
        TimeZone::UTC
            .to_timestamp(end.to_datetime(Time::midnight()))
            .map_or(i64::MAX, Timestamp::as_second)
    }

    fn covers(&self, event: &Event) -> bool {
        let is_over_before = match event.ends.time {
            Some(time) if event.starts != event.ends => {
                event.ends.date < self.from
                    || (event.ends.date == self.from && time == Time::midnight())
            }
            _ => event.ends.date < self.from,
        };
        event.starts.date <= self.to && !is_over_before
    }
}

pub fn read_events(calendar: CalendarId, file: &str, period: &Period, shown_to: ShownTo) -> Found {
    let begun = Instant::now();
    let contents = Contents::parse(file);
    let mut found = Found {
        events: Vec::new(),
        is_incomplete: contents.is_incomplete,
    };
    for SameUid { events, .. } in contents.series.into_values() {
        if begun.elapsed() > TIME_BUDGET || found.events.len() > MOST_EVENTS {
            found.is_incomplete = true;
            break;
        }
        let series = Series::new(&contents.zones, events);
        found.is_incomplete |= series.add_to(&mut found.events, calendar, period, shown_to);
    }
    found.events.sort();
    if found.events.len() > MOST_EVENTS {
        found.events.truncate(MOST_EVENTS);
        found.is_incomplete = true;
    }
    found
}

impl Contents {
    fn parse(file: &str) -> Self {
        let mut contents = Self::default();
        let mut parser = Parser::new(file);
        loop {
            match parser.entry() {
                Entry::ICalendar(calendar) => contents.add(calendar),
                Entry::Eof => return contents,
                _ => contents.is_incomplete = true,
            }
        }
    }

    fn add(&mut self, calendar: ICalendar) {
        for mut component in calendar.components {
            component.component_ids.clear();
            match component.component_type {
                ICalendarComponentType::VTimezone => self.zones.push(component),
                ICalendarComponentType::VEvent if repeats_too_densely(&component) => {
                    self.is_incomplete = true;
                }
                ICalendarComponentType::VEvent => {
                    let name = match component.uid() {
                        Some(uid) => uid.to_owned(),
                        None => format!("without a uid {}", self.series.len()),
                    };
                    let series = self.series.entry(name).or_default();
                    let rules = series.rules + count_rules(&component);
                    if rules > MOST_RULES_IN_A_SERIES {
                        self.is_incomplete = true;
                        continue;
                    }
                    series.rules = rules;
                    series.events.push(component);
                }
                _ => {}
            }
        }
    }
}

struct Series(ICalendar);

impl Series {
    fn new(zones: &[ICalendarComponent], events: Vec<ICalendarComponent>) -> Self {
        let mut components = zones.to_vec();
        components.extend(events);
        for component in &mut components {
            component
                .entries
                .retain(|entry| entry.name != ICalendarProperty::Sequence);
        }
        Self(ICalendar { components })
    }

    fn add_to(
        &self,
        events: &mut Vec<Event>,
        calendar: CalendarId,
        period: &Period,
        shown_to: ShownTo,
    ) -> bool {
        let expanded = self.0.expand_dates(Tz::Floating, MOST_OCCURRENCES);
        let past_the_period = period.seconds_safely_after();
        let mut reached_the_end = false;
        let produced = expanded.events.len() + self.count_exceptions();
        let mut is_incomplete = !expanded.errors.is_empty() || self.has_an_unreadable_repeat();
        for CalendarEvent {
            comp_id,
            start,
            end,
        } in expanded.events
        {
            let Some(component) = self.0.component_by_id(comp_id) else {
                continue;
            };
            let starts = Clock {
                seconds: start.naive_local().and_utc().timestamp(),
                zone: start.timezone(),
            };
            if starts.seconds > past_the_period {
                reached_the_end = true;
                continue;
            }
            let ending = match end {
                TimeOrDelta::Time(end) => Ending::At(Clock {
                    seconds: end.naive_local().and_utc().timestamp(),
                    zone: end.timezone(),
                }),
                TimeOrDelta::Delta(length) => {
                    Ending::After(SignedDuration::from_secs(length.num_seconds()))
                }
            };
            let Some((starts, ends)) = moments(component, &starts, &ending, &period.zone) else {
                is_incomplete = true;
                continue;
            };
            if component.status() == Some(&ICalendarStatus::Cancelled) {
                continue;
            }
            let event = Event::new(component, calendar, starts, ends, shown_to);
            if period.covers(&event) {
                events.push(event);
            }
        }
        is_incomplete || (produced >= MOST_OCCURRENCES && !reached_the_end)
    }

    fn count_exceptions(&self) -> usize {
        let entries = self.0.components.iter().flat_map(|one| &one.entries);
        entries
            .filter(|entry| entry.name == ICalendarProperty::Exdate)
            .map(|entry| entry.values.len())
            .sum()
    }

    fn has_an_unreadable_repeat(&self) -> bool {
        let mut entries = self.0.components.iter().flat_map(|one| &one.entries);
        entries.any(|entry| {
            entry.name == ICalendarProperty::Rrule
                && !matches!(
                    entry.values.first(),
                    Some(ICalendarValue::RecurrenceRule(_))
                )
        })
    }
}

impl Event {
    fn new(
        component: &ICalendarComponent,
        calendar: CalendarId,
        starts: Moment,
        ends: Moment,
        shown_to: ShownTo,
    ) -> Self {
        let is_private = is_private(component);
        let text = |property| {
            if is_private && shown_to == ShownTo::Others {
                return None;
            }
            text_of(component, &property)
        };
        Self {
            starts,
            ends,
            title: text(ICalendarProperty::Summary),
            location: text(ICalendarProperty::Location),
            is_private,
            calendar,
        }
    }
}

fn moments(
    component: &ICalendarComponent,
    starts: &Clock,
    ending: &Ending,
    zone: &Zone,
) -> Option<(Moment, Moment)> {
    if is_whole_day(component) {
        let first = starts.local()?.date();
        let after = match ending {
            Ending::At(clock) => clock.local()?.date(),
            Ending::After(length) => starts.local()?.checked_add(*length).ok()?.date(),
        };
        let last = after.yesterday().ok()?.max(first);
        let whole_day = |date| Moment { date, time: None };
        return Some((whole_day(first), whole_day(last)));
    }
    let start = starts.instant(zone)?;
    let end = match ending {
        Ending::At(clock) => clock.instant(zone)?,
        Ending::After(_) if !has_an_end(component) => start,
        Ending::After(length) => start.checked_add(*length).ok()?,
    };
    let shown = |instant| {
        let local = zone.rules().to_datetime(instant);
        Moment {
            date: local.date(),
            time: Some(local.time()),
        }
    };
    Some((shown(start), shown(end.max(start))))
}

impl Clock {
    fn local(&self) -> Option<DateTime> {
        let as_if_utc = Timestamp::from_second(self.seconds).ok()?;
        Some(TimeZone::UTC.to_datetime(as_if_utc))
    }

    fn instant(&self, viewer: &Zone) -> Option<Timestamp> {
        let local = self.local()?;
        match self.zone {
            Tz::Floating => viewer.rules().to_timestamp(local).ok(),
            Tz::Fixed(offset) => {
                Timestamp::from_second(self.seconds - i64::from(offset.local_minus_utc())).ok()
            }
            Tz::Tz(_) => TimeZone::get(&self.zone.name()?)
                .ok()?
                .to_timestamp(local)
                .ok(),
        }
    }
}

fn is_whole_day(component: &ICalendarComponent) -> bool {
    let start = component
        .property(&ICalendarProperty::Dtstart)
        .or_else(|| component.property(&ICalendarProperty::RecurrenceId));
    matches!(
        start.and_then(|entry| entry.values.first()),
        Some(ICalendarValue::PartialDateTime(start)) if !start.has_time()
    )
}

fn has_an_end(component: &ICalendarComponent) -> bool {
    component.has_property(&ICalendarProperty::Dtend)
        || component.has_property(&ICalendarProperty::Duration)
}

fn is_private(component: &ICalendarComponent) -> bool {
    matches!(
        component
            .property(&ICalendarProperty::Class)
            .and_then(|entry| entry.values.first()),
        Some(ICalendarValue::Classification(
            ICalendarClassification::Private | ICalendarClassification::Confidential
        ))
    )
}

fn count_rules(component: &ICalendarComponent) -> usize {
    let entries = component.entries.iter();
    entries
        .filter(|entry| entry.name == ICalendarProperty::Rrule)
        .count()
}

fn repeats_too_densely(component: &ICalendarComponent) -> bool {
    component.entries.iter().any(|entry| {
        matches!(
            entry.values.first(),
            Some(ICalendarValue::RecurrenceRule(rule))
                if [&rule.byhour, &rule.byminute, &rule.bysecond]
                    .into_iter()
                    .map(|times| times.len().max(1))
                    .product::<usize>() > MOST_TIMES_A_DAY
        )
    })
}

fn text_of(component: &ICalendarComponent, property: &ICalendarProperty) -> Option<String> {
    let text = component.property(property)?.values.first()?.as_text()?;
    let text: String = text.trim().chars().take(LONGEST_TEXT).collect();
    (!text.is_empty()).then_some(text)
}

impl fmt::Display for InvalidPeriod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Backwards => "the last day is before the first",
            Self::TooLong => "ask for at most a year at a time",
        })
    }
}

impl std::error::Error for InvalidPeriod {}
