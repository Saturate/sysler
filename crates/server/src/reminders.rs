use std::{collections::BTreeMap, fmt, time::Duration};

use domain::{Due, Notice, NoticeKind, Reminded, Task, TaskId, Title, UserId};
use jiff::{SignedDuration, Timestamp};
use sqlx::PgPool;
use tokio::time::{MissedTickBehavior, interval};

use crate::{
    ntfy::{self, Message},
    push::{NotPushed, Notification},
    reminder_channels::Channels,
    store::{Address, Channel, Reminding, Store, StoreError},
};

const FIRST_PAUSE: SignedDuration = SignedDuration::from_secs(30);
const LONGEST_PAUSE: SignedDuration = SignedDuration::from_mins(15);

pub struct Reminders {
    store: Store,
    channels: Channels,
    paused: BTreeMap<(UserId, Channel), Pause>,
}

#[derive(Clone, Copy)]
struct Pause {
    since: Timestamp,
    length: SignedDuration,
}

struct ToSend<'a> {
    task: TaskId,
    title: Title,
    due: Due,
    project: Title,
    notice: Notice,
    user: UserId,
    address: &'a Address,
}

#[derive(Debug)]
enum NotSent {
    Ntfy(ntfy::NotSent),
    Push(NotPushed),
    NoSuchChannel,
}

impl Reminders {
    pub fn new(pool: PgPool, channels: Channels) -> Self {
        Self {
            store: Store::new(pool),
            channels,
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
            let to = found.to();
            if !self.channels.has(to.1) || self.is_paused(to, now) {
                continue;
            }
            let current = self.store.reminding(Some(found.task)).await?;
            let still_there = current.to_send(now).into_iter().find(|it| it.to() == to);
            if let Some(reminder) = still_there {
                self.send(&reminder, now).await?;
            }
        }
        Ok(())
    }

    async fn send(&mut self, reminder: &ToSend<'_>, now: Timestamp) -> Result<(), StoreError> {
        let last = Reminded {
            about: reminder.notice.about,
            at: now,
        };
        let to @ (user, channel) = reminder.to();
        let prepared = self
            .store
            .prepare_sent(reminder.task, user, channel, last)
            .await?;
        let Some(sent) = prepared else {
            return Ok(());
        };
        match (self.channels.send(reminder, now).await, channel) {
            (Ok(()), _) => {
                self.paused.remove(&to);
                sent.save().await
            }
            (Err(NotSent::Push(NotPushed::DeviceIsGone)), Channel::Device(device)) => {
                sent.forget().await?;
                self.paused.remove(&to);
                self.store.remove_device(user, device).await?;
                tracing::info!("removed a device its push service no longer knows");
                Ok(())
            }
            (Err(error), _) => {
                sent.forget().await?;
                tracing::warn!(%error, "cannot send a reminder, trying again later");
                self.pause(to, now);
                Ok(())
            }
        }
    }

    fn is_paused(&self, to: (UserId, Channel), now: Timestamp) -> bool {
        self.paused
            .get(&to)
            .is_some_and(|pause| now.duration_since(pause.since) < pause.length)
    }

    fn pause(&mut self, to: (UserId, Channel), now: Timestamp) {
        let length = self
            .paused
            .get(&to)
            .map_or(FIRST_PAUSE, |pause| (pause.length * 2).min(LONGEST_PAUSE));
        self.paused.insert(to, Pause { since: now, length });
    }
}

impl Channels {
    fn has(&self, channel: Channel) -> bool {
        match channel {
            Channel::Ntfy => self.ntfy.is_some(),
            Channel::Device(_) => self.push.is_some(),
        }
    }

    async fn send(&self, reminder: &ToSend<'_>, now: Timestamp) -> Result<(), NotSent> {
        let (title, body) = (reminder.headline(), reminder.details());
        match reminder.address {
            Address::Ntfy { topic } => {
                let ntfy = self.ntfy.as_ref().ok_or(NotSent::NoSuchChannel)?;
                let message = Message {
                    topic,
                    title,
                    message: body,
                };
                ntfy.send(&message).await.map_err(NotSent::Ntfy)
            }
            Address::Device(device) => {
                let push = self.push.as_ref().ok_or(NotSent::NoSuchChannel)?;
                let notification = Notification::new(&title, &body, reminder.task);
                push.send(device, reminder.user, &notification, now)
                    .await
                    .map_err(NotSent::Push)
            }
        }
    }
}

impl Reminding {
    fn to_send(&self, now: Timestamp) -> Vec<ToSend<'_>> {
        self.tasks
            .iter()
            .flat_map(|task| self.to_send_about(task, now))
            .collect()
    }

    fn to_send_about(&self, task: &Task, now: Timestamp) -> Vec<ToSend<'_>> {
        let (Some(project), Some(due)) = (self.projects.get(&task.project), &task.due) else {
            return Vec::new();
        };
        let addresses = project.people_to_remind(task).into_iter().flat_map(|user| {
            let theirs = self.addresses.get(&user).into_iter().flatten();
            theirs.map(move |address| (user, address))
        });
        addresses
            .filter_map(|(user, address)| {
                let sent_to = (task.id, user, address.channel());
                let last = self.sent.get(&sent_to).copied();
                Some(ToSend {
                    task: task.id,
                    title: task.title.clone(),
                    due: due.clone(),
                    project: project.name.clone(),
                    notice: task.notice(&project.reminders, last, now)?,
                    user,
                    address,
                })
            })
            .collect()
    }
}

impl ToSend<'_> {
    fn to(&self) -> (UserId, Channel) {
        (self.user, self.address.channel())
    }

    fn headline(&self) -> String {
        let title = self.title.as_str();
        match self.notice.kind {
            NoticeKind::OnTime => title.to_owned(),
            NoticeKind::Late => format!("Late: {title}"),
            NoticeKind::Nag => format!("Still open: {title}"),
        }
    }

    fn details(&self) -> String {
        let project = self.project.as_str();
        let date = self.due.date.strftime("%a %-d %b");
        match self.due.time {
            Some(time) => format!("Due {date} at {}\n{project}", time.strftime("%H:%M")),
            None => format!("Due {date}\n{project}"),
        }
    }
}

impl fmt::Display for NotSent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ntfy(error) => error.fmt(f),
            Self::Push(error) => error.fmt(f),
            Self::NoSuchChannel => f.write_str("this server no longer sends reminders this way"),
        }
    }
}
