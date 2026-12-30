use std::collections::{BTreeSet, HashMap, HashSet};

use axum::{http::StatusCode, response::Response};
use domain::ProjectId;
use io_webdav::server::{
    multistatus::WebdavResponseBody,
    precondition::WebdavPrecondition,
    report::{
        CaldavCalendarQueryParams, CaldavCompCond, CaldavCompFilter, CaldavTimeRange,
        WebdavMultigetParams, WebdavReportParams, WebdavSyncCollectionParams, parse_report,
    },
};
use jiff::{Timestamp, civil::DateTime, tz::TimeZone};

use super::{
    Calendar, Dav, DavError, Viewer, WithEntries,
    entry::{Entry, Period},
    limits::{Asked, ModestBody},
    multistatus,
    overdue::Overdue,
    place::Place,
    properties::{Shown, answer_about},
};

const TOKEN_FOR_THIS_WAY_OF_WRITING: &str = "urn:sysler:2:";

impl Dav {
    pub(super) async fn report(
        &self,
        viewer: Viewer,
        place: &Place,
        body: &ModestBody<'_>,
    ) -> Result<Response, DavError> {
        let report = parse_report(body.bytes())?;
        let Place::Calendar(project) = *place else {
            return Err(DavError::Unmet(WebdavPrecondition::SupportedReport));
        };
        match report {
            WebdavReportParams::CalendarMultiget(wanted) => {
                self.several(viewer, project, wanted).await
            }
            WebdavReportParams::CalendarQuery(query) => self.query(viewer, project, query).await,
            WebdavReportParams::SyncCollection(sync) => self.changes(viewer, project, sync).await,
            _ => Err(DavError::Unmet(WebdavPrecondition::SupportedReport)),
        }
    }

    async fn several(
        &self,
        viewer: Viewer,
        project: ProjectId,
        wanted: WebdavMultigetParams,
    ) -> Result<Response, DavError> {
        let asked = Asked::try_from(wanted.props)?;
        let WithEntries { calendar, entries } = self.entries(viewer, project).await?;
        let entries: HashMap<Place, &Entry> = entries
            .iter()
            .map(|entry| (entry.place.clone(), entry))
            .collect();
        let mut answered = HashSet::new();
        let responses = wanted.hrefs.into_iter().filter_map(|href| {
            let entry = Place::meant_by(&href).and_then(|place| entries.get(&place));
            let address = entry.map_or(href, |entry| entry.place.to_string());
            answered.insert(address.clone()).then(|| match entry {
                Some(entry) => {
                    answer_about(&Shown::Entry(&calendar.project, entry), viewer.user, &asked)
                }
                None => gone(address),
            })
        });
        Ok(multistatus(responses.collect(), None))
    }

    async fn query(
        &self,
        viewer: Viewer,
        project: ProjectId,
        query: CaldavCalendarQueryParams,
    ) -> Result<Response, DavError> {
        let wanted = Wanted::from_filter(&query.filter)?;
        let asked = Asked::try_from(query.props)?;
        let WithEntries { calendar, entries } = self.entries(viewer, project).await?;
        let responses = entries
            .iter()
            .filter(|entry| wanted.has(entry))
            .map(|entry| {
                answer_about(&Shown::Entry(&calendar.project, entry), viewer.user, &asked)
            });
        Ok(multistatus(responses.collect(), None))
    }

