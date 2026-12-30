use std::{collections::BTreeSet, fmt, io};

use domain::{Applied, Outcome, Project, ProjectId, Reminded, Submission, Task, TaskId, UserId};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, types::Json};

use crate::{language::Language, person_name::PersonName, theme::Theme};

use super::{ONE_POINT_IN_TIME, StoreError, load_projects, save_members, tasks_in};

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Everything {
    sysler_export: u32,
    users: Vec<User>,
    projects: Vec<Project>,
    tasks: Vec<Task>,
    actions: Vec<SavedAction>,
    reminders_sent: Vec<ReminderSent>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct User {
    id: UserId,
    issuer: String,
    kind: String,
    external_id: String,
    label: String,
    name: Option<PersonName>,
    full_name: Option<PersonName>,
    theme: Option<Theme>,
    language: Option<Language>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedAction {
    submission: Submission,
    outcome: Outcome,
    undone: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReminderSent {
    task: TaskId,
    user: UserId,
    last: Reminded,
}

#[derive(Deserialize)]
struct Header {
    sysler_export: u32,
}

#[derive(Debug)]
pub enum ImportError {
    NotAnExport,
    OtherVersion(u32),
    Damaged(serde_json::Error),
    NotEmpty,
    RefersToSomethingMissing,
    Database(sqlx::Error),
}

impl Everything {
    pub async fn export(pool: &PgPool) -> Result<Self, StoreError> {
        let mut transaction = pool.begin_with(ONE_POINT_IN_TIME).await?;
        let users = sqlx::query!(
            "SELECT id, issuer, kind, external_id, label, name, full_name, theme, language FROM users ORDER BY id"
        )
        .fetch_all(&mut *transaction)
        .await?
        .into_iter()
        .map(|row| User {
            id: row.id.into(),
            issuer: row.issuer,
            kind: row.kind,
            external_id: row.external_id,
            label: row.label,
            name: row.name.and_then(|name| name.try_into().ok()),
            full_name: row.full_name.and_then(|name| name.try_into().ok()),
            theme: row.theme.as_deref().and_then(Theme::named),
            language: row.language.as_deref().and_then(Language::with_code),
        })
        .collect();
        let ids = sqlx::query_scalar!("SELECT id FROM projects")
            .fetch_all(&mut *transaction)
            .await?;
        let ids = ids.into_iter().map(ProjectId::from).collect();
        let projects = load_projects(&mut transaction, &ids).await?;
        let mut tasks = tasks_in(&mut transaction, &ids).await?;
        tasks.sort_by_key(|task| task.id);
        let mut actions = applied_to(&mut transaction, None).await?;
        actions.sort_by_key(|applied| (applied.submission.at, applied.submission.id));
        let reminders_sent = sqlx::query!(
            r#"
            SELECT DISTINCT ON (task_id, user_id)
                task_id, user_id, last AS "last: Json<Reminded>"
            FROM reminders_sent
            ORDER BY task_id, user_id, (last ->> 'at')::timestamptz DESC
            "#
        )
        .fetch_all(&mut *transaction)
        .await?;
        Ok(Self {
            sysler_export: VERSION,
            users,
            projects,
            tasks,
            actions: actions.into_iter().map(SavedAction::from).collect(),
            reminders_sent: reminders_sent
                .into_iter()
                .map(|row| ReminderSent {
                    task: row.task_id.into(),
                    user: row.user_id.into(),
                    last: row.last.0,
                })
                .collect(),
        })
    }

    pub fn write(&self, file: impl io::Write) -> Result<(), serde_json::Error> {
        serde_json::to_writer(file, self)
    }

    pub fn read(file: &[u8]) -> Result<Self, ImportError> {
        let header: Header = serde_json::from_slice(file).map_err(|_| ImportError::NotAnExport)?;
        if header.sysler_export != VERSION {
            return Err(ImportError::OtherVersion(header.sysler_export));
        }
        serde_json::from_slice(file).map_err(ImportError::Damaged)
    }

    pub async fn import(&self, pool: &PgPool, now: Timestamp) -> Result<(), ImportError> {
        let mut transaction = pool.begin().await?;
        sqlx::query!(
            "LOCK TABLE users, projects, tasks, actions, calendars IN SHARE ROW EXCLUSIVE MODE"
        )
        .execute(&mut *transaction)
        .await?;
        if !is_empty(&mut transaction).await? {
            return Err(ImportError::NotEmpty);
        }
        for user in &self.users {
            add_user(&mut transaction, user).await?;
        }
        for project in &self.projects {
            add_project(&mut transaction, project, now.as_millisecond()).await?;
        }
        for task in &self.tasks {
            sqlx::query!(
                "INSERT INTO tasks (id, body) VALUES ($1, $2)",
                task.id.as_uuid(),
                Json(task) as _
            )
            .execute(&mut *transaction)
            .await?;
        }
        for action in &self.actions {
            add_action(&mut transaction, action).await?;
        }
        for sent in &self.reminders_sent {
            sqlx::query!(
                "INSERT INTO reminders_sent (task_id, user_id, last) VALUES ($1, $2, $3)",
                sent.task.as_uuid(),
                sent.user.as_uuid(),
                Json(sent.last) as _
            )
            .execute(&mut *transaction)
            .await?;
        }
        transaction.commit().await?;
        Ok(())
    }
}

impl From<Applied> for SavedAction {
    fn from(applied: Applied) -> Self {
        Self {
            submission: applied.submission,
            outcome: applied.outcome,
            undone: applied.undone,
        }
    }
}

pub(super) async fn applied_to(
    connection: &mut PgConnection,
    projects: Option<&BTreeSet<ProjectId>>,
) -> Result<Vec<Applied>, sqlx::Error> {
    let projects: Option<Vec<_>> = projects.map(|ids| ids.iter().map(|id| id.as_uuid()).collect());
    let rows = sqlx::query!(
        r#"
        SELECT
            submission AS "submission: Json<Submission>",
            outcome AS "outcome: Json<Outcome>",
            undone
        FROM actions
        WHERE $1::uuid[] IS NULL OR EXISTS (
            SELECT FROM jsonb_array_elements(outcome -> 'changes') AS change
            WHERE (change ->> 'project')::uuid = ANY($1)
        )
        "#,
        projects.as_deref()
    )
    .fetch_all(connection)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| Applied {
            submission: row.submission.0,
            outcome: row.outcome.0,
            undone: row.undone,
        })
        .collect())
}

async fn is_empty(connection: &mut PgConnection) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT NOT (
            EXISTS (SELECT FROM users) OR EXISTS (SELECT FROM projects)
            OR EXISTS (SELECT FROM tasks) OR EXISTS (SELECT FROM actions)
            OR EXISTS (SELECT FROM calendars)
        ) AS "is_empty!"
        "#
    )
    .fetch_one(connection)
    .await
}

