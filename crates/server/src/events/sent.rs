use calcard::{
    Entry, Parser,
    common::timezone::Tz,
    icalendar::{
        ICalendar, ICalendarComponent, ICalendarComponentType, ICalendarEntry,
        ICalendarParameterName, ICalendarProperty, ICalendarStatus, ICalendarValue,
    },
};
use domain::{Due, Title, Zone};

use super::{Clock, is_private, is_whole_day};

const NOT_IN_THE_STANDARD: [&str; 2] = ["X-ALT-DESC", "X-GOOGLE-CONFERENCE"];

pub struct SentEvent {
    pub uid: String,
    title: String,
    starts: Clock,
    is_whole_day: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotATask {
    Unreadable,
    NotOneEvent,
    HoldsMore,
}

impl SentEvent {
    pub fn read(file: &str) -> Result<Self, NotATask> {
        let mut parser = Parser::new(file);
        let Entry::ICalendar(calendar) = parser.entry() else {
            return Err(NotATask::Unreadable);
        };
        if !matches!(parser.entry(), Entry::Eof) {
            return Err(NotATask::NotOneEvent);
        }
        let event = only_event(&calendar)?;
        if holds_more_than_a_task(event) {
            return Err(NotATask::HoldsMore);
        }
        Ok(Self {
            uid: event.uid().ok_or(NotATask::Unreadable)?.to_owned(),
            title: event
                .property(&ICalendarProperty::Summary)
                .and_then(|entry| entry.values.first()?.as_text())
                .map(str::to_owned)
                .unwrap_or_default(),
            is_whole_day: is_whole_day(event),
            starts: start_of(event, &calendar).ok_or(NotATask::Unreadable)?,
        })
    }

    pub fn title(&self) -> Result<Title, NotATask> {
        Title::new(&self.title).map_err(|_| NotATask::Unreadable)
    }

    pub fn title_unless(&self, shown: &str) -> Result<Option<Title>, NotATask> {
        if self.title == shown {
            return Ok(None);
        }
        self.title().map(Some)
    }

    pub fn zone(&self) -> Option<Zone> {
        let names_a_place = matches!(self.starts.zone, Tz::Tz(_)) && !self.starts.zone.is_utc();
        if self.is_whole_day || !names_a_place {
            return None;
        }
        Zone::named(&self.starts.zone.name()?).ok()
    }

    pub fn due_unless(&self, current: &Due) -> Result<Option<Due>, NotATask> {
        let is_same_moment = if self.is_whole_day {
            current.time.is_none()
                && self.starts.local().map(|local| local.date()) == Some(current.date)
        } else {
            current.time.is_some() && self.starts.instant(&current.zone) == current.instant().ok()
        };
        if is_same_moment {
            return Ok(None);
        }
        self.due_in(&current.zone).map(Some)
    }

    pub fn due_in(&self, zone: &Zone) -> Result<Due, NotATask> {
        let due = self.nearest_due_in(zone).ok_or(NotATask::Unreadable)?;
        let is_exact = self.is_whole_day || due.instant().ok() == self.starts.instant(zone);
        is_exact.then_some(due).ok_or(NotATask::Unreadable)
    }

    fn nearest_due_in(&self, zone: &Zone) -> Option<Due> {
        let local = if self.is_whole_day {
            self.starts.local()?
        } else {
            zone.rules().to_datetime(self.starts.instant(zone)?)
        };
        Some(Due {
            date: local.date(),
            time: (!self.is_whole_day).then_some(local.time()),
            zone: zone.clone(),
        })
    }
}

fn only_event(calendar: &ICalendar) -> Result<&ICalendarComponent, NotATask> {
    let mut event = None;
    for component in &calendar.components {
        match component.component_type {
            ICalendarComponentType::VEvent if event.is_none() => event = Some(component),
            ICalendarComponentType::VCalendar
            | ICalendarComponentType::VTimezone
            | ICalendarComponentType::Standard
            | ICalendarComponentType::Daylight
            | ICalendarComponentType::VAlarm => {}
            _ => return Err(NotATask::NotOneEvent),
        }
    }
    event.ok_or(NotATask::NotOneEvent)
}

fn holds_more_than_a_task(event: &ICalendarComponent) -> bool {
    let is_blank = |entry: &ICalendarEntry| {
        let mut values = entry.values.iter();
        values.all(|value| value.as_text().is_some_and(|text| text.trim().is_empty()))
    };
    event.status() == Some(&ICalendarStatus::Cancelled)
        || is_private(event)
        || event
            .entries
            .iter()
            .any(|entry| !fits_a_task(&entry.name) && !is_blank(entry))
}

fn fits_a_task(property: &ICalendarProperty) -> bool {
    match property {
        ICalendarProperty::Rrule
        | ICalendarProperty::Rdate
        | ICalendarProperty::RecurrenceId
        | ICalendarProperty::Attendee
        | ICalendarProperty::Location
        | ICalendarProperty::Geo
        | ICalendarProperty::Description
        | ICalendarProperty::StyledDescription
        | ICalendarProperty::Comment
        | ICalendarProperty::Contact
        | ICalendarProperty::Categories
        | ICalendarProperty::Conference
        | ICalendarProperty::Resources
        | ICalendarProperty::Image
        | ICalendarProperty::Url
        | ICalendarProperty::Attach => false,
        ICalendarProperty::Other(name) => !NOT_IN_THE_STANDARD
            .iter()
            .any(|other| name.eq_ignore_ascii_case(other)),
        _ => true,
    }
}

fn start_of(event: &ICalendarComponent, calendar: &ICalendar) -> Option<Clock> {
    let entry = event.property(&ICalendarProperty::Dtstart)?;
    let ICalendarValue::PartialDateTime(start) = entry.values.first()? else {
        return None;
    };
    let start = start.to_date_time()?;
    let named = entry
        .parameters(&ICalendarParameterName::Tzid)
        .next()
        .map(|zone| zone.as_text());
    let zone = match (start.offset, named) {
        (Some(offset), _) => Tz::Fixed(offset),
        (None, Some(name)) => calendar.build_tz_resolver().resolve(name?)?,
        (None, None) => Tz::Floating,
    };
    Some(Clock {
        seconds: start.date_time.and_utc().timestamp(),
        zone,
    })
}
