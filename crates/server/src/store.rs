mod transfer;

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use domain::{
    Action, ActionId, Applied, Board, Outcome, Project, ProjectId, Refusal, Reminded,
    ReminderSettings, Role, State, Submission, Task, TaskId, Title, UserId, Write,
};
use serde::Serialize;
use sqlx::{PgConnection, PgPool, Postgres, Transaction, types::Json};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::auth::{Identity, UserKind};
use transfer::applied_to;
pub use transfer::{Everything, ImportError};

const ATTEMPTS: usize = 5;
const ONE_POINT_IN_TIME: &str = "BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY";

#[derive(Clone)]
pub struct Store {
    pool: PgPool,
}

#[derive(Debug)]
pub enum StoreError {
    Refused(Refusal),
    Busy,
    Database(sqlx::Error),
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Person {
    pub id: UserId,
    #[schema(example = "person")]
    pub kind: String,
    pub label: String,
}

pub struct Changes {
    pub state: State,
    pub sequence: i64,
    pub is_snapshot: bool,
    pub changed: BTreeSet<TaskId>,
}

pub struct Reminding {
    pub projects: BTreeMap<ProjectId, Project>,
    pub tasks: Vec<Task>,
    pub topics: BTreeMap<UserId, String>,
    pub sent: BTreeMap<(TaskId, UserId), Reminded>,
}

pub struct SentReminder(Transaction<'static, Postgres>);

struct Stored {
    projects: BTreeSet<ProjectId>,
    tasks: BTreeSet<TaskId>,
}

enum Attempt<T> {
    Settled(Result<T, Refusal>),
    TaskMovedMeanwhile,
}

impl Store {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn submit(&self, submission: Submission) -> Result<Outcome, StoreError> {
        let mut outcomes = self.submit_together(&[submission]).await?;
        outcomes.pop().ok_or(StoreError::Busy)
    }

    pub async fn submit_together(
        &self,
        submissions: &[Submission],
    ) -> Result<Vec<Outcome>, StoreError> {
        let mut last = StoreError::Busy;
        for _ in 0..ATTEMPTS {
            match self.try_submit(submissions).await {
                Ok(Attempt::Settled(result)) => return result.map_err(StoreError::Refused),
                Ok(Attempt::TaskMovedMeanwhile) => last = StoreError::Busy,
                Err(error) if is_unique_violation(&error) => {
                    last = StoreError::Refused(Refusal::IdTaken);
                }
                Err(error) => return Err(error.into()),
            }
        }
        Err(last)
    }

    async fn try_submit(
        &self,
        submissions: &[Submission],
    ) -> Result<Attempt<Vec<Outcome>>, sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        let mut outcomes = Vec::new();
        for submission in submissions {
            match apply_one(&mut transaction, submission).await? {
                Attempt::Settled(Ok(outcome)) => outcomes.push(outcome),
                Attempt::Settled(Err(refusal)) => return Ok(Attempt::Settled(Err(refusal))),
                Attempt::TaskMovedMeanwhile => return Ok(Attempt::TaskMovedMeanwhile),
            }
        }
        transaction.commit().await?;
        Ok(Attempt::Settled(Ok(outcomes)))
    }

    pub async fn user_for(&self, identity: &Identity) -> Result<UserId, StoreError> {
        let kind = kind_name(identity.kind);
        let known = sqlx::query!(
            "SELECT id, label FROM users WHERE issuer = $1 AND kind = $2 AND external_id = $3",
            identity.issuer,
            kind,
            identity.external_id
        )
        .fetch_optional(&self.pool)
        .await?;
        if let Some(user) = known
            && user.label == identity.label
        {
            return Ok(UserId::from(user.id));
        }
        let id = sqlx::query_scalar!(
            r#"
            INSERT INTO users (issuer, kind, external_id, label) VALUES ($1, $2, $3, $4)
            ON CONFLICT (issuer, kind, external_id) DO UPDATE SET label = excluded.label
            RETURNING id
            "#,
            identity.issuer,
            kind,
            identity.external_id,
            identity.label
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(UserId::from(id))
    }

    pub async fn people(&self) -> Result<Vec<Person>, StoreError> {
        let people = sqlx::query_as!(
            Person,
            r#"SELECT id AS "id: Uuid", kind, label FROM users ORDER BY label, id"#
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(people)
    }

    pub async fn changes_since(
        &self,
        project: ProjectId,
        cursor: Option<i64>,
    ) -> Result<Changes, StoreError> {
        let mut transaction = self.pool.begin_with(ONE_POINT_IN_TIME).await?;
        let sequences = sqlx::query!(
            "SELECT first_sequence, sequence FROM projects WHERE id = $1",
            project.as_uuid()
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let (first, sequence) = sequences.map_or((1, 0), |row| (row.first_sequence, row.sequence));
        let known = cursor.filter(|cursor| (first..=sequence).contains(cursor));
        let changed = match known {
            Some(cursor) => tasks_changed_since(&mut transaction, project, cursor).await?,
            None => BTreeSet::new(),
        };
        let tasks = match known {
            Some(_) => {
                let ids = uuids(changed.iter().map(|id| id.as_uuid()));
                load_tasks(&mut transaction, &ids).await?
            }
            None => tasks_in(&mut transaction, &BTreeSet::from([project])).await?,
        };
        let projects = load_projects(&mut transaction, &BTreeSet::from([project])).await?;
        Ok(Changes {
            state: State::from_parts(projects, tasks, Vec::new()),
            sequence,
            is_snapshot: known.is_none(),
            changed,
        })
    }

    pub async fn projects_of(
        &self,
        user: UserId,
    ) -> Result<(State, BTreeMap<ProjectId, i64>), StoreError> {
        let mut connection = self.pool.acquire().await?;
        let ids = projects_with_member(&mut connection, user).await?;
        let sequences = sequences_of(&mut connection, &ids).await?;
        let projects = load_projects(&mut connection, &ids).await?;
        Ok((State::from_parts(projects, [], Vec::new()), sequences))
    }

    pub async fn project_with_tasks(&self, project: ProjectId) -> Result<State, StoreError> {
        let mut connection = self.pool.acquire().await?;
        let tasks = tasks_in(&mut connection, &BTreeSet::from([project])).await?;
        let projects = load_projects(&mut connection, &BTreeSet::from([project])).await?;
        Ok(State::from_parts(projects, tasks, Vec::new()))
    }

    pub async fn everything_for(&self, user: UserId) -> Result<State, StoreError> {
        let mut transaction = self.pool.begin_with(ONE_POINT_IN_TIME).await?;
        let ids = projects_with_member(&mut transaction, user).await?;
        let projects = load_projects(&mut transaction, &ids).await?;
        let tasks = tasks_in(&mut transaction, &ids).await?;
        Ok(State::from_parts(projects, tasks, Vec::new()))
    }

    pub async fn everything_with_history_for(&self, user: UserId) -> Result<State, StoreError> {
        let mut transaction = self.pool.begin_with(ONE_POINT_IN_TIME).await?;
        let ids = projects_with_member(&mut transaction, user).await?;
        let projects = load_projects(&mut transaction, &ids).await?;
        let tasks = tasks_in(&mut transaction, &ids).await?;
        let mut log = applied_to(&mut transaction, Some(&ids)).await?;
        log.sort_by_key(|applied| applied.submission.at);
        Ok(State::from_parts(projects, tasks, log))
    }

    pub async fn topic_of(&self, user: UserId) -> Result<String, StoreError> {
        let topic =
            sqlx::query_scalar!("SELECT ntfy_topic FROM users WHERE id = $1", user.as_uuid())
                .fetch_one(&self.pool)
                .await?;
        Ok(topic)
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
            SELECT task_id, user_id, last AS "last: Json<Reminded>" FROM reminders_sent
            WHERE task_id = ANY($1)
            "#,
            &uuids(tasks.iter().map(|task| task.id.as_uuid()))
        )
        .fetch_all(&mut *transaction)
        .await?;
        let topics = sqlx::query!("SELECT id, ntfy_topic FROM users WHERE kind = 'person'")
            .fetch_all(&mut *transaction)
            .await?;
        let ids = tasks.iter().map(|task| task.project).collect();
        let projects = load_projects(&mut transaction, &ids).await?;
        Ok(Reminding {
            projects: projects
                .into_iter()
                .map(|project| (project.id, project))
                .collect(),
            tasks,
            topics: topics
                .into_iter()
                .map(|row| (UserId::from(row.id), row.ntfy_topic))
                .collect(),
            sent: sent
                .into_iter()
                .map(|row| {
                    let to = (TaskId::from(row.task_id), UserId::from(row.user_id));
                    (to, row.last.0)
                })
                .collect(),
        })
    }

    pub async fn prepare_sent(
        &self,
        task: TaskId,
        user: UserId,
        last: Reminded,
    ) -> Result<SentReminder, StoreError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!(
            r#"
            INSERT INTO reminders_sent (task_id, user_id, last) VALUES ($1, $2, $3)
            ON CONFLICT (task_id, user_id) DO UPDATE SET last = excluded.last
            "#,
            task.as_uuid(),
            user.as_uuid(),
            Json(last) as _
        )
        .execute(&mut *transaction)
        .await?;
        Ok(SentReminder(transaction))
    }

    pub async fn task_with_project(&self, task: TaskId) -> Result<State, StoreError> {
        let mut connection = self.pool.acquire().await?;
        let tasks = load_tasks(&mut connection, &[task.as_uuid()]).await?;
        let ids = tasks.iter().map(|task| task.project).collect();
        let projects = load_projects(&mut connection, &ids).await?;
        Ok(State::from_parts(projects, tasks, Vec::new()))
    }
}

impl SentReminder {
    pub async fn save(self) -> Result<(), StoreError> {
        Ok(self.0.commit().await?)
    }
}

async fn apply_one(
    transaction: &mut PgConnection,
    submission: &Submission,
) -> Result<Attempt<Outcome>, sqlx::Error> {
    let mut references = submission.action.references();
    if let Some(target) = references.undoes {
        for applied in load_applied(&mut *transaction, &[target]).await? {
            let undone = applied.outcome.references();
            references.projects.extend(undone.projects);
            references.tasks.extend(undone.tasks);
        }
    }
    let task_ids = uuids(references.tasks.iter().map(|id| id.as_uuid()));
    references
        .projects
        .extend(projects_holding(&mut *transaction, &task_ids).await?);

    let projects = lock_projects(&mut *transaction, &references.projects).await?;
    let tasks = load_tasks(&mut *transaction, &task_ids).await?;
    if tasks
        .iter()
        .any(|task| !references.projects.contains(&task.project))
    {
        return Ok(Attempt::TaskMovedMeanwhile);
    }
    let ids: Vec<_> = [Some(submission.id), references.undoes]
        .into_iter()
        .flatten()
        .collect();
    let log = load_applied(&mut *transaction, &ids).await?;
    let is_resend = log
        .iter()
        .any(|applied| applied.submission.id == submission.id);

    let stored = Stored {
        projects: projects.iter().map(|project| project.id).collect(),
        tasks: tasks.iter().map(|task| task.id).collect(),
    };
    let mut state = State::from_parts(projects, tasks, log);
    let result = state.apply(submission.clone());
    if let (Ok(outcome), false) = (&result, is_resend) {
        if let Action::SetMember { user, .. } = &submission.action
            && !user_exists(&mut *transaction, *user).await?
        {
            return Ok(Attempt::Settled(Err(Refusal::UnknownPerson)));
        }
        record_action(&mut *transaction, submission, outcome).await?;
        for write in state.writes_for(outcome) {
            save(&mut *transaction, write, &stored).await?;
        }
        advance_sequences(&mut *transaction, outcome).await?;
    }
    Ok(Attempt::Settled(result))
}

async fn user_exists(connection: &mut PgConnection, user: UserId) -> Result<bool, sqlx::Error> {
    let found = sqlx::query_scalar!("SELECT id FROM users WHERE id = $1", user.as_uuid())
        .fetch_optional(connection)
        .await?;
    Ok(found.is_some())
}

fn kind_name(kind: UserKind) -> &'static str {
    match kind {
        UserKind::Person => "person",
        UserKind::Script => "script",
    }
}

async fn projects_holding(
    connection: &mut PgConnection,
    tasks: &[Uuid],
) -> Result<Vec<ProjectId>, sqlx::Error> {
    let ids = sqlx::query_scalar!(
        "SELECT DISTINCT project_id FROM tasks WHERE id = ANY($1)",
        tasks
    )
    .fetch_all(connection)
    .await?;
    Ok(ids.into_iter().map(ProjectId::from).collect())
}

async fn lock_projects(
    connection: &mut PgConnection,
    ids: &BTreeSet<ProjectId>,
) -> Result<Vec<Project>, sqlx::Error> {
    sqlx::query!(
        "SELECT id FROM projects WHERE id = ANY($1) ORDER BY id FOR UPDATE",
        &uuids(ids.iter().map(|id| id.as_uuid()))
    )
    .fetch_all(&mut *connection)
    .await?;
    load_projects(connection, ids).await
}

async fn load_projects(
    connection: &mut PgConnection,
    ids: &BTreeSet<ProjectId>,
) -> Result<Vec<Project>, sqlx::Error> {
    let ids = uuids(ids.iter().map(|id| id.as_uuid()));
    let rows = sqlx::query!(
        r#"
        SELECT projects.id, name, archived, board AS "board: Json<Board>",
            reminders AS "reminders: Json<ReminderSettings>", user_id, role
        FROM projects JOIN members ON members.project_id = projects.id
        WHERE projects.id = ANY($1)
        "#,
        &ids
    )
    .fetch_all(connection)
    .await?;
    let mut projects = BTreeMap::new();
    for row in rows {
        let name = Title::new(&row.name).map_err(|error| sqlx::Error::Decode(error.into()))?;
        let (_, _, _, _, members) = projects
            .entry(row.id)
            .or_insert_with(|| (name, row.archived, row.board.0, row.reminders.0, Vec::new()));
        members.push((UserId::from(row.user_id), role_from(&row.role)?));
    }
    Ok(projects
        .into_iter()
        .map(|(id, (name, archived, board, reminders, members))| {
            Project::from_parts(
                ProjectId::from(id),
                name,
                archived,
                members,
                board,
                reminders,
            )
        })
        .collect())
}

async fn load_tasks(connection: &mut PgConnection, ids: &[Uuid]) -> Result<Vec<Task>, sqlx::Error> {
    let bodies = sqlx::query_scalar!(
        r#"SELECT body AS "body: Json<Task>" FROM tasks WHERE id = ANY($1)"#,
        ids
    )
    .fetch_all(connection)
    .await?;
    Ok(bodies.into_iter().map(|Json(task)| task).collect())
}

async fn projects_with_member(
    connection: &mut PgConnection,
    user: UserId,
) -> Result<BTreeSet<ProjectId>, sqlx::Error> {
    let ids = sqlx::query_scalar!(
        "SELECT project_id FROM members WHERE user_id = $1",
        user.as_uuid()
    )
    .fetch_all(connection)
    .await?;
    Ok(ids.into_iter().map(ProjectId::from).collect())
}

async fn tasks_in(
    connection: &mut PgConnection,
    projects: &BTreeSet<ProjectId>,
) -> Result<Vec<Task>, sqlx::Error> {
    let bodies = sqlx::query_scalar!(
        r#"SELECT body AS "body: Json<Task>" FROM tasks WHERE project_id = ANY($1)"#,
        &uuids(projects.iter().map(|id| id.as_uuid()))
    )
    .fetch_all(connection)
    .await?;
    Ok(bodies.into_iter().map(|Json(task)| task).collect())
}

async fn sequences_of(
    connection: &mut PgConnection,
    projects: &BTreeSet<ProjectId>,
) -> Result<BTreeMap<ProjectId, i64>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT id, sequence FROM projects WHERE id = ANY($1)",
        &uuids(projects.iter().map(|id| id.as_uuid()))
    )
    .fetch_all(connection)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (ProjectId::from(row.id), row.sequence))
        .collect())
}

