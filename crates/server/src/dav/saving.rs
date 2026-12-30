use std::collections::HashMap;

use axum::{
    http::{
        HeaderMap, HeaderName, StatusCode,
        header::{IF_MATCH, IF_NONE_MATCH},
    },
    response::{IntoResponse, Response},
};
use domain::{Action, AppliesTo, Due, Edit, ProjectId, Submission, Task, TaskId, UserId, Zone};
use io_webdav::server::{
    header::{WebdavEtagMatch, parse_etag_match},
    precondition::WebdavPrecondition,
};
use jiff::Timestamp;
use uuid::Uuid;

use super::{
    Dav, DavError,
    entry::{Entry, without_characters_xml_forbids},
    place::{EntryName, Place, id},
};
use crate::{
    events::{NotATask, SentEvent},
    store::GivenName,
};

const LONGEST_UID: usize = 255;
const ZONE_WHEN_NOTHING_TELLS: &str = "UTC";

struct WhatAppExpects {
    version: Option<WebdavEtagMatch>,
    not_there: Option<WebdavEtagMatch>,
}

impl Dav {
    pub(super) async fn save(
        &self,
        user: UserId,
        place: &Place,
        headers: &HeaderMap,
        file: &[u8],
    ) -> Result<Response, DavError> {
        let Place::Entry(project, name) = place else {
            self.check_may_see(user, place).await?;
            return Err(DavError::NotAllowedHere);
        };
        self.calendar(user, *project).await?;
        let expects = WhatAppExpects::from_headers(headers)?;
        let read = || {
            let file = str::from_utf8(file).map_err(|_| NotATask::Unreadable)?;
            SentEvent::read(file)
        };
        if let Some(task) = self.task_named(user, *project, name).await? {
            let given = self.store.names_given_in(*project).await?;
            let entry = Entry::of(&task, given.get(&task.id)).ok_or(DavError::NotFound)?;
            expects.check_against(&entry)?;
            if entry.repeats {
                return Err(DavError::ReadOnly);
            }
            let sent = read()?;
            if sent.uid != entry.uid {
                return Err(NotATask::NotOneEvent.into());
            }
            let submissions = submitted_by(user, actions_for(&sent, &task)?);
            self.store.submit_together(&submissions).await?;
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
        if expects.version.is_some() {
            return Err(DavError::ChangedSince);
        }
        self.add(user, *project, name, &read()?).await
    }

    async fn add(
        &self,
        user: UserId,
        project: ProjectId,
        name: &EntryName,
        sent: &SentEvent,
    ) -> Result<Response, DavError> {
        let is_fit_to_keep = !sent.uid.trim().is_empty()
            && sent.uid.len() <= LONGEST_UID
            && !sent.uid.contains(char::is_control);
        if !is_fit_to_keep {
            return Err(NotATask::Unreadable.into());
        }
        if let Some(place) = self.place_of_uid(user, &sent.uid).await? {
            let conflict = WebdavPrecondition::CalendarNoUidConflict(place.to_string());
            return Err(DavError::Unmet(conflict));
        }
        let title = sent.title()?;
        let zone = match sent.zone() {
            Some(zone) => zone,
            None => self.usual_zone(user, project).await?,
        };
        let due = sent.due_in(&zone).ok_or(NotATask::Unreadable)?;
        let task = TaskId::from(Uuid::new_v4());
        let actions = vec![
            Action::CreateTask {
                project,
                task,
                title,
            },
            Action::SetDue {
                task,
                due: Edit {
                    seen: None,
                    to: Some(due),
                },
                applies_to: AppliesTo::ThisOccurrence,
            },
        ];
        let given = GivenName {
            name: name.as_str().to_owned(),
            uid: sent.uid.clone(),
        };
        let submissions = submitted_by(user, actions);
        self.store
            .add_named(project, task, &given, &submissions)
            .await?;
        Ok(StatusCode::CREATED.into_response())
    }

    async fn place_of_uid(&self, user: UserId, uid: &str) -> Result<Option<Place>, DavError> {
        let (projects, _) = self.store.projects_of(user).await?;
        for used in self.store.uses_of_uid(uid).await? {
            if projects.viewed_by(user).project(used.project).is_some() {
                let name = EntryName::new(&used.name);
                return Ok(name.map(|name| Place::Entry(used.project, name)));
            }
        }
        let Some(task) = id(uid).map(TaskId::from) else {
            return Ok(None);
        };
        let state = self.store.task_with_project(task).await?;
        let known = state.viewed_by(user).task(task);
        Ok(known.map(|task| Place::Entry(task.project, EntryName::of(task.id))))
    }

    async fn usual_zone(&self, user: UserId, project: ProjectId) -> Result<Zone, DavError> {
        let state = self.store.everything_for(user).await?;
        let dated = || {
            let tasks = state.viewed_by(user).tasks();
            tasks.filter_map(|task| Some((task.project, task.due.as_ref()?)))
        };
        let here = dated().filter(|(of, _)| *of == project);
        let usual = most_used(here.map(|(_, due)| due));
        let usual = usual.or_else(|| most_used(dated().map(|(_, due)| due)));
        match usual {
            Some(zone) => Ok(zone),
            None => Zone::named(ZONE_WHEN_NOTHING_TELLS).map_err(|_| DavError::Internal),
        }
    }
}

fn most_used<'a>(dues: impl Iterator<Item = &'a Due>) -> Option<Zone> {
    let mut uses: HashMap<&str, (usize, &Zone)> = HashMap::new();
    for due in dues {
        uses.entry(due.zone.name()).or_insert((0, &due.zone)).0 += 1;
    }
    let most = uses
        .into_iter()
        .max_by_key(|(name, (count, _))| (*count, *name));
    most.map(|(_, (_, zone))| zone.clone())
}

