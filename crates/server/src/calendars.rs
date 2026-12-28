use domain::{Calendar, CalendarId, Refusal, Title, UserId};
use serde::Deserialize;
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;

use crate::{
    calendar_link::{CalendarKey, CalendarLink},
    error::ApiError,
    identity::CalendarUser,
};

const MOST_CALENDARS: i64 = 20;

#[derive(Clone)]
pub struct Calendars {
    pool: PgPool,
    key: CalendarKey,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewCalendar {
    pub id: CalendarId,
    pub name: Title,
    pub link: CalendarLink,
    #[serde(default)]
    pub shared: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CalendarChange {
    pub name: Option<Title>,
    pub link: Option<CalendarLink>,
    pub shared: Option<bool>,
}

struct Stored {
    calendar: Calendar,
    sealed_link: Vec<u8>,
}

impl Calendars {
    pub fn new(pool: PgPool, key: CalendarKey) -> Self {
        Self { pool, key }
    }

    pub async fn visible_to(&self, caller: &CalendarUser) -> Result<Vec<Calendar>, ApiError> {
        let rows = sqlx::query!(
            r#"
            SELECT id, owner, name, shared FROM calendars
            WHERE owner = $1 OR shared
            ORDER BY name, id
            "#,
            caller.user.as_uuid()
        )
        .fetch_all(&self.pool)
        .await?;
        let calendars: Vec<Calendar> = rows
            .into_iter()
            .map(|row| calendar(row.id.into(), row.owner.into(), &row.name, row.shared))
            .collect::<Result<_, _>>()?;
        Ok(calendars
            .into_iter()
            .filter(|calendar| calendar.is_visible_to(caller.user))
            .collect())
    }

    pub async fn add(&self, caller: &CalendarUser, new: NewCalendar) -> Result<Calendar, ApiError> {
        if new.shared {
            caller.check_may_share()?;
        }
        let owner = caller.user;
        let mut transaction = self.pool.begin().await?;
        if let Some(stored) = locked(&mut transaction, new.id).await? {
            let is_resend = stored.calendar.owner == owner
                && self.key.open(&stored.sealed_link, new.id, owner).ok() == Some(new.link);
            return if is_resend {
                Ok(stored.calendar)
            } else {
                Err(ApiError::Refused(Refusal::IdTaken))
            };
        }
        let already = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM calendars WHERE owner = $1"#,
            owner.as_uuid()
        )
        .fetch_one(&mut *transaction)
        .await?;
        if already >= MOST_CALENDARS {
            return Err(ApiError::invalid(&format!(
                "one person can have at most {MOST_CALENDARS} calendars"
            )));
        }
        let sealed_link = self.key.seal(&new.link, new.id, owner)?;
        let inserted = sqlx::query!(
            r#"
            INSERT INTO calendars (id, owner, name, shared, sealed_link) VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (id) DO NOTHING
            "#,
            new.id.as_uuid(),
            owner.as_uuid(),
            new.name.as_str(),
            new.shared,
            sealed_link
        )
        .execute(&mut *transaction)
        .await?;
        if inserted.rows_affected() == 0 {
            return Err(ApiError::Busy);
        }
        transaction.commit().await?;
        Ok(Calendar {
            id: new.id,
            owner,
            name: new.name,
            shared: new.shared,
        })
    }

    pub async fn change(
        &self,
        caller: &CalendarUser,
        id: CalendarId,
        change: CalendarChange,
    ) -> Result<Calendar, ApiError> {
        let mut transaction = self.pool.begin().await?;
        let Stored {
            mut calendar,
            mut sealed_link,
        } = changeable(&mut transaction, caller, id).await?;
        let was_shared = calendar.shared;
        calendar.shared = change.shared.unwrap_or(was_shared);
        if calendar.shared && (!was_shared || change.link.is_some()) {
            caller.check_may_share()?;
        }
        if let Some(name) = change.name {
            calendar.name = name;
        }
        if let Some(link) = change.link {
            sealed_link = self.key.seal(&link, id, calendar.owner)?;
        }
        sqlx::query!(
            "UPDATE calendars SET name = $2, shared = $3, sealed_link = $4 WHERE id = $1",
            id.as_uuid(),
            calendar.name.as_str(),
            calendar.shared,
            sealed_link
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(calendar)
    }

    pub async fn remove(&self, caller: &CalendarUser, id: CalendarId) -> Result<(), ApiError> {
        let mut transaction = self.pool.begin().await?;
        changeable(&mut transaction, caller, id).await?;
        sqlx::query!("DELETE FROM calendars WHERE id = $1", id.as_uuid())
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        Ok(())
    }
}

async fn changeable(
    connection: &mut PgConnection,
    caller: &CalendarUser,
    id: CalendarId,
) -> Result<Stored, ApiError> {
    let stored = locked(connection, id)
        .await?
        .ok_or(ApiError::Refused(Refusal::NotFound))?;
    stored
        .calendar
        .check_may_change(caller.user)
        .map_err(ApiError::Refused)?;
    Ok(stored)
}

async fn locked(
    connection: &mut PgConnection,
    id: CalendarId,
) -> Result<Option<Stored>, sqlx::Error> {
    let row = sqlx::query!(
        "SELECT owner, name, shared, sealed_link FROM calendars WHERE id = $1 FOR UPDATE",
        id.as_uuid()
    )
    .fetch_optional(connection)
    .await?;
    row.map(|row| {
        Ok(Stored {
            calendar: calendar(id, row.owner.into(), &row.name, row.shared)?,
            sealed_link: row.sealed_link,
        })
    })
    .transpose()
}

fn calendar(
    id: CalendarId,
    owner: UserId,
    name: &str,
    shared: bool,
) -> Result<Calendar, sqlx::Error> {
    let name = Title::new(name).map_err(|error| sqlx::Error::Decode(error.into()))?;
    Ok(Calendar {
        id,
        owner,
        name,
        shared,
    })
}