async fn tasks_changed_since(
    connection: &mut PgConnection,
    project: ProjectId,
    cursor: i64,
) -> Result<BTreeSet<TaskId>, sqlx::Error> {
    let ids = sqlx::query_scalar!(
        "SELECT task_id FROM task_sequences WHERE project_id = $1 AND sequence > $2",
        project.as_uuid(),
        cursor
    )
    .fetch_all(connection)
    .await?;
    Ok(ids.into_iter().map(TaskId::from).collect())
}

async fn advance_sequences(
    connection: &mut PgConnection,
    outcome: &Outcome,
) -> Result<(), sqlx::Error> {
    let projects = uuids(outcome.references().projects.iter().map(|id| id.as_uuid()));
    sqlx::query!(
        "UPDATE projects SET sequence = sequence + 1 WHERE id = ANY($1)",
        &projects
    )
    .execute(&mut *connection)
    .await?;
    let (projects, tasks): (Vec<Uuid>, Vec<Uuid>) = outcome
        .touched_tasks()
        .into_iter()
        .map(|(project, task)| (project.as_uuid(), task.as_uuid()))
        .unzip();
    sqlx::query!(
        r#"
        INSERT INTO task_sequences (project_id, task_id, sequence)
        SELECT projects.id, touched.task_id, projects.sequence
        FROM unnest($1::uuid[], $2::uuid[]) AS touched (project_id, task_id)
        JOIN projects ON projects.id = touched.project_id
        ON CONFLICT (project_id, task_id) DO UPDATE SET sequence = excluded.sequence
        "#,
        &projects,
        &tasks
    )
    .execute(connection)
    .await?;
    Ok(())
}

