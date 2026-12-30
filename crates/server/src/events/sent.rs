use calcard::{
    Entry, Parser,
    common::timezone::Tz,
    icalendar::{
        ICalendar, ICalendarComponent, ICalendarComponentType, ICalendarParameterName,
        ICalendarProperty, ICalendarStatus,
    },
};
use domain::{Due, Title, Zone};

use super::{Clock, is_whole_day};

const WHAT_A_TASK_HAS_NO_ROOM_FOR: [ICalendarProperty; 8] = [
    ICalendarProperty::Rrule,
    ICalendarProperty::Rdate,
    ICalendarProperty::RecurrenceId,
    ICalendarProperty::Attendee,
    ICalendarProperty::Location,
    ICalendarProperty::Description,
    ICalendarProperty::Url,
    ICalendarProperty::Attach,
];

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
            title: text(event, &ICalendarProperty::Summary).unwrap_or_default(),
            is_whole_day: is_whole_day(event),
            starts: start_of(event, &calendar).ok_or(NotATask::Unreadable)?,
        })
    }

    pub fn title_unless(&self, shown: &str) -> Result<Option<Title>, NotATask> {
        if self.title == shown {
            return Ok(None);
        }
        self.title().map(Some)
    }

    pub fn title(&self) -> Result<Title, NotATask> {
        Title::new(&self.title).map_err(|_| NotATask::Unreadable)
    }

    pub fn zone(&self) -> Option<Zone> {
        if self.is_whole_day || self.starts.zone.is_utc() {
            return None;
        }
        Zone::named(&self.starts.zone.name()?).ok()
    }

    pub fn due_unless(&self, current: &Due) -> Result<Option<Due>, NotATask> {
        let due = self.due_in(&current.zone).ok_or(NotATask::Unreadable)?;
        let is_same_moment = due.time.is_some() == current.time.is_some()
            && due.instant().ok() == current.instant().ok();
        Ok((!is_same_moment).then_some(due))
    }

    pub fn due_in(&self, zone: &Zone) -> Option<Due> {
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
    let mut entries = calendar.components.iter().filter(|component| {
        matches!(
            component.component_type,
            ICalendarComponentType::VEvent
                | ICalendarComponentType::VTodo
                | ICalendarComponentType::VJournal
        )
    });
    match (entries.next(), entries.next()) {
        (Some(event), None) if event.component_type == ICalendarComponentType::VEvent => Ok(event),
        _ => Err(NotATask::NotOneEvent),
    }
}

fn holds_more_than_a_task(event: &ICalendarComponent) -> bool {
    let is_blank = |property| text(event, property).is_some_and(|text| text.trim().is_empty());
    event.status() == Some(&ICalendarStatus::Cancelled)
        || WHAT_A_TASK_HAS_NO_ROOM_FOR
            .iter()
            .any(|property| event.has_property(property) && !is_blank(property))
}

fn start_of(event: &ICalendarComponent, calendar: &ICalendar) -> Option<Clock> {
    let expanded = calendar.expand_dates(Tz::Floating, 1);
    let start = expanded.events.first()?.start;
    let starts = Clock {
        seconds: start.naive_local().and_utc().timestamp(),
        zone: start.timezone(),
    };
    let names_a_zone = event
        .property(&ICalendarProperty::Dtstart)?
        .parameters(&ICalendarParameterName::Tzid)
        .next()
        .is_some();
    let is_in_an_unknown_zone = names_a_zone && starts.zone.is_floating();
    (!is_in_an_unknown_zone).then_some(starts)
}

fn text(event: &ICalendarComponent, property: &ICalendarProperty) -> Option<String> {
    let Some(value) = event.property(property)?.values.first() else {
        return Some(String::new());
    };
    value.as_text().map(str::to_owned)
}
