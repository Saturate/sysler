mod colour;
mod entry;
mod limits;
mod overdue;
mod place;
mod properties;
mod reports;
mod saving;

use axum::{
    Router,
    body::to_bytes,
    extract::{Request, State},
    http::{
        HeaderMap, HeaderName, Method, StatusCode,
        header::{ALLOW, CONTENT_TYPE, ETAG, LOCATION, RETRY_AFTER, WWW_AUTHENTICATE},
    },
    response::{IntoResponse, Response},
    routing::any,
};
use domain::{Project, ProjectId, Refusal, Task, UserId};
use io_webdav::server::{
    body::WebdavBodyParseError,
    header::{WebdavDepth, parse_depth},
    multistatus::{WebdavMultistatusBody, WebdavPropBody, WebdavPropContent, WebdavResponseBody},
    precondition::WebdavPrecondition,
    propfind::parse_propfind,
    proppatch::{WebdavPropUpdate, parse_proppatch},
};

use jiff::Timestamp;

use self::{
    entry::{Entry, is_in_the_calendar},
    limits::{Asked, LARGEST_BODY, ModestBody},
    overdue::Overdue,
    place::Place,
    properties::{Shown, answer_about},
};
use crate::{
    app_passwords::{AppPasswords, NotOpened},
    basic_sign_in::typed_in,
    store::{EarliestDue, Names, Store, StoreError},
};

const WELL_KNOWN: &str = "/.well-known/caldav";
const WHAT_IT_SPEAKS: &str = "1, 3, calendar-access";
const METHODS: &str = "OPTIONS, GET, HEAD, PUT, PROPFIND, PROPPATCH, REPORT";
const XML: &str = "application/xml; charset=utf-8";
const DAV: HeaderName = HeaderName::from_static("dav");
const DEPTH: HeaderName = HeaderName::from_static("depth");

#[derive(Clone)]
struct Dav {
    app_passwords: AppPasswords,
    store: Store,
}

#[derive(Clone, Copy)]
struct Viewer {
    user: UserId,
    overdue: Overdue,
}

struct Calendar {
    project: Project,
    sequence: i64,
    overdue: Overdue,
}

struct WithEntries {
    calendar: Calendar,
    entries: Vec<Entry>,
}

#[derive(Debug)]
pub enum DavError {
    SignInNeeded,
    Wait(u64),
    NotFound,
    ReadOnly,
    ChangedSince,
    NotAllowedHere,
    Unmet(WebdavPrecondition),
    Unreadable(String),
    TooLarge,
    Busy,
    Internal,
}

pub fn routes(app_passwords: AppPasswords, store: Store) -> Router {
    Router::new()
        .route(WELL_KNOWN, any(show_the_way))
        .route("/dav", any(answer))
        .route("/dav/", any(answer))
        .route("/dav/{*rest}", any(answer))
        .with_state(Dav {
            app_passwords,
            store,
        })
}

async fn show_the_way() -> impl IntoResponse {
    let home = Place::Root.to_string();
    (StatusCode::MOVED_PERMANENTLY, [(LOCATION, home)])
}

async fn answer(State(dav): State<Dav>, request: Request) -> Response {
    dav.reply(request)
        .await
        .unwrap_or_else(IntoResponse::into_response)
}

impl Dav {
    async fn reply(&self, request: Request) -> Result<Response, DavError> {
        let (parts, body) = request.into_parts();
        if parts.method == Method::OPTIONS {
            return Ok([(DAV, WHAT_IT_SPEAKS), (ALLOW, METHODS)].into_response());
        }
        let typed = typed_in(&parts.headers).ok_or(DavError::SignInNeeded)?;
        let user = self.app_passwords.open(&typed).await?;
        let overdue = if self.store.overdue_keeps_its_date_in_apps(user).await? {
            Overdue::KeepsItsDate
        } else {
            Overdue::IsShownOnTheDayOf(Timestamp::now())
        };
        let viewer = Viewer { user, overdue };
        let place = Place::at(parts.uri.path()).ok_or(DavError::NotFound)?;
        let body = to_bytes(body, LARGEST_BODY)
            .await
            .map_err(|_| DavError::TooLarge)?;
        if parts.method == Method::PUT {
            return self.save(viewer, &place, &parts.headers, &body).await;
        }
        let body = ModestBody::new(&body)?;
        self.check_may_see(viewer, &place).await?;
        match parts.method.as_str() {
            "GET" | "HEAD" => self.show(viewer, &place).await,
            "PROPFIND" => {
                let looks_inside = looks_inside(&parts.headers);
                self.properties(viewer, &place, looks_inside, &body).await
            }
            "PROPPATCH" => refuse_properties(&place, &body),
            "REPORT" => self.report(viewer, &place, &body).await,
            "DELETE" => Err(DavError::ReadOnly),
            _ => Err(DavError::NotAllowedHere),
        }
    }