async fn add_user(connection: &mut PgConnection, user: &User) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO users (id, issuer, kind, external_id, label, theme, name, full_name, language) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        user.id.as_uuid(),
        user.issuer,
        user.kind,
        user.external_id,
        user.label,
        user.theme.map(Theme::name),
        user.name.as_ref().map(PersonName::as_str),
        user.full_name.as_ref().map(PersonName::as_str),
        user.language.map(Language::code)
    )
    .execute(connection)
    .await?;
    Ok(())
}

async fn add_project(
    connection: &mut PgConnection,
    project: &Project,
    later_than_any_app_has_seen: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO projects (id, name, archived, board, reminders, sequence, first_sequence)
        VALUES ($1, $2, $3, $4, $5, $6, $6)
        "#,
        project.id.as_uuid(),
        project.name.as_str(),
        project.archived,
        Json(&project.board) as _,
        Json(&project.reminders) as _,
        later_than_any_app_has_seen
    )
    .execute(&mut *connection)
    .await?;
    save_members(connection, project).await
}

async fn add_action(
    connection: &mut PgConnection,
    action: &SavedAction,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO actions (id, submission, outcome, undone) VALUES ($1, $2, $3, $4)",
        action.submission.id.as_uuid(),
        Json(&action.submission) as _,
        Json(&action.outcome) as _,
        action.undone
    )
    .execute(connection)
    .await?;
    Ok(())
}

impl From<sqlx::Error> for ImportError {
    fn from(error: sqlx::Error) -> Self {
        let refers_to_nothing = error
            .as_database_error()
            .is_some_and(|error| error.is_foreign_key_violation());
        if refers_to_nothing {
            Self::RefersToSomethingMissing
        } else {
            Self::Database(error)
        }
    }
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnExport => f.write_str("this is not a file from `server export`"),
            Self::OtherVersion(version) => write!(
                f,
                "this file has version {version}, and this server reads version {VERSION}"
            ),
            Self::Damaged(error) => write!(f, "the file is damaged: {error}"),
            Self::NotEmpty => f.write_str("the database is not empty, so nothing was imported"),
            Self::RefersToSomethingMissing => {
                f.write_str("the file mentions a person, project or task that is not in it")
            }
            Self::Database(error) => write!(f, "the database did not accept the file: {error}"),
        }
    }
}

impl std::error::Error for ImportError {}