fn submitted_by(actor: UserId, actions: Vec<Action>) -> Vec<Submission> {
    let at = Timestamp::now();
    let actions = actions.into_iter();
    actions
        .map(|action| Submission {
            id: Uuid::new_v4().into(),
            actor,
            at,
            action,
        })
        .collect()
}

impl WhatAppExpects {
    fn from_headers(headers: &HeaderMap) -> Result<Self, DavError> {
        let read = |header: HeaderName| match headers.get(&header) {
            None => Ok(None),
            Some(value) => match value.to_str().ok().and_then(parse_etag_match) {
                Some(versions) => Ok(Some(versions)),
                None => Err(DavError::Unreadable(format!("{header} is not a version"))),
            },
        };
        Ok(Self {
            version: read(IF_MATCH)?,
            not_there: read(IF_NONE_MATCH)?,
        })
    }

    fn check_against(&self, entry: &Entry) -> Result<(), DavError> {
        let is_among = |versions: &WebdavEtagMatch| match versions {
            WebdavEtagMatch::Any => true,
            WebdavEtagMatch::Tags(versions) => versions
                .iter()
                .any(|version| !version.weak && version.to_string() == entry.version),
        };
        let is_expected = self.version.as_ref().is_none_or(is_among);
        let is_unexpected = self.not_there.as_ref().is_some_and(is_among);
        if is_expected && !is_unexpected {
            Ok(())
        } else {
            Err(DavError::ChangedSince)
        }
    }
}

fn actions_for(sent: &SentEvent, task: &Task) -> Result<Vec<Action>, NotATask> {
    let shown_title = without_characters_xml_forbids(task.title.as_str());
    let title = sent.title_unless(&shown_title)?.map(|to| Action::SetTitle {
        task: task.id,
        title: Edit {
            seen: task.title.clone(),
            to,
        },
    });
    let current = task.due.as_ref().ok_or(NotATask::Unreadable)?;
    let due = sent.due_unless(current)?.map(|to| Action::SetDue {
        task: task.id,
        due: Edit {
            seen: Some(current.clone()),
            to: Some(to),
        },
        applies_to: AppliesTo::ThisOccurrence,
    });
    Ok(title.into_iter().chain(due).collect())
}

impl From<NotATask> for DavError {
    fn from(problem: NotATask) -> Self {
        Self::Unmet(match problem {
            NotATask::Unreadable => WebdavPrecondition::CalendarValidData,
            NotATask::NotOneEvent | NotATask::HoldsMore => {
                WebdavPrecondition::CalendarValidObjectResource
            }
        })
    }
}
