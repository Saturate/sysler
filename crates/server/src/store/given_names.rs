use std::collections::{BTreeSet, HashMap};

use domain::{Outcome, ProjectId, Submission, TaskId};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Alongside, Store, StoreError, uuids};

const OWN: &str = "sysler-";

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
}

pub struct NewName<'a> {
    pub project: ProjectId,
    pub task: TaskId,
    pub name: &'a Name,
    pub taken_from: &'a [TaskId],
}

impl Names {
    pub fn of(&self, task: TaskId) -> Name {
        let own = format!("{OWN}{}", task.as_uuid());
        let (file, uid) = match self.given.get(&task) {
            Some(given) => (Some(given.file.clone()), given.uid.clone()),
            None => (None, None),
        };
        Name {
            file: file.unwrap_or_else(|| own.clone()),
            uid: uid.unwrap_or(own),
        }
    }

    pub fn task_called(&self, file: &str) -> Option<TaskId> {
        if let Some(task) = self.by_file.get(file) {
            return Some(*task);
        }
        let task = TaskId::from(id_in_own_name(file)?);
        (self.of(task).file == file).then_some(task)
    }
}

pub fn is_an_own_name(text: &str) -> bool {
    id_in_own_name(text).is_some()
}

fn id_in_own_name(text: &str) -> Option<Uuid> {
    Uuid::try_parse(text.strip_prefix(OWN)?).ok()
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
            let given = Given {
                file: row.name,
                uid: row.uid,
            };
            names.given.insert(task, given);
        }
        Ok(names)
    }

    pub async fn tasks_given_uid(
        &self,
        uid: &str,
        projects: &BTreeSet<ProjectId>,
    ) -> Result<Vec<TaskId>, StoreError> {
        let projects = uuids(projects.iter().map(|project| project.as_uuid()));
        let tasks = sqlx::query_scalar!(
            "SELECT task_id FROM names_given_by_apps WHERE uid = $1 AND project_id = ANY($2)",
            uid,
            &projects
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(tasks.into_iter().map(TaskId::from).collect())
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
