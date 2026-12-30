use axum::{
    http::{HeaderMap, StatusCode, header::IF_MATCH},
    response::{IntoResponse, Response},
};
use domain::{Action, AppliesTo, Edit, Submission, Task, UserId};
use io_webdav::server::{
    header::{WebdavEtagMatch, parse_etag_match},
    precondition::WebdavPrecondition,
};
use jiff::Timestamp;
use uuid::Uuid;

use super::{
    Dav, DavError,
    entry::{Entry, without_characters_xml_forbids},
    place::Place,
};
use crate::events::{NotATask, SentEvent};

impl Dav {
    pub(super) async fn save(
        &self,
        user: UserId,
        place: &Place,
        headers: &HeaderMap,
        file: &[u8],
    ) -> Result<Response, DavError> {
        let Place::Entry(project, id) = *place else {
            return Err(DavError::NotAllowedHere);
        };
        let task = self.task(user, project, id).await?;
        let entry = Entry::of(&task).ok_or(DavError::NotFound)?;
        check_app_has_seen(&entry, headers)?;
        if entry.repeats {
            return Err(DavError::ReadOnly);
        }
        let file = str::from_utf8(file).map_err(|_| NotATask::Unreadable)?;
        let sent = SentEvent::read(file)?;
        if sent.name != id.as_uuid().to_string() {
            return Err(NotATask::NotOneEvent.into());
        }
        let at = Timestamp::now();
        let submissions: Vec<_> = actions_for(&sent, &task)?
            .into_iter()
            .map(|action| Submission {
                id: Uuid::new_v4().into(),
                actor: user,
                at,
                action,
            })
            .collect();
        self.store.submit_together(&submissions).await?;
        Ok(StatusCode::NO_CONTENT.into_response())
    }
}

fn check_app_has_seen(entry: &Entry, headers: &HeaderMap) -> Result<(), DavError> {
    let Some(seen) = headers.get(IF_MATCH) else {
        return Ok(());
    };
    let seen = seen.to_str().ok().and_then(parse_etag_match);
    let has_seen_it = match seen {
        Some(WebdavEtagMatch::Any) => true,
        Some(WebdavEtagMatch::Tags(versions)) => versions
            .iter()
            .any(|version| !version.weak && version.to_string() == entry.version),
        None => {
            let why = "If-Match is not a version".to_owned();
            return Err(DavError::Unreadable(why));
        }
    };
    has_seen_it.then_some(()).ok_or(DavError::ChangedSince)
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