    async fn check_may_see(&self, viewer: Viewer, place: &Place) -> Result<(), DavError> {
        match place {
            Place::Root | Place::Home => Ok(()),
            Place::Person(person) if *person == viewer.user => Ok(()),
            Place::Person(_) => Err(DavError::NotFound),
            Place::Calendar(project) => self.calendar(viewer, *project).await.map(|_| ()),
            Place::Entry(project, name) => {
                self.calendar(viewer, *project).await?;
                self.entry(viewer, *project, name).await.map(|_| ())
            }
        }
    }

    async fn show(&self, viewer: Viewer, place: &Place) -> Result<Response, DavError> {
        let Place::Entry(project, name) = place else {
            return Ok("This address is for calendar apps.\n".into_response());
        };
        let entry = self.entry(viewer, *project, name).await?;
        let headers = [
            (CONTENT_TYPE, "text/calendar; charset=utf-8".to_owned()),
            (ETAG, entry.version),
        ];
        Ok((headers, entry.file).into_response())
    }

    async fn properties(
        &self,
        viewer: Viewer,
        place: &Place,
        looks_inside: bool,
        body: &ModestBody<'_>,
    ) -> Result<Response, DavError> {
        let wanted = Asked::try_from(parse_propfind(body.bytes())?)?;
        let about = |shown: Shown<'_>| answer_about(&shown, viewer.user, &wanted);
        let responses = match place {
            Place::Root => vec![about(Shown::Root)],
            Place::Person(_) => vec![about(Shown::Person)],
            Place::Home => {
                let mut responses = vec![about(Shown::Home)];
                if looks_inside {
                    let calendars = self.calendars(viewer).await?;
                    responses.extend(calendars.iter().map(|one| about(Shown::Calendar(one))));
                }
                responses
            }
            Place::Calendar(project) if looks_inside => {
                let WithEntries { calendar, entries } = self.entries(viewer, *project).await?;
                let mut responses = vec![about(Shown::Calendar(&calendar))];
                responses.extend(
                    entries
                        .iter()
                        .map(|entry| about(Shown::Entry(&calendar.project, entry))),
                );
                responses
            }
            Place::Calendar(project) => {
                vec![about(Shown::Calendar(
                    &self.calendar(viewer, *project).await?,
                ))]
            }
            Place::Entry(project, name) => {
                let calendar = self.calendar(viewer, *project).await?;
                let entry = self.entry(viewer, *project, name).await?;
                vec![about(Shown::Entry(&calendar.project, &entry))]
            }
        };
        Ok(multistatus(responses, None))
    }

    async fn calendars(&self, viewer: Viewer) -> Result<Vec<Calendar>, DavError> {
        let (state, sequences) = self.store.projects_of(viewer.user).await?;
        let left_out = self.store.left_out_of_apps(viewer.user).await?;
        let projects = state.viewed_by(viewer.user).projects();
        let projects: Vec<_> = projects
            .filter(|project| !project.archived && !left_out.contains(&project.id))
            .collect();
        let ids = projects.iter().map(|project| project.id).collect();
        let dues = self.store.earliest_dues_in(&ids).await?;
        Ok(projects
            .into_iter()
            .map(|project| Calendar {
                sequence: sequences.get(&project.id).copied().unwrap_or_default(),
                overdue: viewer
                    .overdue
                    .since_the_last_move(dues.get(&project.id).into_iter().flatten()),
                project: project.clone(),
            })
            .collect())
    }

    async fn calendar(&self, viewer: Viewer, id: ProjectId) -> Result<Calendar, DavError> {
        let calendars = self.calendars(viewer).await?;
        let mut calendars = calendars.into_iter();
        calendars
            .find(|calendar| calendar.project.id == id)
            .ok_or(DavError::NotFound)
    }

    async fn entries(&self, viewer: Viewer, id: ProjectId) -> Result<WithEntries, DavError> {
        let everything = self.store.changes_since(id, None).await?;
        let names = self.store.names_in(id).await?;
        let view = everything.state.viewed_by(viewer.user);
        let project = view.project(id).filter(|project| !project.archived);
        let dues: Vec<_> = view.tasks().filter_map(earliest_due_of).collect();
        let calendar = Calendar {
            project: project.cloned().ok_or(DavError::NotFound)?,
            sequence: everything.sequence,
            overdue: viewer.overdue.since_the_last_move(&dues),
        };
        Ok(WithEntries {
            calendar,
            entries: view
                .tasks()
                .filter_map(|task| Entry::of(task, &names, viewer.overdue))
                .collect(),
        })
    }

