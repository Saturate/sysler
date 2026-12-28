mod phrases;

use jiff::{
    ToSpan,
    civil::{Date, DateTime, Time, Weekday},
};
use serde::Serialize;
use utoipa::ToSchema;

use crate::{
    Board, Cadence, DayOfMonth, DayOfYear, Due, Every, LabelId, Priority, RepeatRule, Title, Unit,
    Weekdays, Zone,
};
use phrases::{Phrase, Word, phrase_at};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Proposal {
    pub title: Title,
    pub due: Option<Due>,
    pub repeat: Option<RepeatRule>,
    pub priority: Option<Priority>,
    pub labels: Vec<Title>,
    pub understood: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct QuickAddReply {
    title: Title,
    due: Option<Due>,
    repeat: Option<RepeatRule>,
    priority: Option<Priority>,
    labels: Vec<ProposedLabel>,
    understood: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ProposedLabel {
    name: Title,
    id: Option<LabelId>,
}

impl Proposal {
    pub fn for_board(self, board: Option<&Board>) -> QuickAddReply {
        let labels = self.labels.into_iter();
        QuickAddReply {
            title: self.title,
            due: self.due,
            repeat: self.repeat,
            priority: self.priority,
            labels: labels
                .map(|name| ProposedLabel {
                    id: board.and_then(|board| board.label_named(&name)),
                    name,
                })
                .collect(),
            understood: self.understood,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Repeating {
    Each { every: Every, unit: Unit },
    AfterCompletion { every: Every, unit: Unit },
    OnWeekdays { every: Every, days: Weekdays },
    OnDayOfMonth(DayOfMonth),
    OnLastDayOfMonth,
    OnDayOfYear(DayOfYear),
}

#[derive(Default)]
struct Understood {
    date: Option<Date>,
    time: Option<Time>,
    repeat: Option<Repeating>,
    priority: Option<Priority>,
    labels: Vec<Title>,
}

pub fn quick_add(text: &Title, now: DateTime, zone: &Zone) -> Proposal {
    let words: Vec<_> = text.as_str().split_whitespace().map(Word::new).collect();
    let mut understood = Understood::default();
    let (mut title, mut used) = (Vec::new(), Vec::new());
    let mut rest = words.as_slice();
    while let Some((first, after_first)) = rest.split_first() {
        let accepted = phrase_at(rest, now.date())
            .filter(|(_, phrase)| understood.accept(phrase))
            .and_then(|(length, _)| rest.split_at_checked(length));
        if let Some((phrase, after)) = accepted {
            used.push(Word::join(phrase));
            rest = after;
        } else {
            title.push(*first.raw());
            rest = after_first;
        }
    }
    let plain = || Proposal {
        title: text.clone(),
        due: None,
        repeat: None,
        priority: None,
        labels: Vec::new(),
        understood: Vec::new(),
    };
    let Ok(title) = Title::new(&title.join(" ")) else {
        return plain();
    };
    let Some((due, repeat)) = understood.schedule(now, zone) else {
        return plain();
    };
    Proposal {
        title,
        due,
        repeat,
        priority: understood.priority,
        labels: understood.labels,
        understood: used,
    }
}

impl Understood {
    fn accept(&mut self, phrase: &Phrase) -> bool {
        match phrase {
            Phrase::Date(date) => fill(&mut self.date, *date),
            Phrase::Time(time) => fill(&mut self.time, *time),
            Phrase::Repeat(repeat) => fill(&mut self.repeat, *repeat),
            Phrase::Priority(priority) => fill(&mut self.priority, *priority),
            Phrase::Label(label) => {
                let name = label.as_str().to_lowercase();
                let is_new = |known: &Title| known.as_str().to_lowercase() != name;
                if self.labels.iter().all(is_new) {
                    self.labels.push(label.clone());
                }
                true
            }
        }
    }

    fn schedule(&self, now: DateTime, zone: &Zone) -> Option<(Option<Due>, Option<RepeatRule>)> {
        if self.date.is_none() && self.time.is_none() && self.repeat.is_none() {
            return Some((None, None));
        }
        let has_passed = self.time.is_some_and(|time| time <= now.time());
        let start = match self.date {
            Some(date) => date,
            None if has_passed => now.date().tomorrow().ok()?,
            None => now.date(),
        };
        let (date, rule) = match self.repeat {
            Some(repeat) => {
                let date = repeat.first_from(start)?;
                (date, Some(repeat.rule(date)?))
            }
            None => (start, None),
        };
        let due = Due {
            date,
            time: self.time,
            zone: zone.clone(),
        };
        Some((Some(due), rule))
    }
}

fn fill<T>(slot: &mut Option<T>, value: T) -> bool {
    let is_free = slot.is_none();
    if is_free {
        *slot = Some(value);
    }
    is_free
}

impl Repeating {
    fn first_from(self, start: Date) -> Option<Date> {
        match self {
            Self::Each { .. } | Self::AfterCompletion { .. } => Some(start),
            Self::OnWeekdays { days, .. } => {
                first_day(start, |date| days.iter().any(|day| day == date.weekday()))
            }
            Self::OnDayOfMonth(day) => first_day(start, |date| date.day() == day.get()),
            Self::OnLastDayOfMonth => Some(start.last_of_month()),
            Self::OnDayOfYear(day) => next_time(day, start),
        }
    }

    fn rule(self, due: Date) -> Option<RepeatRule> {
        let once = Every::new(1)?;
        let (every, cadence) = match self {
            Self::AfterCompletion { every, unit } => {
                return Some(RepeatRule::FromCompletion { every, unit });
            }
            Self::Each { every, unit } => (every, follow(unit, due)?),
            Self::OnWeekdays { every, days } => (every, Cadence::Weekly { days }),
            Self::OnDayOfMonth(day) => (once, Cadence::MonthlyOn { day }),
            Self::OnLastDayOfMonth => (once, Cadence::MonthlyOnLastDay),
            Self::OnDayOfYear(day) => (once, Cadence::YearlyOn(day)),
        };
        Some(RepeatRule::FromDue { every, cadence })
    }
}

fn follow(unit: Unit, due: Date) -> Option<Cadence> {
    Some(match unit {
        Unit::Days => Cadence::Daily,
        Unit::Weeks => Cadence::Weekly {
            days: Weekdays::new([due.weekday()])?,
        },
        Unit::Months => Cadence::MonthlyOn {
            day: DayOfMonth::new(due.day())?,
        },
        Unit::Years => Cadence::YearlyOn(DayOfYear::new(due.month(), due.day())?),
    })
}

fn first_day(start: Date, is_wanted: impl Fn(Date) -> bool) -> Option<Date> {
    const LONGEST_GAP_BETWEEN_EQUAL_DAYS_OF_A_MONTH: usize = 62;
    start
        .series(1.day())
        .take(LONGEST_GAP_BETWEEN_EQUAL_DAYS_OF_A_MONTH)
        .find(|date| is_wanted(*date))
}

fn next_time(day: DayOfYear, start: Date) -> Option<Date> {
    const LONGEST_GAP_BETWEEN_LEAP_YEARS: i16 = 8;
    (0..=LONGEST_GAP_BETWEEN_LEAP_YEARS)
        .filter_map(|years| {
            let year = start.year().checked_add(years)?;
            Date::new(year, day.month(), day.day()).ok()
        })
        .find(|date| *date >= start)
}

fn next_weekday(today: Date, weekday: Weekday) -> Option<Date> {
    today.nth_weekday(1, weekday).ok()
}
