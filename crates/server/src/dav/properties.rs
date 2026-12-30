use axum::http::StatusCode;
use domain::UserId;
use io_webdav::{
    rfc4791::calendar::{CALENDAR, CALENDAR_MULTIGET, CALENDAR_QUERY},
    rfc4918::{DAV, WebdavProperty},
    server::{
        body::WebdavPropSelection,
        multistatus::{WebdavDataType, WebdavPropBody, WebdavPropContent, WebdavResponseBody},
        name::WebdavPropName,
    },
};

use super::{
    Calendar,
    entry::{Entry, without_characters_xml_forbids},
    place::Place,
};

const COLLECTION: WebdavProperty = of_dav("collection");
const PRINCIPAL: WebdavProperty = of_dav("principal");
const READ: WebdavProperty = of_dav("read");
const READ_OWN_RIGHTS: WebdavProperty = of_dav("read-current-user-privilege-set");
const SYNC_COLLECTION: WebdavProperty = of_dav("sync-collection");
const WHAT_A_CALENDAR_HOLDS: &str = "VEVENT";

const ALL: [WebdavPropName; 14] = [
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
    Entry(&'a Entry),
}

pub fn answer_about(
    shown: &Shown<'_>,
    user: UserId,
    wanted: &WebdavPropSelection,
) -> WebdavResponseBody {
    let mut response = WebdavResponseBody {
        href: shown.place(user).to_string(),
        ..WebdavResponseBody::default()
    };
    let (names, is_asked_by_name): (Vec<_>, bool) = match wanted {
        WebdavPropSelection::Prop(names) => (names.clone(), true),
        WebdavPropSelection::PropName => (ALL.to_vec(), false),
        WebdavPropSelection::AllProp(more) => {
            (ALL.into_iter().chain(more.iter().cloned()).collect(), false)
        }
    };
    for name in names {
        let (status, content) = match shown.property(user, &name) {
            Some(_) if *wanted == WebdavPropSelection::PropName => {
                (StatusCode::OK, WebdavPropContent::Empty)
            }
            Some(content) => (StatusCode::OK, content),
            None if is_asked_by_name => (StatusCode::NOT_FOUND, WebdavPropContent::Empty),
            None => continue,
        };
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
            Self::Entry(entry) => entry.place,
        }
    }

    fn property(&self, user: UserId, name: &WebdavPropName) -> Option<WebdavPropContent> {
        let person = || WebdavPropContent::Href(Place::Person(user).to_string());
        match name {
            WebdavPropName::CurrentUserPrincipal | WebdavPropName::Owner => return Some(person()),
            WebdavPropName::CurrentUserPrivilegeSet => {
                let rights = vec![READ, READ_OWN_RIGHTS];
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
            Self::Entry(entry) => entry.property(name),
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
