use std::collections::HashMap;

use domain::{Outcome, ProjectId, Submission, TaskId};
use sqlx::PgConnection;

use super::{Store, StoreError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GivenName {
    pub name: String,
    pub uid: String,
}

pub struct UidInUse {
    pub project: ProjectId,
    pub name: String,
}

pub(super) struct Naming<'a> {
    pub project: ProjectId,
    pub task: TaskId,
    pub given: &'a GivenName,
}

impl Store {
    pub async fn names_given_in(
        &self,
        project: ProjectId,
    ) -> Result<HashMap<TaskId, GivenName>, StoreError> {
        let rows = sqlx::query!(
            "SELECT task_id, name, uid FROM names_given_by_apps WHERE project_id = $1",
            project.as_uuid()
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let given = GivenName {
                    name: row.name,
                    uid: row.uid,
                };
                (row.task_id.into(), given)
            })
            .collect())
    }

    pub async fn uses_of_uid(&self, uid: &str) -> Result<Vec<UidInUse>, StoreError> {
        let rows = sqlx::query!(
            "SELECT project_id, name FROM names_given_by_apps WHERE uid = $1",
            uid
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| UidInUse {
                project: row.project_id.into(),
                name: row.name,
            })
            .collect())
    }

    pub async fn add_named(
        &self,
        project: ProjectId,
        task: TaskId,
        given: &GivenName,
        submissions: &[Submission],
    ) -> Result<Vec<Outcome>, StoreError> {
        let naming = Naming {
            project,
            task,
            given,
        };
        self.submit_all(submissions, Some(&naming)).await
    }
}

impl Naming<'_> {
    pub(super) async fn save(&self, connection: &mut PgConnection) -> Result<(), sqlx::Error> {
        sqlx::query!(
            "INSERT INTO names_given_by_apps (project_id, task_id, name, uid) VALUES ($1, $2, $3, $4)",
            self.project.as_uuid(),
            self.task.as_uuid(),
            self.given.name,
            self.given.uid
        )
        .execute(connection)
        .await?;
        Ok(())
    }
}
