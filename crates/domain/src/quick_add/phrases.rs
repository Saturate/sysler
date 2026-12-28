use jiff::{
    ToSpan,
    civil::{Date, Time, Weekday},
};

use super::{Repeating, first_day, next_time, next_weekday};
use crate::{DayOfMonth, DayOfYear, Every, Priority, Title, Unit, Weekdays};

pub(super) enum Phrase {
    Date(Date),
    Time(Time),
    Repeat(Repeating),
    Priority(Priority),
    Label(Title),
}

pub(super) struct Word<'a> {
    raw: &'a str,
    key: String,
}

type Found<T> = Option<(usize, T)>;

const TODAY: &[&str] = &["today", "i dag", "idag"];
const TOMORROW: &[&str] = &["tomorrow", "i morgen", "imorgen"];
const DAY_AFTER_TOMORROW: &[&str] = &[
    "day after tomorrow",
    "the day after tomorrow",
    "i overmorgen",
    "overmorgen",
];
const BEFORE_A_DATE: &[&str] = &[
    "due by",
    "due on",
    "starting on",
    "on the",
    "by the",
    "from the",
    "senest d.",
    "senest den",
    "senest på",
    "fra d.",
    "fra den",
    "due",
    "by",
    "on",
    "from",
    "starting",
    "senest",
    "på",
    "fra",
    "den",
    "d.",
    "d",
];
const BEFORE_A_DAY_OF_THE_MONTH: &[&str] = &[
    "on the",
    "by the",
    "from the",
    "senest d.",
    "senest den",
    "fra d.",
    "fra den",
    "den",
    "d.",
    "d",
];
const BEFORE_A_TIME: &[&str] = &["at", "kl.", "kl", "klokken"];
const NEXT: &[&str] = &["next", "næste"];
const AFTER: &[&str] = &["in", "om"];
const EVERY: &[&str] = &["i hver", "i hvert", "every", "hver", "hvert"];
const EVERY_OTHER: &[&str] = &["other", "second", "anden", "andet"];
const WORKDAYS: &[&str] = &["weekday", "workday", "hverdag"];
const LAST_DAY_OF_EVERY_MONTH: &[&str] = &[
    "on the last day of every month",
    "the last day of every month",
    "last day of every month",
    "den sidste dag i hver måned",
    "sidste dag i hver måned",
];
const OF_THE_MONTH: &[&str] = &["of the month", "of every month", "i måneden"];
const AFTER_COMPLETION: &[&str] = &["after completion", "efter udførelse"];
const AND: &[&str] = &["and", "og", "&"];
const COUNTS: [&[&str]; 12] = [
    &["a", "an", "one", "en", "et"],
    &["two", "to"],
    &["three", "tre"],
    &["four", "fire"],
    &["five", "fem"],
    &["six", "seks"],
    &["seven", "syv"],
    &["eight", "otte"],
    &["nine", "ni"],
    &["ten", "ti"],
    &["eleven", "elleve"],
    &["twelve", "tolv"],
];
const UNITS: [(Unit, &[&str]); 4] = [
    (Unit::Days, &["day", "days", "dag", "dage"]),
    (Unit::Weeks, &["week", "weeks", "uge", "uger"]),
    (Unit::Months, &["month", "months", "måned", "måneder"]),
    (Unit::Years, &["year", "years", "år"]),
];
const WEEKDAYS: [(Weekday, &[&str]); 7] = [
    (Weekday::Monday, &["monday", "mandag"]),
    (Weekday::Tuesday, &["tuesday", "tirsdag"]),
    (Weekday::Wednesday, &["wednesday", "onsdag"]),
    (Weekday::Thursday, &["thursday", "torsdag"]),
    (Weekday::Friday, &["friday", "fredag"]),
    (Weekday::Saturday, &["saturday", "lørdag"]),
    (Weekday::Sunday, &["sunday", "søndag"]),
];
const MONTHS: [(i8, &[&str]); 12] = [
    (1, &["january", "januar", "jan"]),
    (2, &["february", "februar", "feb"]),
    (3, &["march", "marts", "mar"]),
    (4, &["april", "apr"]),
    (5, &["may", "maj"]),
    (6, &["june", "juni", "jun"]),
    (7, &["july", "juli", "jul"]),
    (8, &["august", "aug"]),
    (9, &["september", "sept", "sep"]),
    (10, &["october", "oktober", "oct", "okt"]),
    (11, &["november", "nov"]),
    (12, &["december", "dec"]),
];
const PRIORITIES: [(Priority, &[&str]); 3] = [
    (Priority::High, &["!high", "!høj"]),
    (Priority::Normal, &["!normal"]),
    (Priority::Low, &["!low", "!lav"]),
];

