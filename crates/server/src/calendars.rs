use std::collections::BTreeSet;

use domain::{Calendar, CalendarId, Refusal, Title, UserId, Zone};
use jiff::{SignedDuration, Timestamp, civil::Date};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, types::Json};
use tokio::task::spawn_blocking;
use utoipa::ToSchema;

use crate::{
    calendar_client::Problem,
    calendar_link::{CalendarKey, CalendarLink, SealError},
    error::ApiError,
    events::{Event, Found, Period, ShownTo, read_events},
    identity::{CalendarUser, SignedIn},
    store::StoreError,
};

const MOST_CALENDARS: i64 = 20;
const FETCH_EVERY: SignedDuration = SignedDuration::from_mins(15);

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

#[derive(Serialize, ToSchema)]
pub struct CalendarView {
    #[serde(flatten)]
    calendar: Calendar,
    #[schema(value_type = Option<String>, format = DateTime)]
    updated_at: Option<Timestamp>,
    problem: Option<Problem>,
}

impl CalendarView {
    pub fn is_owned_by(&self, user: UserId) -> bool {
        self.calendar.owner == user
    }
}

#[derive(Serialize, ToSchema)]
pub struct EventList {
    pub events: Vec<Event>,
    pub calendars: Vec<CalendarView>,
    #[schema(value_type = Vec<CalendarId>)]
    pub incomplete: BTreeSet<CalendarId>,
}

struct SealedCalendar {
    view: CalendarView,
    sealed_file: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct Fetching {
    tried_at: Option<Timestamp>,
    updated_at: Option<Timestamp>,
    problem: Option<Problem>,
}

pub struct ToFetch {
    pub id: CalendarId,
    owner: UserId,
    sealed_link: Vec<u8>,
    fetching: Fetching,
}

struct Stored {
    calendar: Calendar,
    fetching: Fetching,
    sealed_link: Vec<u8>,
}

impl Calendars {
    pub fn new(pool: PgPool, key: CalendarKey) -> Self {
        Self { pool, key }
    }

    pub async fn visible_to(&self, caller: &CalendarUser) -> Result<Vec<CalendarView>, ApiError> {
        let rows = sqlx::query!(
            r#"
            SELECT id, owner, name, shared, fetching AS "fetching: Json<Fetching>" FROM calendars
            WHERE owner = $1 OR shared
            ORDER BY name, id
            "#,
            caller.user.as_uuid()
        )
        .fetch_all(&self.pool)
        .await?;
        let mut visible = Vec::new();
        for row in rows {
            let calendar = calendar(row.id.into(), row.owner.into(), &row.name, row.shared)?;
            if calendar.is_visible_to(caller.user) {
                visible.push(CalendarView::new(calendar, row.fetching.0));
            }
        }
        Ok(visible)
    }

    pub async fn events(
        &self,
        caller: &CalendarUser,
        period: Period,
    ) -> Result<EventList, ApiError> {
        let mut list = EventList {
            events: Vec::new(),
            calendars: Vec::new(),
            incomplete: BTreeSet::new(),
        };
        for SealedCalendar { view, sealed_file } in self.sealed_calendars(caller).await? {
            let calendar = view.calendar.clone();
            list.calendars.push(view);
            let Some(sealed_file) = sealed_file else {
                list.incomplete.insert(calendar.id);
                continue;
            };
            let found = self
                .read(calendar.clone(), sealed_file, caller.user, period.clone())
                .await;
            list.events.extend(found.events);
            if found.is_incomplete {
                list.incomplete.insert(calendar.id);
            }
        }
        list.events.sort();
        Ok(list)
    }

    pub async fn events_if_allowed(
        &self,
        caller: &SignedIn,
        day: Date,
        zone: Zone,
    ) -> Result<Option<EventList>, ApiError> {
        let Ok(caller) = caller.calendar_user() else {
            return Ok(None);
        };
        let day = Period::new(day, day, zone)?;
        self.events(&caller, day).await.map(Some)
    }

    async fn read(
        &self,
        calendar: Calendar,
        sealed_file: Vec<u8>,
        viewer: UserId,
        period: Period,
    ) -> Found {
        let key = self.key.clone();
        let id = calendar.id.as_uuid();
        let shown_to = if calendar.owner == viewer {
            ShownTo::Owner
        } else {
            ShownTo::Others
        };
        let reading = spawn_blocking(move || {
            let file = key.open_file(&sealed_file, calendar.id, calendar.owner)?;
            Ok::<_, SealError>(read_events(calendar.id, &file, &period, shown_to))
        });
        match reading.await {
            Ok(Ok(found)) => return found,
            Ok(Err(error)) => tracing::error!(calendar = %id, %error, "cannot read a calendar"),
            Err(_) => tracing::error!(calendar = %id, "reading a calendar stopped halfway"),
        }
        Found {
            events: Vec::new(),
            is_incomplete: true,
        }
    }