    async fn entry(
        &self,
        viewer: Viewer,
        project: ProjectId,
        name: &str,
    ) -> Result<Entry, DavError> {
        let names = self.store.names_in(project).await?;
        let task = self.task_called(viewer, project, &names, name).await?;
        task.and_then(|task| Entry::of(&task, &names, viewer.overdue))
            .ok_or(DavError::NotFound)
    }

    async fn task_called(
        &self,
        viewer: Viewer,
        project: ProjectId,
        names: &Names,
        name: &str,
    ) -> Result<Option<Task>, DavError> {
        let Some(id) = names.task_called(name) else {
            return Ok(None);
        };
        let state = self.store.task_with_project(id).await?;
        let task = state.viewed_by(viewer.user).task(id);
        Ok(task.filter(|task| task.project == project).cloned())
    }
}

fn earliest_due_of(task: &Task) -> Option<EarliestDue> {
    let due = task.due.as_ref().filter(|_| is_in_the_calendar(task))?;
    Some(EarliestDue {
        zone: due.zone.clone(),
        date: due.date,
    })
}

fn looks_inside(headers: &HeaderMap) -> bool {
    let depth = headers.get(DEPTH).and_then(|depth| depth.to_str().ok());
    depth.and_then(parse_depth) != Some(WebdavDepth::Zero)
}

fn refuse_properties(place: &Place, body: &ModestBody<'_>) -> Result<Response, DavError> {
    let mut response = WebdavResponseBody {
        href: place.to_string(),
        ..WebdavResponseBody::default()
    };
    for update in parse_proppatch(body.bytes())? {
        let name = match update {
            WebdavPropUpdate::Set(property) => property.name,
            WebdavPropUpdate::Remove(name) => name,
        };
        let content = WebdavPropContent::Empty;
        response.push(
            StatusCode::FORBIDDEN.as_u16(),
            WebdavPropBody { name, content },
        );
    }
    Ok(multistatus(vec![response], None))
}

fn multistatus(responses: Vec<WebdavResponseBody>, sync_token: Option<String>) -> Response {
    let body = WebdavMultistatusBody {
        responses,
        description: None,
        sync_token,
    };
    let headers = [(CONTENT_TYPE, XML), (DAV, WHAT_IT_SPEAKS)];
    (StatusCode::MULTI_STATUS, headers, body.to_xml()).into_response()
}

impl From<NotOpened> for DavError {
    fn from(error: NotOpened) -> Self {
        match error {
            NotOpened::Wrong => Self::SignInNeeded,
            NotOpened::Wait(time) => Self::Wait(time.as_secs() + 1),
            NotOpened::Database(error) => StoreError::Database(error).into(),
        }
    }
}

impl From<StoreError> for DavError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Refused(Refusal::IdTaken | Refusal::ChangedSince) => Self::ChangedSince,
            StoreError::Refused(Refusal::NotFound) => Self::NotFound,
            StoreError::Refused(_) => Self::ReadOnly,
            StoreError::Busy => Self::Busy,
            StoreError::Database(error) => {
                tracing::error!(%error, "database error");
                Self::Internal
            }
        }
    }
}

impl From<WebdavBodyParseError> for DavError {
    fn from(error: WebdavBodyParseError) -> Self {
        Self::Unreadable(error.to_string())
    }
}

impl IntoResponse for DavError {
    fn into_response(self) -> Response {
        match self {
            Self::SignInNeeded => (
                StatusCode::UNAUTHORIZED,
                [(WWW_AUTHENTICATE, r#"Basic realm="Sysler", charset="UTF-8""#)],
                "use an app password from Sysler's settings\n",
            )
                .into_response(),
            Self::Wait(seconds) => (
                StatusCode::TOO_MANY_REQUESTS,
                [(RETRY_AFTER, seconds.to_string())],
                "too many wrong passwords\n",
            )
                .into_response(),
            Self::NotFound => StatusCode::NOT_FOUND.into_response(),
            Self::ReadOnly => (StatusCode::FORBIDDEN, "read-only\n").into_response(),
            Self::ChangedSince => StatusCode::PRECONDITION_FAILED.into_response(),
            Self::NotAllowedHere => {
                (StatusCode::METHOD_NOT_ALLOWED, [(ALLOW, METHODS)]).into_response()
            }
            Self::Unmet(condition) => (
                StatusCode::FORBIDDEN,
                [(CONTENT_TYPE, XML)],
                condition.error_body(),
            )
                .into_response(),
            Self::Unreadable(why) => (StatusCode::BAD_REQUEST, why).into_response(),
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE.into_response(),
            Self::Busy => StatusCode::SERVICE_UNAVAILABLE.into_response(),
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }
}