async fn load_applied(
    connection: &mut PgConnection,
    ids: &[ActionId],
) -> Result<Vec<Applied>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT
            submission AS "submission: Json<Submission>",
            outcome AS "outcome: Json<Outcome>",
            undone
        FROM actions WHERE id = ANY($1)
        "#,
        &uuids(ids.iter().map(|id| id.as_uuid()))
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

async fn record_action(
    connection: &mut PgConnection,
    submission: &Submission,
    outcome: &Outcome,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO actions (id, submission, outcome) VALUES ($1, $2, $3)",
        submission.id.as_uuid(),
        Json(submission) as _,
        Json(outcome) as _
    )
    .execute(&mut *connection)
    .await?;
    if let Action::Undo { action } = &submission.action {
        sqlx::query!(
            "UPDATE actions SET undone = true WHERE id = $1",
            action.as_uuid()
        )
        .execute(connection)
        .await?;
    }
    Ok(())
}

async fn save(
    connection: &mut PgConnection,
    write: Write<'_>,
    stored: &Stored,
) -> Result<(), sqlx::Error> {
    match write {
        Write::SaveProject(project) => {
            let id = project.id.as_uuid();
            let name = project.name.as_str();
            if stored.projects.contains(&project.id) {
                sqlx::query!(
                    "UPDATE projects SET name = $2, archived = $3, board = $4, reminders = $5 WHERE id = $1",
                    id,
                    name,
                    project.archived,
                    Json(&project.board) as _,
                    Json(&project.reminders) as _
                )
                .execute(&mut *connection)
                .await?;
            } else {
                sqlx::query!(
                    "INSERT INTO projects (id, name, archived, board, reminders) VALUES ($1, $2, $3, $4, $5)",
                    id,
                    name,
                    project.archived,
                    Json(&project.board) as _,
                    Json(&project.reminders) as _
                )
                .execute(&mut *connection)
                .await?;
            }
            save_members(connection, project).await
        }
        Write::SaveTask(task) if stored.tasks.contains(&task.id) => {
            sqlx::query!(
                "UPDATE tasks SET body = $2 WHERE id = $1",
                task.id.as_uuid(),
                Json(task) as _
            )
            .execute(connection)
            .await?;
            Ok(())
        }
        Write::SaveTask(task) => {
            sqlx::query!(
                "INSERT INTO tasks (id, body) VALUES ($1, $2)",
                task.id.as_uuid(),
                Json(task) as _
            )
            .execute(connection)
            .await?;
            Ok(())
        }
        Write::RemoveTask(id) => {
            sqlx::query!("DELETE FROM tasks WHERE id = $1", id.as_uuid())
                .execute(connection)
                .await?;
            Ok(())
        }
    }
}

