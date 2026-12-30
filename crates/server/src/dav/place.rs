use std::fmt;

use domain::{ProjectId, TaskId, UserId};
use uuid::Uuid;

const LONGEST_NAME: usize = 255;
const FILE_ENDING: &str = ".ics";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Place {
    Root,
    Person(UserId),
    Home,
    Calendar(ProjectId),
    Entry(ProjectId, EntryName),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntryName(String);

impl Place {
    pub fn at(path: &str) -> Option<Self> {
        let path = path.strip_prefix("/dav")?;
        let path = path.strip_suffix('/').unwrap_or(path);
        let parts: Vec<&str> = path.split('/').collect();
        match parts.as_slice() {
            [""] => Some(Self::Root),
            ["", "people", person] => Some(Self::Person(id(person)?.into())),
            ["", "calendars"] => Some(Self::Home),
            ["", "calendars", project] => Some(Self::Calendar(id(project)?.into())),
            ["", "calendars", project, file] => {
                let file = without_escapes(file)?;
                let name = EntryName::new(file.strip_suffix(FILE_ENDING)?)?;
                Some(Self::Entry(id(project)?.into(), name))
            }
            _ => None,
        }
    }

    pub fn meant_by(href: &str) -> Option<Self> {
        let path = match href.split_once("://") {
            Some((_, rest)) => rest.find('/').and_then(|start| rest.get(start..))?,
            None => href,
        };
        Self::at(path)
    }
}

impl EntryName {
    pub fn new(text: &str) -> Option<Self> {
        let is_safe = !text.is_empty()
            && text.len() <= LONGEST_NAME
            && !text.starts_with('.')
            && !text.contains(|letter: char| letter.is_control() || matches!(letter, '/' | '\\'));
        is_safe.then(|| Self(text.to_owned()))
    }

    pub fn of(task: TaskId) -> Self {
        Self(task.as_uuid().to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn as_task(&self) -> Option<TaskId> {
        id(&self.0).map(TaskId::from)
    }
}

pub fn id(text: &str) -> Option<Uuid> {
    let id = Uuid::try_parse(text).ok()?;
    (id.to_string() == text).then_some(id)
}

fn without_escapes(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        let (digits, rest) = part.split_at_checked(2)?;
        if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        bytes.push(u8::from_str_radix(digits, 16).ok()?);
        bytes.extend_from_slice(rest.as_bytes());
    }
    String::from_utf8(bytes).ok()
}

impl fmt::Display for EntryName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                write!(f, "{}", char::from(byte))?;
            } else {
                write!(f, "%{byte:02X}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root => f.write_str("/dav/"),
            Self::Person(user) => write!(f, "/dav/people/{}/", user.as_uuid()),
            Self::Home => f.write_str("/dav/calendars/"),
            Self::Calendar(project) => write!(f, "/dav/calendars/{}/", project.as_uuid()),
            Self::Entry(project, name) => {
                write!(
                    f,
                    "/dav/calendars/{}/{name}{FILE_ENDING}",
                    project.as_uuid()
                )
            }
        }
    }
}
