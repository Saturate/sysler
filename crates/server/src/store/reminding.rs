use std::collections::BTreeMap;

use domain::{DeviceId, Project, ProjectId, Reminded, Task, TaskId, UserId};
use sqlx::{PgConnection, Postgres, Transaction, types::Json};
use uuid::Uuid;

use super::{ONE_POINT_IN_TIME, Store, StoreError, load_projects, uuids};
use crate::{language::Language, push::SealedDevice};

const MOST_DEVICES: i64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Channel {
    Ntfy,
    Device(DeviceId),
}

pub enum Address {
    Ntfy { topic: String },
    Device(SealedDevice),
}

pub struct Reminding {
    pub projects: BTreeMap<ProjectId, Project>,
    pub tasks: Vec<Task>,
    pub addresses: BTreeMap<UserId, Vec<Address>>,
    pub languages: BTreeMap<UserId, Language>,
    pub sent: BTreeMap<(TaskId, UserId, Channel), Reminded>,
}

pub struct ReminderChoice {
    pub topic: String,
    pub by_ntfy: bool,
    pub devices: Vec<DeviceId>,
}

pub enum NewDeviceResult {
    Added,
    TooMany,
}

pub struct SentReminder(Transaction<'static, Postgres>);

impl Address {
    pub fn channel(&self) -> Channel {
        match self {
            Self::Ntfy { .. } => Channel::Ntfy,
            Self::Device(device) => Channel::Device(device.id),
        }
    }
}

impl Channel {
    fn device(self) -> Option<Uuid> {
        match self {
            Self::Ntfy => None,
            Self::Device(id) => Some(id.as_uuid()),
        }
    }
}

impl From<Option<Uuid>> for Channel {
    fn from(device: Option<Uuid>) -> Self {
        device.map_or(Self::Ntfy, |id| Self::Device(id.into()))
    }
}

impl SentReminder {
    pub async fn save(self) -> Result<(), StoreError> {
        Ok(self.0.commit().await?)
    }

    pub async fn forget(self) -> Result<(), StoreError> {
        Ok(self.0.rollback().await?)
    }
}

impl Store {
    pub async fn reminder_choice(&self, user: UserId) -> Result<ReminderChoice, StoreError> {
        let row = sqlx::query!(
            r#"
            SELECT ntfy_topic, reminded_by_ntfy,
                ARRAY(SELECT id FROM devices WHERE user_id = users.id ORDER BY id) AS "devices!"
            FROM users WHERE id = $1
            "#,
            user.as_uuid()
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(ReminderChoice {
            topic: row.ntfy_topic,
            by_ntfy: row.reminded_by_ntfy,
            devices: row.devices.into_iter().map(DeviceId::from).collect(),
        })
    }

    pub async fn remind_by_ntfy(&self, user: UserId, wanted: bool) -> Result<(), StoreError> {
        let mut transaction = self.pool.begin().await?;
        let changed = sqlx::query!(
            "UPDATE users SET reminded_by_ntfy = $2 WHERE id = $1 AND reminded_by_ntfy <> $2",
            user.as_uuid(),
            wanted
        )
        .execute(&mut *transaction)
        .await?;
        if wanted && changed.rows_affected() > 0 {
            count_as_sent(&mut transaction, user, Channel::Ntfy).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub async fn add_device(
        &self,
        user: UserId,
        device: &SealedDevice,
    ) -> Result<NewDeviceResult, StoreError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!(
            "SELECT id FROM users WHERE id = $1 FOR UPDATE",
            user.as_uuid()
        )
        .fetch_one(&mut *transaction)
        .await?;
        let owner = sqlx::query_scalar!(
            "SELECT user_id FROM devices WHERE id = $1 FOR UPDATE",
            device.id.as_uuid()
        )
        .fetch_optional(&mut *transaction)
        .await?
        .map(UserId::from);
        if owner == Some(user) {
            sqlx::query!(
                "UPDATE devices SET sealed_address = $2 WHERE id = $1",
                device.id.as_uuid(),
                device.address
            )
            .execute(&mut *transaction)
            .await?;
            transaction.commit().await?;
            return Ok(NewDeviceResult::Added);
        }
        let count = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM devices WHERE user_id = $1"#,
            user.as_uuid()
        )
        .fetch_one(&mut *transaction)
        .await?;
        if count >= MOST_DEVICES {
            return Ok(NewDeviceResult::TooMany);
        }
        if let Some(owner) = owner {
            forget_device(&mut transaction, owner, device.id).await?;
        }
        sqlx::query!(
            "INSERT INTO devices (id, user_id, sealed_address) VALUES ($1, $2, $3)",
            device.id.as_uuid(),
            user.as_uuid(),
            device.address
        )
        .execute(&mut *transaction)
        .await?;
        count_as_sent(&mut transaction, user, Channel::Device(device.id)).await?;
        transaction.commit().await?;
        Ok(NewDeviceResult::Added)
    }

    pub async fn remove_device(&self, user: UserId, device: DeviceId) -> Result<bool, StoreError> {
        let mut transaction = self.pool.begin().await?;
        let was_there = forget_device(&mut transaction, user, device).await?;
        transaction.commit().await?;
        Ok(was_there)
    }

    pub async fn reminding(&self, only: Option<TaskId>) -> Result<Reminding, StoreError> {
        let mut transaction = self.pool.begin_with(ONE_POINT_IN_TIME).await?;
        let tasks: Vec<Task> = sqlx::query_scalar!(
            r#"
            SELECT body AS "body: Json<Task>" FROM tasks
            WHERE body ->> 'reminder' IS NOT NULL
                AND body -> 'status' ->> 'state' = 'open'
                AND ($1::uuid IS NULL OR id = $1)
            "#,
            only.map(|task| task.as_uuid())
        )
        .fetch_all(&mut *transaction)
        .await?
        .into_iter()
        .map(|Json(task)| task)
        .collect();
        let sent = sqlx::query!(
            r#"
            SELECT task_id, user_id, device_id, last AS "last: Json<Reminded>" FROM reminders_sent
            WHERE task_id = ANY($1)
            "#,
            &uuids(tasks.iter().map(|task| task.id.as_uuid()))
        )
        .fetch_all(&mut *transaction)
        .await?;
        let addresses = addresses(&mut transaction).await?;
        let languages = languages(&mut transaction).await?;
        let ids = tasks.iter().map(|task| task.project).collect();
        let projects = load_projects(&mut transaction, &ids).await?;
        Ok(Reminding {
            projects: projects
                .into_iter()
                .map(|project| (project.id, project))
                .collect(),
            tasks,
            addresses,
            languages,
            sent: sent
                .into_iter()
                .map(|row| {
                    let channel = Channel::from(row.device_id);
                    (
                        (row.task_id.into(), row.user_id.into(), channel),
                        row.last.0,
                    )
                })
                .collect(),
        })
    }

    pub async fn prepare_sent(
        &self,
        task: TaskId,
        user: UserId,
        channel: Channel,
        last: Reminded,
    ) -> Result<Option<SentReminder>, StoreError> {
        let mut transaction = self.pool.begin().await?;
        if let Channel::Device(device) = channel {
            let still_theirs = sqlx::query!(
                "SELECT id FROM devices WHERE id = $1 AND user_id = $2 FOR KEY SHARE",
                device.as_uuid(),
                user.as_uuid()
            )
            .fetch_optional(&mut *transaction)
            .await?;
            if still_theirs.is_none() {
                return Ok(None);
            }
        }
        sqlx::query!(
            r#"
            INSERT INTO reminders_sent (task_id, user_id, device_id, last) VALUES ($1, $2, $3, $4)
            ON CONFLICT (task_id, user_id, device_id) DO UPDATE SET last = excluded.last
            "#,
            task.as_uuid(),
            user.as_uuid(),
            channel.device(),
            Json(last) as _
        )
        .execute(&mut *transaction)
        .await?;
        Ok(Some(SentReminder(transaction)))
    }
}

async fn addresses(
    connection: &mut PgConnection,
) -> Result<BTreeMap<UserId, Vec<Address>>, sqlx::Error> {
    let mut addresses: BTreeMap<UserId, Vec<Address>> = BTreeMap::new();
    let topics =
        sqlx::query!("SELECT id, ntfy_topic FROM users WHERE kind = 'person' AND reminded_by_ntfy")
            .fetch_all(&mut *connection)
            .await?;
    for row in topics {
        let topic = row.ntfy_topic;
        let theirs = addresses.entry(row.id.into()).or_default();
        theirs.push(Address::Ntfy { topic });
    }
    let devices = sqlx::query!(
        r#"
        SELECT devices.id, user_id, sealed_address
        FROM devices JOIN users ON users.id = devices.user_id
        WHERE kind = 'person'
        ORDER BY devices.id
        "#
    )
    .fetch_all(connection)
    .await?;
    for row in devices {
        let theirs = addresses.entry(row.user_id.into()).or_default();
        theirs.push(Address::Device(SealedDevice {
            id: row.id.into(),
            address: row.sealed_address,
        }));
    }
    Ok(addresses)
}

async fn languages(
    connection: &mut PgConnection,
) -> Result<BTreeMap<UserId, Language>, sqlx::Error> {
    let picked =
        sqlx::query!(r#"SELECT id, language AS "language!" FROM users WHERE language IS NOT NULL"#)
            .fetch_all(connection)
            .await?;
    Ok(picked
        .into_iter()
        .filter_map(|row| Some((row.id.into(), Language::with_code(&row.language)?)))
        .collect())
}

async fn forget_device(
    connection: &mut PgConnection,
    owner: UserId,
    device: DeviceId,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query!(
        "SELECT id FROM devices WHERE id = $1 AND user_id = $2 FOR UPDATE",
        device.as_uuid(),
        owner.as_uuid()
    )
    .fetch_optional(&mut *connection)
    .await?;
    if found.is_none() {
        return Ok(false);
    }
    count_as_sent(&mut *connection, owner, Channel::Ntfy).await?;
    sqlx::query!("DELETE FROM devices WHERE id = $1", device.as_uuid())
        .execute(connection)
        .await?;
    Ok(true)
}

async fn count_as_sent(
    connection: &mut PgConnection,
    user: UserId,
    on: Channel,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO reminders_sent (task_id, user_id, device_id, last)
        SELECT DISTINCT ON (task_id) task_id, user_id, $2::uuid, last FROM reminders_sent
        WHERE user_id = $1
        ORDER BY task_id, (last ->> 'at')::timestamptz DESC
        ON CONFLICT (task_id, user_id, device_id) DO UPDATE SET last = excluded.last
        "#,
        user.as_uuid(),
        on.device()
    )
    .execute(connection)
    .await?;
    Ok(())
}