impl<'a> Word<'a> {
    pub(super) fn new(raw: &'a str) -> Self {
        let key = raw.trim_end_matches([',', ';', '!', '?']).to_lowercase();
        Self { raw, key }
    }

    pub(super) fn raw(&self) -> &&'a str {
        &self.raw
    }

    pub(super) fn join(words: &[Self]) -> String {
        let raw: Vec<_> = words.iter().map(|word| word.raw).collect();
        raw.join(" ")
    }

    fn is(&self, text: &str) -> bool {
        self.key == text || self.key.trim_end_matches('.') == text
    }
}

pub(super) fn phrase_at(words: &[Word<'_>], today: Date) -> Option<(usize, Phrase)> {
    None.or_else(|| label(words).map(|(length, label)| (length, Phrase::Label(label))))
        .or_else(|| priority(words).map(|(length, level)| (length, Phrase::Priority(level))))
        .or_else(|| repeat(words, today).map(|(length, repeat)| (length, Phrase::Repeat(repeat))))
        .or_else(|| date(words, today).map(|(length, date)| (length, Phrase::Date(date))))
        .or_else(|| time(words).map(|(length, time)| (length, Phrase::Time(time))))
}

fn label(words: &[Word<'_>]) -> Found<Title> {
    let raw = words.first()?.raw.strip_prefix('#')?;
    let name = raw.trim_end_matches([',', ';', '.', '!', '?']);
    let is_a_name = name.starts_with(char::is_alphabetic);
    is_a_name.then_some((1, Title::new(name).ok()?))
}

fn priority(words: &[Word<'_>]) -> Found<Priority> {
    Some((1, named(words, &PRIORITIES)?))
}

fn repeat(words: &[Word<'_>], today: Date) -> Found<Repeating> {
    if let Some(length) = starts_with(words, LAST_DAY_OF_EVERY_MONTH) {
        return Some((length, Repeating::OnLastDayOfMonth));
    }
    let every = starts_with(words, EVERY)?;
    let rest = words.get(every..)?;
    let (length, repeat) = interval(rest)
        .or_else(|| weekdays(rest))
        .or_else(|| day_of_year(rest).map(|(n, day)| (n, Repeating::OnDayOfYear(day))))
        .or_else(|| monthly(rest, today))?;
    Some((every + length, repeat))
}

fn interval(words: &[Word<'_>]) -> Found<Repeating> {
    let (counted, every) = if starts_with(words, EVERY_OTHER).is_some() {
        (1, 2)
    } else {
        match words.first().and_then(|word| count(word).or(nth(word))) {
            Some(every) => (1, every),
            None => (0, 1),
        }
    };
    let every = Every::new(every)?;
    let unit = named(words.get(counted..)?, &UNITS)?;
    let length = counted + 1;
    match starts_with(words.get(length..)?, AFTER_COMPLETION) {
        Some(tail) => Some((length + tail, Repeating::AfterCompletion { every, unit })),
        None => Some((length, Repeating::Each { every, unit })),
    }
}

fn weekdays(words: &[Word<'_>]) -> Found<Repeating> {
    let (skipped, every) = match starts_with(words, EVERY_OTHER) {
        Some(length) => (length, Every::new(2)?),
        None => (0, Every::new(1)?),
    };
    let rest = words.get(skipped..)?;
    let (length, days) = match starts_with(rest, WORKDAYS) {
        Some(length) => (
            length,
            WEEKDAYS.iter().take(5).map(|(day, _)| *day).collect(),
        ),
        None => list_of_weekdays(rest)?,
    };
    let days = Weekdays::new(days)?;
    Some((skipped + length, Repeating::OnWeekdays { every, days }))
}

fn list_of_weekdays(words: &[Word<'_>]) -> Found<Vec<Weekday>> {
    let mut days = vec![named(words, &WEEKDAYS)?];
    let mut length = 1;
    loop {
        let rest = words.get(length..)?;
        let has_comma = words
            .get(length - 1)
            .is_some_and(|word| word.raw.ends_with(','));
        let joined = match starts_with(rest, AND) {
            Some(and) => and,
            None if has_comma => 0,
            None => return Some((length, days)),
        };
        let Some(day) = rest.get(joined..).and_then(|rest| named(rest, &WEEKDAYS)) else {
            return Some((length, days));
        };
        days.push(day);
        length += joined + 1;
    }
}

fn monthly(words: &[Word<'_>], today: Date) -> Found<Repeating> {
    let marker = starts_with(words, &["d.", "d", "den"]).unwrap_or(0);
    let day = nth(words.get(marker)?)?;
    let length = marker + 1;
    let tail = starts_with(words.get(length..)?, OF_THE_MONTH);
    let length = length + tail.unwrap_or(0);
    if tail.is_none() && !ends_here(words.get(length..)?, today) {
        return None;
    }
    let day = DayOfMonth::new(i8::try_from(day).ok()?)?;
    Some((length, Repeating::OnDayOfMonth(day)))
}

fn date(words: &[Word<'_>], today: Date) -> Found<Date> {
    let after = |marker: usize| {
        let (length, date) = plain_date(words.get(marker..)?, today, marker > 0)?;
        Some((marker + length, date))
    };
    after(0)
        .or_else(|| after(starts_with(words, BEFORE_A_DATE)?))
        .or_else(|| day_of_this_month(words, today))
}

fn plain_date(words: &[Word<'_>], today: Date, has_marker: bool) -> Found<Date> {
    if let Some(length) = starts_with(words, TODAY) {
        return Some((length, today));
    }
    if let Some(length) = starts_with(words, TOMORROW) {
        return Some((length, today.tomorrow().ok()?));
    }
    if let Some(length) = starts_with(words, DAY_AFTER_TOMORROW) {
        return Some((length, today.checked_add(2.days()).ok()?));
    }
    if let Some(weekday) = named(words, &WEEKDAYS) {
        return Some((1, next_weekday(today, weekday)?));
    }
    in_the_next_week(words, today)
        .or_else(|| from_now(words, today))
        .or_else(|| written_out(words, today))
        .or_else(|| Some((1, in_numbers(words.first()?, today, has_marker)?)))
}

fn in_the_next_week(words: &[Word<'_>], today: Date) -> Found<Date> {
    let next = starts_with(words, NEXT)?;
    let weekday = named(words.get(next..)?, &WEEKDAYS)?;
    let next_monday = next_weekday(today, Weekday::Monday)?;
    let date = first_day(next_monday, |date| date.weekday() == weekday)?;
    Some((next + 1, date))
}

fn from_now(words: &[Word<'_>], today: Date) -> Found<Date> {
    let marker = starts_with(words, AFTER)?;
    let amount = i64::from(Every::new(count(words.get(marker)?)?)?.get());
    let unit = named(words.get(marker + 1..)?, &UNITS)?;
    let span = match unit {
        Unit::Days => amount.days(),
        Unit::Weeks => amount.weeks(),
        Unit::Months => amount.months(),
        Unit::Years => amount.years(),
    };
    Some((marker + 2, today.checked_add(span).ok()?))
}

fn written_out(words: &[Word<'_>], today: Date) -> Found<Date> {
    let (length, day) = day_of_year(words)?;
    let year = words.get(length).and_then(|word| year(&word.key));
    match year {
        Some(year) => Some((length + 1, Date::new(year, day.month(), day.day()).ok()?)),
        None => Some((length, next_time(day, today)?)),
    }
}

fn day_of_year(words: &[Word<'_>]) -> Found<DayOfYear> {
    let [first, second, ..] = words else {
        return None;
    };
    let read = |day: &Word<'_>, month: &Word<'_>| {
        let month = named(std::slice::from_ref(month), &MONTHS)?;
        DayOfYear::new(month, i8::try_from(number(day).or(nth(day))?).ok()?)
    };
    let day = read(first, second).or_else(|| read(second, first))?;
    Some((2, day))
}

fn in_numbers(word: &Word<'_>, today: Date, has_marker: bool) -> Option<Date> {
    let text = word.key.trim_end_matches('.');
    if text.len() == "2027-01-31".len()
        && let Ok(date) = text.parse()
    {
        return Some(date);
    }
    let parts: Vec<_> = text.split(['/', '-', '.']).collect();
    let small = |part: &str| (part.len() <= 2).then(|| digits(part))?;
    match parts.as_slice() {
        [day, month, last] => Date::new(year(last)?, small(month)?, small(day)?).ok(),
        [day, month] if has_marker && text.contains('/') => {
            next_time(DayOfYear::new(small(month)?, small(day)?)?, today)
        }
        _ => None,
    }
}

fn day_of_this_month(words: &[Word<'_>], today: Date) -> Found<Date> {
    let marker = starts_with(words, BEFORE_A_DAY_OF_THE_MONTH)?;
    let day = DayOfMonth::new(i8::try_from(nth(words.get(marker)?)?).ok()?)?;
    let length = marker + 1;
    if !ends_here(words.get(length..)?, today) {
        return None;
    }
    let date = first_day(today, |date| date.day() == day.get())?;
    Some((length, date))
}

fn ends_here(rest: &[Word<'_>], today: Date) -> bool {
    rest.is_empty() || phrase_at(rest, today).is_some()
}

fn time(words: &[Word<'_>]) -> Found<Time> {
    let marker = starts_with(words, BEFORE_A_TIME).unwrap_or(0);
    let text = words.get(marker)?.key.trim_end_matches('.');
    let has_marker = marker > 0;
    let (clock, attached) = match text.strip_suffix("am").or(text.strip_suffix("pm")) {
        Some(clock) => (clock, Some(text.ends_with("pm"))),
        None => (text, None),
    };
    let next = words.get(marker + 1);
    let separate = next.and_then(|word| {
        let is_afternoon = word.is("pm");
        (is_afternoon || word.is("am")).then_some(is_afternoon)
    });
    let half = attached.or(separate);
    let length = marker + 1 + usize::from(attached.is_none() && separate.is_some());
    let (hour, minute) = match clock.split_once(':') {
        Some(parts) => parts,
        None => match clock.split_once('.') {
            Some(parts) if has_marker || half.is_some() => parts,
            None if has_marker || half.is_some() => (clock, "00"),
            _ => return None,
        },
    };
    if hour.len() > 2 || minute.len() != 2 {
        return None;
    }
    let (hour, minute) = (digits::<i8>(hour)?, digits(minute)?);
    let hour = match half {
        Some(is_afternoon) if (1..=12).contains(&hour) => {
            hour % 12 + if is_afternoon { 12 } else { 0 }
        }
        Some(_) => return None,
        None => hour,
    };
    Some((length, Time::new(hour, minute, 0, 0).ok()?))
}

fn starts_with(words: &[Word<'_>], phrases: &[&str]) -> Option<usize> {
    phrases.iter().find_map(|phrase| {
        let parts: Vec<_> = phrase.split(' ').collect();
        let start = words.get(..parts.len())?;
        let is_same = start.iter().zip(&parts).all(|(word, part)| word.is(part));
        is_same.then_some(parts.len())
    })
}

fn named<T: Copy>(words: &[Word<'_>], names: &[(T, &[&str])]) -> Option<T> {
    let word = words.first()?;
    names
        .iter()
        .find(|(_, names)| names.iter().any(|name| word.is(name)))
        .map(|(value, _)| *value)
}

fn count(word: &Word<'_>) -> Option<u16> {
    number(word).or_else(|| {
        let position = COUNTS
            .iter()
            .position(|names| names.contains(&&*word.key))?;
        u16::try_from(position + 1).ok()
    })
}

fn number(word: &Word<'_>) -> Option<u16> {
    digits(&word.key)
}

fn nth(word: &Word<'_>) -> Option<u16> {
    match &*word.key {
        "third" | "tredje" => return Some(3),
        "fourth" | "fjerde" => return Some(4),
        _ => {}
    }
    [".", "st", "nd", "rd", "th"]
        .iter()
        .find_map(|ending| digits(word.key.strip_suffix(ending)?))
}

fn year(text: &str) -> Option<i16> {
    let is_plausible = text.len() == 4 && text.starts_with("20");
    is_plausible.then(|| digits(text))?
}

fn digits<T: std::str::FromStr>(text: &str) -> Option<T> {
    let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok())?
}
