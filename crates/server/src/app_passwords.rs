use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use aws_lc_rs::{
    constant_time::verify_slices_are_equal,
    digest::{SHA256, digest},
    rand,
};
use domain::{Refusal, Title, UserId};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tokio::sync::Mutex;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::ApiError;

const MOST_APP_PASSWORDS: i64 = 20;
const WRONG_TRIES_IN_A_ROW: u32 = 10;
const WAIT_AFTER_THOSE: Duration = Duration::from_secs(60);
const EASY_TO_READ: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
const GROUP: usize = 5;
const PASSWORD_LENGTH: usize = 5 * GROUP;
const USERNAME_LENGTH: usize = 8;
const USERNAME_START: &str = "sysler-";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(transparent)]
pub struct AppPasswordId(pub Uuid);

#[derive(Clone)]
pub struct AppPasswords {
    pool: PgPool,
    wrong_tries: Arc<Mutex<HashMap<AppPasswordId, WrongTries>>>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewAppPassword {
    id: AppPasswordId,
    #[schema(example = "Fastmail")]
    name: Title,
}

#[derive(Serialize, ToSchema)]
pub struct AppPasswordView {
    id: AppPasswordId,
    name: String,
    username: String,
    #[schema(format = Date)]
    made_on: String,
    #[schema(format = Date)]
    last_used_on: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct MadeAppPassword {
    #[serde(flatten)]
    view: AppPasswordView,
    password: String,
}

pub struct Typed {
    pub username: String,
    pub password: String,
}

#[derive(Debug)]
pub enum NotOpened {
    Wrong,
    Wait(Duration),
    Database(sqlx::Error),
}

struct WrongTries {
    count: u32,
    last: Instant,
}

impl AppPasswords {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            wrong_tries: Arc::default(),
        }
    }

    pub async fn of(&self, user: UserId) -> Result<Vec<AppPasswordView>, ApiError> {
        let rows = sqlx::query!(
            r#"
            SELECT id, name, username, made_on::text AS "made_on!", last_used_on::text
            FROM app_passwords WHERE user_id = $1
            ORDER BY name, id
            "#,
            user.as_uuid()
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| AppPasswordView {
                id: AppPasswordId(row.id),
                name: row.name,
                username: row.username,
                made_on: row.made_on,
                last_used_on: row.last_used_on,
            })
            .collect())
    }

    pub async fn make(
        &self,
        user: UserId,
        NewAppPassword { id, name }: NewAppPassword,
    ) -> Result<MadeAppPassword, ApiError> {
        let username = format!("{USERNAME_START}{}", random_text::<USERNAME_LENGTH>()?);
        let password = in_groups(&random_text::<PASSWORD_LENGTH>()?);
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SELECT FROM users WHERE id = $1 FOR UPDATE", user.as_uuid())
            .fetch_one(&mut *transaction)
            .await?;
        let already = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM app_passwords WHERE user_id = $1"#,
            user.as_uuid()
        )
        .fetch_one(&mut *transaction)
        .await?;
        if already >= MOST_APP_PASSWORDS {
            return Err(ApiError::invalid(&format!(
                "one person can have at most {MOST_APP_PASSWORDS} app passwords"
            )));
        }
        let made_on = sqlx::query_scalar!(
            r#"
            INSERT INTO app_passwords (id, user_id, name, username, hash)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (id) DO NOTHING
            RETURNING made_on::text AS "made_on!"
            "#,
            id.0,
            user.as_uuid(),
            name.as_str(),
            username,
            hash_of(&password)
        )
        .fetch_optional(&mut *transaction)
        .await?
        .ok_or(ApiError::Refused(Refusal::IdTaken))?;
        transaction.commit().await?;
        let view = AppPasswordView {
            id,
            name: name.as_str().to_owned(),
            username,
            made_on,
            last_used_on: None,
        };
        Ok(MadeAppPassword { view, password })
    }

    pub async fn remove(&self, user: UserId, id: AppPasswordId) -> Result<(), ApiError> {
        let removed = sqlx::query!(
            "DELETE FROM app_passwords WHERE id = $1 AND user_id = $2",
            id.0,
            user.as_uuid()
        )
        .execute(&self.pool)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(ApiError::Refused(Refusal::NotFound));
        }
        self.wrong_tries.lock().await.remove(&id);
        Ok(())
    }

    pub async fn open(&self, typed: &Typed) -> Result<UserId, NotOpened> {
        if !could_be_a_username(&typed.username) {
            return Err(NotOpened::Wrong);
        }
        let known = sqlx::query!(
            "SELECT id, user_id, hash FROM app_passwords WHERE username = $1",
            typed.username
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(NotOpened::Database)?
        .ok_or(NotOpened::Wrong)?;
        let id = AppPasswordId(known.id);
        self.try_once(id, &known.hash, &typed.password).await?;
        sqlx::query!(
            r#"
            UPDATE app_passwords SET last_used_on = current_date
            WHERE id = $1 AND last_used_on IS DISTINCT FROM current_date
            "#,
            id.0
        )
        .execute(&self.pool)
        .await
        .map_err(NotOpened::Database)?;
        Ok(known.user_id.into())
    }

    async fn try_once(
        &self,
        id: AppPasswordId,
        hash: &[u8],
        password: &str,
    ) -> Result<(), NotOpened> {
        let mut wrong_tries = self.wrong_tries.lock().await;
        if verify_slices_are_equal(&hash_of(password), hash).is_ok() {
            wrong_tries.remove(&id);
            return Ok(());
        }
        if let Some(wait) = wrong_tries.get(&id).and_then(WrongTries::wait) {
            return Err(NotOpened::Wait(wait));
        }
        let last = Instant::now();
        let tries = wrong_tries
            .entry(id)
            .or_insert(WrongTries { count: 0, last });
        *tries = WrongTries {
            count: tries.count.saturating_add(1),
            last,
        };
        Err(NotOpened::Wrong)
    }
}

impl WrongTries {
    fn wait(&self) -> Option<Duration> {
        if self.count < WRONG_TRIES_IN_A_ROW {
            return None;
        }
        WAIT_AFTER_THOSE.checked_sub(self.last.elapsed())
    }
}

fn random_text<const LENGTH: usize>() -> Result<String, ApiError> {
    let mut bytes = [0; LENGTH];
    rand::fill(&mut bytes).map_err(|_| {
        tracing::error!("cannot get random numbers for an app password");
        ApiError::Internal
    })?;
    Ok(bytes
        .iter()
        .map(|byte| char::from(EASY_TO_READ[usize::from(byte % 32)]))
        .collect())
}

fn could_be_a_username(text: &str) -> bool {
    text.strip_prefix(USERNAME_START).is_some_and(|rest| {
        rest.len() == USERNAME_LENGTH && rest.bytes().all(|byte| EASY_TO_READ.contains(&byte))
    })
}

fn in_groups(text: &str) -> String {
    let letters: Vec<char> = text.chars().collect();
    let groups: Vec<String> = letters.chunks(GROUP).map(String::from_iter).collect();
    groups.join("-")
}

fn hash_of(password: &str) -> Vec<u8> {
    let as_made: String = password
        .chars()
        .filter(|letter| !matches!(letter, '-' | ' '))
        .map(|letter| letter.to_ascii_lowercase())
        .collect();
    digest(&SHA256, as_made.as_bytes()).as_ref().to_vec()
}
