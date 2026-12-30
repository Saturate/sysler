use axum::http::StatusCode;
use domain::{Project, UserId};
use io_webdav::{
    rfc4791::calendar::{CALENDAR, CALENDAR_MULTIGET, CALENDAR_QUERY},
    rfc4918::{DAV, WebdavProperty},
    server::{
        multistatus::{WebdavDataType, WebdavPropBody, WebdavPropContent, WebdavResponseBody},
        name::WebdavPropName,
    },
};

use super::{
    Calendar,
    colour::colour_of,
    entry::{Entry, without_characters_xml_forbids},
    limits::Asked,
    place::Place,
};

const COLLECTION: WebdavProperty = of_dav("collection");
const PRINCIPAL: WebdavProperty = of_dav("principal");
const READ: WebdavProperty = of_dav("read");
const WRITE_CONTENT: WebdavProperty = of_dav("write-content");
const BIND: WebdavProperty = of_dav("bind");
const READ_OWN_RIGHTS: WebdavProperty = of_dav("read-current-user-privilege-set");
const SYNC_COLLECTION: WebdavProperty = of_dav("sync-collection");
const WHAT_A_CALENDAR_HOLDS: &str = "VEVENT";

const ALL: [WebdavPropName; 15] = [
    WebdavPropName::ResourceType,
    WebdavPropName::DisplayName,
    WebdavPropName::Owner,
    WebdavPropName::CurrentUserPrincipal,
    WebdavPropName::PrincipalUrl,
    WebdavPropName::CurrentUserPrivilegeSet,
    WebdavPropName::CalendarHomeSet,
    WebdavPropName::CalendarUserAddressSet,
    WebdavPropName::SupportedCalendarComponentSet,
    WebdavPropName::SupportedReportSet,
    WebdavPropName::CalendarColor,
    WebdavPropName::Getctag,
    WebdavPropName::SyncToken,
    WebdavPropName::GetEtag,
    WebdavPropName::GetContentType,
];

const fn of_dav(local: &'static str) -> WebdavProperty {
    WebdavProperty { ns: DAV, local }
}

#[derive(Clone, Copy)]
pub enum Shown<'a> {
    Root,
    Person,
    Home,
    Calendar(&'a Calendar),
    Entry(&'a Project, &'a Entry),
}

pub fn answer_about(shown: &Shown<'_>, user: UserId, wanted: &Asked) -> WebdavResponseBody {
    let mut response = WebdavResponseBody {
        href: shown.place(user).to_string(),
        ..WebdavResponseBody::default()
    };
    let names: Vec<&WebdavPropName> = match wanted {
        Asked::ByName(names) => names.iter().collect(),
        Asked::NamesOnly => ALL.iter().collect(),
        Asked::Everything(more) => {
            let more = more.iter().filter(|name| !ALL.contains(name));
            ALL.iter().chain(more).collect()
        }
    };
    for name in names {
        let (status, content) = match (shown.property(user, name), wanted) {
            (Some(_), Asked::NamesOnly) => (StatusCode::OK, WebdavPropContent::Empty),
            (Some(content), _) => (StatusCode::OK, content),
            (None, Asked::ByName(_)) => (StatusCode::NOT_FOUND, WebdavPropContent::Empty),
            (None, _) => continue,
        };
        let name = name.clone();
        response.push(status.as_u16(), WebdavPropBody { name, content });
    }
    response
}

impl Shown<'_> {
    fn place(&self, user: UserId) -> Place {
        match self {
            Self::Root => Place::Root,
            Self::Person => Place::Person(user),
            Self::Home => Place::Home,
            Self::Calendar(calendar) => Place::Calendar(calendar.project.id),
            Self::Entry(_, entry) => entry.place.clone(),
        }
    }

    fn can_be_changed_by(&self, user: UserId) -> bool {
        match self {
            Self::Root | Self::Person | Self::Home => false,
            Self::Calendar(calendar) => calendar.project.lets_change_tasks(user),
            Self::Entry(project, entry) => project.lets_change_tasks(user) && !entry.repeats,
        }
    }

    fn property(&self, user: UserId, name: &WebdavPropName) -> Option<WebdavPropContent> {
        let person = || WebdavPropContent::Href(Place::Person(user).to_string());
        match name {
            WebdavPropName::CurrentUserPrincipal | WebdavPropName::Owner => return Some(person()),
            WebdavPropName::CurrentUserPrivilegeSet => {
                let mut rights = vec![READ, READ_OWN_RIGHTS];
                if self.can_be_changed_by(user) {
                    rights.push(WRITE_CONTENT);
                    if matches!(self, Self::Calendar(_)) {
                        rights.push(BIND);
                    }
                }
                return Some(WebdavPropContent::Privileges(rights));
            }
            _ => {}
        }
        match self {
            Self::Root | Self::Home => match name {
                WebdavPropName::ResourceType => {
                    Some(WebdavPropContent::ResourceType(vec![COLLECTION]))
                }
                WebdavPropName::DisplayName => Some(WebdavPropContent::Text("Sysler".to_owned())),
                _ => None,
            },
            Self::Person => match name {
                WebdavPropName::ResourceType => {
                    Some(WebdavPropContent::ResourceType(vec![COLLECTION, PRINCIPAL]))
                }
                WebdavPropName::DisplayName => Some(WebdavPropContent::Text("Sysler".to_owned())),
                WebdavPropName::PrincipalUrl | WebdavPropName::CalendarUserAddressSet => {
                    Some(person())
                }
                WebdavPropName::CalendarHomeSet => {
                    Some(WebdavPropContent::Href(Place::Home.to_string()))
                }
                _ => None,
            },
            Self::Calendar(calendar) => calendar.property(name),
            Self::Entry(_, entry) => entry.property(name),
        }
    }
}

impl Calendar {
    fn property(&self, name: &WebdavPropName) -> Option<WebdavPropContent> {
        Some(match name {
            WebdavPropName::ResourceType => {
                WebdavPropContent::ResourceType(vec![COLLECTION, CALENDAR])
            }
            WebdavPropName::DisplayName => {
                WebdavPropContent::Text(without_characters_xml_forbids(self.project.name.as_str()))
            }
            WebdavPropName::CalendarColor => WebdavPropContent::Text(colour_of(self.project.id)),
            WebdavPropName::SupportedCalendarComponentSet => {
                WebdavPropContent::Components(vec![WHAT_A_CALENDAR_HOLDS.to_owned()])
            }
            WebdavPropName::SupportedCalendarData => {
                WebdavPropContent::CalendarDataTypes(vec![WebdavDataType {
                    content_type: "text/calendar".to_owned(),
                    version: "2.0".to_owned(),
                }])
            }
            WebdavPropName::SupportedReportSet => {
                WebdavPropContent::Reports(vec![CALENDAR_QUERY, CALENDAR_MULTIGET, SYNC_COLLECTION])
            }
            WebdavPropName::Getctag | WebdavPropName::SyncToken => {
                WebdavPropContent::Text(self.sync_token())
            }
            _ => return None,
        })
    }
}

impl Entry {
    fn property(&self, name: &WebdavPropName) -> Option<WebdavPropContent> {
        Some(match name {
            WebdavPropName::ResourceType => WebdavPropContent::Empty,
            WebdavPropName::GetEtag => WebdavPropContent::Text(self.version.clone()),
            WebdavPropName::GetContentType => {
                WebdavPropContent::Text("text/calendar; charset=utf-8; component=vevent".to_owned())
            }
            WebdavPropName::CalendarData => WebdavPropContent::Text(self.file.clone()),
            _ => return None,
        })
    }
}
