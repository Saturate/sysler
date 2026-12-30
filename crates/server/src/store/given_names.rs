use std::collections::{HashMap, HashSet};

use domain::{Outcome, ProjectId, Submission, TaskId};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Alongside, Store, StoreError};

const OWN_NAME_WHEN_AN_APP_TOOK_THE_ID: &str = "sysler-";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    pub file: String,
    pub uid: String,
}

struct Given {
    file: String,
    uid: Option<String>,
}

#[derive(Default)]
pub struct Names {
    given: HashMap<TaskId, Given>,
    by_file: HashMap<String, TaskId>,
    uids: HashSet<String>,
}

pub struct UidInUse {
    pub project: ProjectId,
    pub task: TaskId,
}

pub struct NewName<'a> {
    pub project: ProjectId,
    pub task: TaskId,
    pub name: &'a Name,
    pub taken_from: &'a [TaskId],
}

impl Names {
    pub fn of(&self, task: TaskId) -> Name {
        let id = task.as_uuid().to_string();
        let is_taken = self.by_file.contains_key(&id) || self.uids.contains(&id);
        let own = if is_taken {
            format!("{OWN_NAME_WHEN_AN_APP_TOOK_THE_ID}{id}")
        } else {
            id
        };
        match self.given.get(&task) {
            Some(given) => Name {
                file: given.file.clone(),
                uid: given.uid.clone().unwrap_or(own),
            },
            None => Name {
                file: own.clone(),
                uid: own,
            },
        }
    }

    pub fn task_called(&self, file: &str) -> Option<TaskId> {
        if let Some(task) = self.by_file.get(file) {
            return Some(*task);
        }
        let id = file
            .strip_prefix(OWN_NAME_WHEN_AN_APP_TOOK_THE_ID)
            .unwrap_or(file);
        let task = TaskId::from(Uuid::try_parse(id).ok()?);
        (self.of(task).file == file).then_some(task)
    }
}

impl Store {
    pub async fn names_in(&self, project: ProjectId) -> Result<Names, StoreError> {
        let rows = sqlx::query!(
            "SELECT task_id, name, uid FROM names_given_by_apps WHERE project_id = $1",
            project.as_uuid()
        )
        .fetch_all(&self.pool)
        .await?;
        let mut names = Names::default();
        for row in rows {
            let task = TaskId::from(row.task_id);
            names.by_file.insert(row.name.clone(), task);
            names.uids.extend(row.uid.clone());
            let given = Given {
                file: row.name,
                uid: row.uid,
            };
            names.given.insert(task, given);
        }
        Ok(names)
    }

    pub async fn uses_of_uid(&self, uid: &str) -> Result<Vec<UidInUse>, StoreError> {
        let rows = sqlx::query!(
            "SELECT project_id, task_id FROM names_given_by_apps WHERE uid = $1",
            uid
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| UidInUse {
                project: row.project_id.into(),
                task: row.task_id.into(),
            })
            .collect())
    }

    pub async fn add_named(
        &self,
        name: &NewName<'_>,
        submissions: &[Submission],
    ) -> Result<Vec<Outcome>, StoreError> {
        self.submit_all(submissions, &Alongside::Name(name)).await
    }
}

impl NewName<'_> {
    pub(super) async fn save(&self, connection: &mut PgConnection) -> Result<(), sqlx::Error> {
        let project = self.project.as_uuid();
        let taken_from: Vec<Uuid> = self.taken_from.iter().map(|task| task.as_uuid()).collect();
        sqlx::query!(
            "DELETE FROM names_given_by_apps WHERE project_id = $1 AND name = $2 AND task_id = ANY($3)",
            project,
            self.name.file,
            &taken_from
        )
        .execute(&mut *connection)
        .await?;
        sqlx::query!(
            "UPDATE names_given_by_apps SET uid = NULL WHERE project_id = $1 AND uid = $2 AND task_id = ANY($3)",
            project,
            self.name.uid,
            &taken_from
        )
        .execute(&mut *connection)
        .await?;
        sqlx::query!(
            "INSERT INTO names_given_by_apps (project_id, task_id, name, uid) VALUES ($1, $2, $3, $4)",
            project,
            self.task.as_uuid(),
            self.name.file,
            self.name.uid
        )
        .execute(connection)
        .await?;
        Ok(())
    }
}
