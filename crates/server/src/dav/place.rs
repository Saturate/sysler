use std::fmt;

use domain::{ProjectId, TaskId, UserId};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Root,
    Person(UserId),
    Home,
    Calendar(ProjectId),
    Entry(ProjectId, TaskId),
}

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
                let task = id(file.strip_suffix(".ics")?)?;
                Some(Self::Entry(id(project)?.into(), task.into()))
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

fn id(text: &str) -> Option<Uuid> {
    let id = Uuid::try_parse(text).ok()?;
    (id.to_string() == text).then_some(id)
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root => f.write_str("/dav/"),
            Self::Person(user) => write!(f, "/dav/people/{}/", user.as_uuid()),
            Self::Home => f.write_str("/dav/calendars/"),
            Self::Calendar(project) => write!(f, "/dav/calendars/{}/", project.as_uuid()),
            Self::Entry(project, task) => write!(
                f,
                "/dav/calendars/{}/{}.ics",
                project.as_uuid(),
                task.as_uuid()
            ),
        }
    }
}