    async fn sealed_calendars(
        &self,
        caller: &CalendarUser,
    ) -> Result<Vec<SealedCalendar>, ApiError> {
        let rows = sqlx::query!(
            r#"
            SELECT id, owner, name, shared, fetching AS "fetching: Json<Fetching>", sealed_file
            FROM calendars
            WHERE owner = $1 OR shared
            ORDER BY name, id
            "#,
            caller.user.as_uuid()
        )
        .fetch_all(&self.pool)
        .await?;
        let mut visible = Vec::new();
        for row in rows {
            let calendar = calendar(row.id.into(), row.owner.into(), &row.name, row.shared)?;
            if calendar.is_visible_to(caller.user) {
                visible.push(SealedCalendar {
                    view: CalendarView::new(calendar, row.fetching.0),
                    sealed_file: row.sealed_file,
                });
            }
        }
        Ok(visible)
    }

    pub async fn add(
        &self,
        caller: &CalendarUser,
        new: NewCalendar,
    ) -> Result<CalendarView, ApiError> {
        if new.shared {
            caller.check_may_share()?;
        }
        let owner = caller.user;
        let mut transaction = self.pool.begin().await?;
        if let Some(stored) = locked(&mut transaction, new.id).await? {
            let is_resend = stored.calendar.owner == owner
                && self.key.open(&stored.sealed_link, new.id, owner).ok() == Some(new.link);
            return if is_resend {
                Ok(CalendarView::new(stored.calendar, stored.fetching))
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
        let calendar = Calendar {
            id: new.id,
            owner,
            name: new.name,
            shared: new.shared,
        };
        Ok(CalendarView::new(calendar, Fetching::default()))
    }

    pub async fn change(
        &self,
        caller: &CalendarUser,
        id: CalendarId,
        change: CalendarChange,
    ) -> Result<CalendarView, ApiError> {
        let mut transaction = self.pool.begin().await?;
        let Stored {
            mut calendar,
            mut fetching,
            sealed_link,
        } = changeable(&mut transaction, caller, id).await?;
        let was_shared = calendar.shared;
        calendar.shared = change.shared.unwrap_or(was_shared);
        if calendar.shared && (!was_shared || change.link.is_some()) {
            caller.check_may_share()?;
        }
        if let Some(name) = change.name {
            calendar.name = name;
        }
        sqlx::query!(
            "UPDATE calendars SET name = $2, shared = $3 WHERE id = $1",
            id.as_uuid(),
            calendar.name.as_str(),
            calendar.shared
        )
        .execute(&mut *transaction)
        .await?;
        let new_link = change
            .link
            .filter(|link| self.key.open(&sealed_link, id, calendar.owner).as_ref() != Ok(link));
        if let Some(link) = new_link {
            fetching = Fetching::default();
            sqlx::query!(
                "UPDATE calendars SET sealed_link = $2, sealed_file = NULL, fetching = $3 WHERE id = $1",
                id.as_uuid(),
                self.key.seal(&link, id, calendar.owner)?,
                Json(fetching) as _
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(CalendarView::new(calendar, fetching))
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

    pub async fn due_for_a_fetch(&self, now: Timestamp) -> Result<Vec<ToFetch>, StoreError> {
        let rows = sqlx::query!(
            r#"SELECT id, owner, sealed_link, fetching AS "fetching: Json<Fetching>" FROM calendars"#
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter(|row| row.fetching.is_due(now))
            .map(|row| ToFetch {
                id: row.id.into(),
                owner: row.owner.into(),
                sealed_link: row.sealed_link,
                fetching: row.fetching.0,
            })
            .collect())
    }

    pub fn link_of(&self, calendar: &ToFetch) -> Result<CalendarLink, SealError> {
        self.key
            .open(&calendar.sealed_link, calendar.id, calendar.owner)
    }

    pub async fn save_fetch(
        &self,
        calendar: &ToFetch,
        result: Result<String, Problem>,
        now: Timestamp,
    ) -> Result<(), ApiError> {
        let (sealed_file, updated_at, problem) = match result {
            Ok(file) => {
                let sealed = self.key.seal_file(&file, calendar.id, calendar.owner)?;
                (Some(sealed), Some(now), None)
            }
            Err(problem) => (None, calendar.fetching.updated_at, Some(problem)),
        };
        let fetching = Fetching {
            tried_at: Some(now),
            updated_at,
            problem,
        };
        sqlx::query!(
            r#"
            UPDATE calendars SET fetching = $3, sealed_file = coalesce($4, sealed_file)
            WHERE id = $1 AND sealed_link = $2
            "#,
            calendar.id.as_uuid(),
            calendar.sealed_link,
            Json(fetching) as _,
            sealed_file
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

impl CalendarView {
    fn new(calendar: Calendar, fetching: Fetching) -> Self {
        Self {
            calendar,
            updated_at: fetching.updated_at,
            problem: fetching.problem,
        }
    }
}

impl Fetching {
    fn is_due(&self, now: Timestamp) -> bool {
        self.tried_at
            .is_none_or(|tried| now.duration_since(tried) >= FETCH_EVERY)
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
        r#"
        SELECT owner, name, shared, sealed_link, fetching AS "fetching: Json<Fetching>"
        FROM calendars WHERE id = $1 FOR UPDATE
        "#,
        id.as_uuid()
    )
    .fetch_optional(connection)
    .await?;
    row.map(|row| {
        Ok(Stored {
            calendar: calendar(id, row.owner.into(), &row.name, row.shared)?,
            fetching: row.fetching.0,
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
