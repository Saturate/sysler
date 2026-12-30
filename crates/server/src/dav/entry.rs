use aws_lc_rs::digest::{SHA256, digest};
use domain::{Due, Status, Task, TaskId};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};

use super::place::{EntryName, Place};
use crate::store::GivenName;

const HOW_LONG_A_TASK_LASTS: SignedDuration = SignedDuration::from_mins(30);
const LONGEST_LINE: usize = 75;
const ALWAYS_THE_SAME_STAMP: &str = "20200101T000000Z";

pub struct Entry {
    pub place: Place,
    pub uid: String,
    pub file: String,
    pub version: String,
    pub period: Period,
    pub repeats: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub starts: Timestamp,
    pub ends: Timestamp,
}

struct When {
    lines: [String; 2],
    period: Period,
}

impl Entry {
    pub fn of(task: &Task, given: Option<&GivenName>) -> Option<Self> {
        if task.status != Status::Open || task.trashed_at.is_some() {
            return None;
        }
        let When { lines, period } = When::of(task.due.as_ref()?)?;
        let [starts, ends] = lines;
        let name = name_of(task.id, given);
        let uid = given.map_or_else(|| task.id.as_uuid().to_string(), |given| given.uid.clone());
        let file = [
            "BEGIN:VCALENDAR",
            "VERSION:2.0",
            "PRODID:-//Sysler//Tasks//EN",
            "BEGIN:VEVENT",
            &format!("UID:{}", escaped(&uid)),
            &format!("DTSTAMP:{ALWAYS_THE_SAME_STAMP}"),
            &starts,
            &ends,
            &format!("SUMMARY:{}", escaped(task.title.as_str())),
            "TRANSP:TRANSPARENT",
            "END:VEVENT",
            "END:VCALENDAR",
        ]
        .map(folded)
        .concat();
        Some(Self {
            place: Place::Entry(task.project, name),
            uid,
            version: version_of(&file),
            file,
            period,
            repeats: task.repeat.is_some(),
        })
    }
}

pub fn name_of(task: TaskId, given: Option<&GivenName>) -> EntryName {
    given
        .and_then(|given| EntryName::new(&given.name))
        .unwrap_or_else(|| EntryName::of(task))
}

impl When {
    fn of(due: &Due) -> Option<Self> {
        let starts = due.instant().ok()?;
        if due.time.is_some() {
            let ends = starts.checked_add(HOW_LONG_A_TASK_LASTS).ok()?;
            let written = |moment: Timestamp| {
                TimeZone::UTC
                    .to_datetime(moment)
                    .strftime("%Y%m%dT%H%M%SZ")
                    .to_string()
            };
            return Some(Self {
                lines: [
                    format!("DTSTART:{}", written(starts)),
                    format!("DTEND:{}", written(ends)),
                ],
                period: Period { starts, ends },
            });
        }
        let day_after = Due {
            date: due.date.tomorrow().ok()?,
            ..due.clone()
        };
        Some(Self {
            lines: [
                format!("DTSTART;VALUE=DATE:{}", due.date.strftime("%Y%m%d")),
                format!("DTEND;VALUE=DATE:{}", day_after.date.strftime("%Y%m%d")),
            ],
            period: Period {
                starts,
                ends: day_after.instant().ok()?,
            },
        })
    }
}

fn version_of(file: &str) -> String {
    let hash = digest(&SHA256, file.as_bytes());
    let digits: String = hash
        .as_ref()
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("\"{digits}\"")
}

pub fn without_characters_xml_forbids(text: &str) -> String {
    text.chars()
        .filter(|letter| match letter {
            '\n' | '\t' => true,
            '\u{fffe}' | '\u{ffff}' => false,
            other => !other.is_control(),
        })
        .collect()
}

fn escaped(text: &str) -> String {
    without_characters_xml_forbids(text)
        .replace('\\', r"\\")
        .replace(';', r"\;")
        .replace(',', r"\,")
        .replace('\n', r"\n")
}

fn folded(line: &str) -> String {
    let mut folded = String::with_capacity(line.len() + 2);
    let mut length = 0;
    for letter in line.chars() {
        if length + letter.len_utf8() > LONGEST_LINE {
            folded.push_str("\r\n ");
            length = 1;
        }
        folded.push(letter);
        length += letter.len_utf8();
    }
    folded.push_str("\r\n");
    folded
}
