use std::collections::{BTreeSet, HashMap};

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
    Dav, DavError, Viewer,
    entry::{Entry, can_be_shown, without_characters_xml_forbids},
    overdue::Overdue,
    place::Place,
};
use crate::{
    events::{NotATask, SentEvent},
    store::{Name, NewName, is_an_own_name},
};

const LONGEST_UID: usize = 255;
const ZONE_WHEN_NOTHING_TELLS: &str = "UTC";

enum UseOfUid {
    Shown(Place),
    Before(Vec<TaskId>),
}

struct WhatAppExpects {
    version: Option<WebdavEtagMatch>,
    not_there: Option<WebdavEtagMatch>,
}

impl Dav {
    pub(super) async fn save(
        &self,
        viewer: Viewer,
        place: &Place,
        headers: &HeaderMap,
        file: &[u8],
    ) -> Result<Response, DavError> {
        let Place::Entry(project, name) = place else {
            self.check_may_see(viewer, place).await?;
            return Err(DavError::NotAllowedHere);
        };
        let calendar = self.calendar(viewer, *project).await?;
        if !calendar.project.lets_change_tasks(viewer.user) {
            return Err(DavError::ReadOnly);
        }
        let expects = WhatAppExpects::from_headers(headers)?;
        let names = self.store.names_in(*project).await?;
        let task = self.task_called(viewer, *project, &names, name).await?;
        let shown = task.and_then(|task| Some((Entry::of(&task, &names, viewer.overdue)?, task)));
        match &shown {
            Some((entry, _)) => expects.check_against(entry)?,
            None if expects.version.is_some() => return Err(DavError::ChangedSince),
            None => {}
        }
        if shown.as_ref().is_some_and(|(entry, _)| entry.repeats) {
            return Err(DavError::ReadOnly);
        }
        let file = str::from_utf8(file).map_err(|_| NotATask::Unreadable)?;
        let sent = SentEvent::read(file)?;
        match shown {
            Some((entry, task)) => self.change(viewer, &entry, &task, &sent).await,
            None => {
                let was_called_this = names.task_called(name);
                self.add(viewer, *project, name, was_called_this, &sent)
                    .await
            }
        }
    }

    async fn change(
        &self,
        viewer: Viewer,
        entry: &Entry,
        task: &Task,
        sent: &SentEvent,
    ) -> Result<Response, DavError> {
        if sent.uid != entry.uid {
            return Err(NotATask::NotOneEvent.into());
        }
        let submissions = submitted_by(viewer.user, actions_for(sent, task, viewer.overdue)?);
        if !submissions.is_empty() {
            self.store.change_if_still(task, &submissions).await?;
        }
        Ok(StatusCode::NO_CONTENT.into_response())
    }

    async fn add(
        &self,
        viewer: Viewer,
        project: ProjectId,
        file: &str,
        was_called_this: Option<TaskId>,
        sent: &SentEvent,
    ) -> Result<Response, DavError> {
        if !can_be_kept(&sent.uid) || is_an_own_name(file) || is_an_own_name(&sent.uid) {
            return Err(NotATask::Unreadable.into());
        }
        let mut taken_from: Vec<TaskId> = was_called_this.into_iter().collect();
        match self.use_of_uid(viewer, &sent.uid).await? {
            UseOfUid::Shown(place) => {
                let conflict = WebdavPrecondition::CalendarNoUidConflict(place.to_string());
                return Err(DavError::Unmet(conflict));
            }
            UseOfUid::Before(tasks) => taken_from.extend(tasks),
        }
        let title = sent.title()?;
        let zone = match sent.zone() {
            Some(zone) => zone,
            None => self.usual_zone(viewer, project).await?,
        };
        let due = showable(sent.due_in(&zone)?)?;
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
        let name = Name {
            file: file.to_owned(),
            uid: sent.uid.clone(),
        };
        let new_name = NewName {
            project,
            task,
            name: &name,
            taken_from: &taken_from,
        };
        let submissions = submitted_by(viewer.user, actions);
        self.store.add_named(&new_name, &submissions).await?;
        Ok(StatusCode::CREATED.into_response())
    }

    async fn use_of_uid(&self, viewer: Viewer, uid: &str) -> Result<UseOfUid, DavError> {
        let calendars = self.calendars(viewer).await?;
        let shown: BTreeSet<ProjectId> = calendars.iter().map(|one| one.project.id).collect();
        let given = self.store.tasks_given_uid(uid, &shown).await?;
        for id in &given {
            let state = self.store.task_with_project(*id).await?;
            let task = state.viewed_by(viewer.user).task(*id);
            let Some(task) = task.filter(|task| shown.contains(&task.project)) else {
                continue;
            };
            let names = self.store.names_in(task.project).await?;
            if let Some(entry) = Entry::of(task, &names, viewer.overdue)
                && entry.uid == uid
            {
                return Ok(UseOfUid::Shown(entry.place));
            }
        }
        Ok(UseOfUid::Before(given))
    }

    async fn usual_zone(&self, viewer: Viewer, project: ProjectId) -> Result<Zone, DavError> {
        let state = self.store.everything_for(viewer.user).await?;
        let dated = || {
            let tasks = state.viewed_by(viewer.user).tasks();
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

fn can_be_kept(uid: &str) -> bool {
    !uid.trim().is_empty()
        && uid.len() <= LONGEST_UID
        && !uid.contains(char::is_control)
        && without_characters_xml_forbids(uid) == uid
}

fn showable(due: Due) -> Result<Due, NotATask> {
    can_be_shown(&due)
        .then_some(due)
        .ok_or(NotATask::Unreadable)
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

fn actions_for(sent: &SentEvent, task: &Task, overdue: Overdue) -> Result<Vec<Action>, NotATask> {
    let shown_title = without_characters_xml_forbids(task.title.as_str());
    let title = sent.title_unless(&shown_title)?.map(|to| Action::SetTitle {
        task: task.id,
        title: Edit {
            seen: task.title.clone(),
            to,
        },
    });
    let current = task.due.as_ref().ok_or(NotATask::Unreadable)?;
    let moved_to = sent
        .due_unless(&overdue.shown(current))?
        .map(showable)
        .transpose()?
        .filter(|to| !overdue.has_shown(current, to));
    let due = moved_to.map(|to| Action::SetDue {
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
