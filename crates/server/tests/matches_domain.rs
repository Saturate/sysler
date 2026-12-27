#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeSet;

use common::{
    actions::{SOIL, every_kind_of_action},
    *,
};
use domain::{Action, ActionId, Project, ProjectId, State, Submission, Task, UserId};
use jiff::{SignedDuration, Timestamp};
use server::{Store, StoreError};
use sqlx::PgPool;
use uuid::Uuid;

fn contents(state: &State) -> (Vec<Project>, Vec<Task>) {
    let view = state.viewed_by(UserId::from(Uuid::from_u128(ALLAN)));
    let tasks = view.tasks().chain(view.trash()).cloned().collect();
    (view.projects().cloned().collect(), tasks)
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_database_gives_the_same_result_as_the_rules_for_every_action(pool: PgPool) {
    Api::new(pool.clone()).await;
    let store = Store::new(pool);
    let mut rules = State::default();
    let mut actions = every_kind_of_action();
    let kinds: BTreeSet<_> = actions
        .iter()
        .map(|action| action["type"].to_string())
        .collect();
    assert_eq!(kinds.len(), 34);

    let on_a_task_that_is_gone = complete(SOIL);
    actions.push(on_a_task_that_is_gone);

    for (position, action) in (1_u128..).zip(actions) {
        let start: Timestamp = "2026-12-01T10:00:00Z".parse().unwrap();
        let hours = SignedDuration::from_hours(i64::try_from(position).unwrap());
        let submission = Submission {
            id: ActionId::from(Uuid::from_u128(position)),
            actor: UserId::from(Uuid::from_u128(ALLAN)),
            at: start.checked_add(hours).unwrap(),
            action: serde_json::from_value::<Action>(action.clone()).unwrap(),
        };
        let stored = store
            .submit(submission.clone())
            .await
            .map_err(|error| match error {
                StoreError::Refused(refusal) => refusal,
                other => panic!("{action}: {other}"),
            });
        assert_eq!(stored, rules.apply(submission), "{action}");

        let (projects, tasks) = contents(&rules);
        for project in projects {
            let state = store.project_with_tasks(project.id).await.unwrap();
            let here = |task: &&Task| task.project == project.id;
            let expected: Vec<Task> = tasks.iter().filter(here).cloned().collect();
            assert_eq!(
                contents(&state),
                (vec![project.clone()], expected),
                "{action}"
            );
        }
    }
    let home = ProjectId::from(Uuid::from_u128(HOME));
    assert!(
        !contents(&store.project_with_tasks(home).await.unwrap())
            .1
            .is_empty()
    );
}