async fn save_members(connection: &mut PgConnection, project: &Project) -> Result<(), sqlx::Error> {
    let id = project.id.as_uuid();
    sqlx::query!("DELETE FROM members WHERE project_id = $1", id)
        .execute(&mut *connection)
        .await?;
    let (users, roles): (Vec<Uuid>, Vec<String>) = project
        .members()
        .map(|(user, role)| (user.as_uuid(), role_name(role).to_owned()))
        .unzip();
    sqlx::query!(
        r#"
        INSERT INTO members (project_id, user_id, role)
        SELECT $1, * FROM unnest($2::uuid[], $3::text[])
        "#,
        id,
        &users,
        &roles
    )
    .execute(connection)
    .await?;
    Ok(())
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Viewer => "viewer",
        Role::Editor => "editor",
        Role::Owner => "owner",
    }
}

fn role_from(name: &str) -> Result<Role, sqlx::Error> {
    [Role::Viewer, Role::Editor, Role::Owner]
        .into_iter()
        .find(|role| role_name(*role) == name)
        .ok_or_else(|| sqlx::Error::Decode(format!("unknown role {name}").into()))
}

fn uuids(ids: impl Iterator<Item = Uuid>) -> Vec<Uuid> {
    ids.collect()
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(sqlx::error::DatabaseError::is_unique_violation)
}

impl From<sqlx::Error> for StoreError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(f),
            Self::Busy => f.write_str("too many changes at once"),
            Self::Database(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for StoreError {}