    async fn changes(
        &self,
        viewer: Viewer,
        project: ProjectId,
        sync: WebdavSyncCollectionParams,
    ) -> Result<Response, DavError> {
        let start_over = || DavError::Unmet(WebdavPrecondition::ValidSyncToken);
        let asked = Asked::try_from(sync.props)?;
        let (responses, sync_token) = match &sync.sync_token {
            None => {
                let WithEntries { calendar, entries } = self.entries(viewer, project).await?;
                let responses = entries.iter().map(|entry| {
                    answer_about(&Shown::Entry(&calendar.project, entry), viewer.user, &asked)
                });
                (responses.collect::<Vec<_>>(), calendar.sync_token())
            }
            Some(token) => {
                let (then, after) = read_token(token, project).ok_or_else(start_over)?;
                let changes = self.store.changes_since(project, Some(after)).await?;
                if changes.is_snapshot {
                    return Err(start_over());
                }
                let view = changes.state.viewed_by(viewer.user);
                let shown = view.project(project).ok_or(DavError::NotFound)?;
                let ids = BTreeSet::from([project]);
                let dues = self.store.earliest_dues_in(&ids).await?;
                let calendar = Calendar {
                    project: shown.clone(),
                    sequence: changes.sequence,
                    overdue: viewer
                        .overdue
                        .since_the_last_move(dues.get(&project).into_iter().flatten()),
                };
                let names = self.store.names_in(project).await?;
                let changed = changes.changed.iter().map(|task| {
                    let entry = view
                        .task(*task)
                        .and_then(|task| Entry::of(task, &names, viewer.overdue));
                    match entry {
                        Some(entry) => {
                            answer_about(&Shown::Entry(shown, &entry), viewer.user, &asked)
                        }
                        None => gone(Place::Entry(project, names.of(*task).file).to_string()),
                    }
                });
                let mut responses: Vec<_> = changed.collect();
                if then != calendar.overdue {
                    let everything = self.store.project_with_tasks(project).await?;
                    let moved = everything.viewed_by(viewer.user).tasks().filter(|task| {
                        !changes.changed.contains(&task.id)
                            && task
                                .due
                                .as_ref()
                                .is_some_and(|due| then.shown(due) != viewer.overdue.shown(due))
                    });
                    let moved = moved.filter_map(|task| Entry::of(task, &names, viewer.overdue));
                    responses.extend(moved.map(|entry| {
                        answer_about(&Shown::Entry(shown, &entry), viewer.user, &asked)
                    }));
                }
                (responses, calendar.sync_token())
            }
        };
        let is_too_much = sync
            .limit
            .and_then(|limit| usize::try_from(limit.get()).ok())
            .is_some_and(|limit| responses.len() > limit);
        if is_too_much {
            let limit = WebdavPrecondition::NumberOfMatchesWithinLimits;
            return Err(DavError::Unmet(limit));
        }
        Ok(multistatus(responses, Some(sync_token)))
    }
}

impl Calendar {
    pub(super) fn sync_token(&self) -> String {
        let (project, sequence) = (self.project.id.as_uuid(), self.sequence);
        let overdue = self.overdue.written();
        format!("{TOKEN_FOR_THIS_WAY_OF_WRITING}{project}:{overdue}:{sequence}")
    }
}

fn read_token(token: &str, project: ProjectId) -> Option<(Overdue, i64)> {
    let rest = token.strip_prefix(TOKEN_FOR_THIS_WAY_OF_WRITING)?;
    let (overdue, sequence) = rest
        .strip_prefix(&project.as_uuid().to_string())?
        .strip_prefix(':')?
        .split_once(':')?;
    Some((Overdue::read(overdue)?, sequence.parse().ok()?))
}

fn gone(href: String) -> WebdavResponseBody {
    WebdavResponseBody {
        href,
        status: Some(StatusCode::NOT_FOUND.as_u16()),
        ..WebdavResponseBody::default()
    }
}

enum Wanted {
    Nothing,
    Within {
        after: Option<Timestamp>,
        before: Option<Timestamp>,
    },
}

impl Wanted {
    const EVERYTHING: Self = Self::Within {
        after: None,
        before: None,
    };

    fn from_filter(filter: &CaldavCompFilter) -> Result<Self, DavError> {
        let not_supported = || DavError::Unmet(WebdavPrecondition::CalendarSupportedFilter);
        let CaldavCompCond::Match {
            time_range,
            props,
            comps,
        } = &filter.cond
        else {
            return Ok(Self::Nothing);
        };
        if !props.is_empty() {
            return Err(not_supported());
        }
        match (filter.name.to_ascii_uppercase().as_str(), comps.as_slice()) {
            ("VCALENDAR", []) => Ok(Self::EVERYTHING),
            ("VCALENDAR", [inner]) => Self::from_filter(inner),
            ("VEVENT", []) => match time_range {
                Some(range) => Self::from_range(range),
                None => Ok(Self::EVERYTHING),
            },
            ("VCALENDAR" | "VEVENT", _) => Err(not_supported()),
            _ => Ok(Self::Nothing),
        }
    }

    fn from_range(range: &CaldavTimeRange) -> Result<Self, DavError> {
        let read = |moment: &Option<String>| moment.as_deref().map(moment_in).transpose();
        Ok(Self::Within {
            after: read(&range.start)?,
            before: read(&range.end)?,
        })
    }

    fn has(&self, entry: &Entry) -> bool {
        let Period { starts, ends } = entry.period;
        match self {
            Self::Nothing => false,
            Self::Within { after, before } => {
                after.is_none_or(|after| ends > after)
                    && before.is_none_or(|before| starts < before)
            }
        }
    }
}

fn moment_in(text: &str) -> Result<Timestamp, DavError> {
    DateTime::strptime("%Y%m%dT%H%M%SZ", text)
        .and_then(|moment| TimeZone::UTC.to_timestamp(moment))
        .map_err(|_| DavError::Unmet(WebdavPrecondition::CalendarValidFilter))
}
