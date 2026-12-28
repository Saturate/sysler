use std::{collections::BTreeMap, time::Duration};

use domain::{Due, Notice, NoticeKind, Reminded, Task, TaskId, Title, UserId};
use jiff::{SignedDuration, Timestamp};
use sqlx::PgPool;
use tokio::time::{MissedTickBehavior, interval};

use crate::{
    ntfy::{Message, Ntfy},
    store::{Reminding, Store, StoreError},
};

const FIRST_PAUSE: SignedDuration = SignedDuration::from_secs(30);
const LONGEST_PAUSE: SignedDuration = SignedDuration::from_mins(15);

pub struct Reminders {
    store: Store,
    ntfy: Ntfy,
    paused: BTreeMap<UserId, Pause>,
}

#[derive(Clone, Copy)]
struct Pause {
    since: Timestamp,
    length: SignedDuration,
}

struct ToSend {
    task: TaskId,
    title: Title,
    due: Due,
    project: Title,
    notice: Notice,
    user: UserId,
    topic: String,
}

impl Reminders {
    pub fn new(pool: PgPool, ntfy: Ntfy) -> Self {
        Self {
            store: Store::new(pool),
            ntfy,
            paused: BTreeMap::new(),
        }
    }

    pub async fn run(mut self, every: Duration) {
        let mut ticks = interval(every);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            ticks.tick().await;
            if let Err(error) = self.send_due(Timestamp::now()).await {
                tracing::error!(%error, "cannot look for reminders");
            }
        }
    }

    pub async fn send_due(&mut self, now: Timestamp) -> Result<(), StoreError> {
        for found in self.store.reminding(None).await?.to_send(now) {
            if self.is_paused(found.user, now) {
                continue;
            }
            let still_there = self.store.reminding(Some(found.task)).await?.to_send(now);
            let Some(reminder) = still_there
                .into_iter()
                .find(|current| current.user == found.user)
            else {
                continue;
            };
            self.send(reminder, now).await?;
        }
        Ok(())
    }

    async fn send(&mut self, reminder: ToSend, now: Timestamp) -> Result<(), StoreError> {
        let last = Reminded {
            about: reminder.notice.about,
            at: now,
        };
        let sent = self
            .store
            .prepare_sent(reminder.task, reminder.user, last)
            .await?;
        match self.ntfy.send(&reminder.message()).await {
            Ok(()) => {
                self.paused.remove(&reminder.user);
                sent.save().await
            }
            Err(error) => {
                tracing::warn!(%error, "cannot send a reminder, trying again later");
                self.pause(reminder.user, now);
                Ok(())
            }
        }
    }

    fn is_paused(&self, user: UserId, now: Timestamp) -> bool {
        self.paused
            .get(&user)
            .is_some_and(|pause| now.duration_since(pause.since) < pause.length)
    }

    fn pause(&mut self, user: UserId, now: Timestamp) {
        let length = self
            .paused
            .get(&user)
            .map_or(FIRST_PAUSE, |pause| (pause.length * 2).min(LONGEST_PAUSE));
        self.paused.insert(user, Pause { since: now, length });
    }
}

impl Reminding {
    fn to_send(&self, now: Timestamp) -> Vec<ToSend> {
        self.tasks
            .iter()
            .flat_map(|task| self.to_send_about(task, now))
            .collect()
    }

    fn to_send_about(&self, task: &Task, now: Timestamp) -> Vec<ToSend> {
        let (Some(project), Some(due)) = (self.projects.get(&task.project), &task.due) else {
            return Vec::new();
        };
        project
            .people_to_remind(task)
            .into_iter()
            .filter_map(|user| {
                let last = self.sent.get(&(task.id, user)).copied();
                Some(ToSend {
                    task: task.id,
                    title: task.title.clone(),
                    due: due.clone(),
                    project: project.name.clone(),
                    notice: task.notice(&project.reminders, last, now)?,
                    user,
                    topic: self.topics.get(&user)?.clone(),
                })
            })
            .collect()
    }
}

impl ToSend {
    fn message(&self) -> Message<'_> {
        let title = self.title.as_str();
        let project = self.project.as_str();
        let date = self.due.date.strftime("%a %-d %b");
        let due = match self.due.time {
            Some(time) => format!("Due {date} at {}", time.strftime("%H:%M")),
            None => format!("Due {date}"),
        };
        Message {
            topic: &self.topic,
            title: match self.notice.kind {
                NoticeKind::OnTime => title.to_owned(),
                NoticeKind::Late => format!("Late: {title}"),
                NoticeKind::Nag => format!("Still open: {title}"),
            },
            message: format!("{due}\n{project}"),
        }
    }
}
