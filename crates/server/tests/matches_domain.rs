#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeSet;

use common::*;
use domain::{Action, ActionId, Project, ProjectId, State, Submission, Task, UserId};
use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use server::{Store, StoreError};
use sqlx::PgPool;
use uuid::Uuid;

const GARDEN: u128 = 0x101;
const SOIL: u128 = 0x201;

fn every_kind_of_action() -> Vec<Value> {
    let task = uuid(PLANTS);
    let item = uuid(0x500);
    vec![
        create_project(HOME, "Home"),
        create_project(GARDEN, "Garden"),
        json!({"type": "rename_project", "project": uuid(HOME), "name": {"seen": "Home", "to": "House"}}),
        json!({"type": "archive_project", "project": uuid(GARDEN), "archived": true}),
        share(HOME, PARTNER, "editor"),
        share(HOME, STRANGER, "viewer"),
        json!({"type": "remove_member", "project": uuid(HOME), "user": uuid(STRANGER)}),
        create_task(HOME, PLANTS, "Water plants"),
        create_task(HOME, SOIL, "Buy soil"),
        rename(PLANTS, "Water plants", "Water cactus"),
        json!({"type": "set_priority", "task": task, "priority": {"seen": "normal", "to": "high"}}),
        json!({"type": "edit_notes", "task": task, "based_on": uuid(8), "text": "Twice a week"}),
        json!({"type": "edit_notes", "task": task, "based_on": uuid(8), "text": "Not too much"}),
        json!({"type": "resolve_notes", "task": task, "resolves": [uuid(12), uuid(13)], "text": "Both"}),
        json!({"type": "add_checklist_item", "task": task, "item": item, "text": "Fill can"}),
        json!({"type": "rename_checklist_item", "task": task, "item": item, "text": {"seen": "Fill can", "to": "Fill the can"}}),
        json!({"type": "set_checklist_item_done", "task": task, "item": item, "done": true}),
        set_due(PLANTS, "2026-12-01"),
        repeat_daily(PLANTS),
        complete(PLANTS),
        json!({"type": "undo", "action": uuid(20)}),
        complete(PLANTS),
        json!({"type": "reopen_task", "task": task}),
        json!({"type": "remove_checklist_item", "task": task, "item": item}),
        json!({"type": "delete_task", "task": uuid(SOIL)}),
        json!({"type": "restore_task", "task": uuid(SOIL)}),
        json!({"type": "move_task", "task": uuid(SOIL), "project": {"seen": uuid(HOME), "to": uuid(GARDEN)}}),
        json!({"type": "undo", "action": uuid(27)}),
        json!({"type": "undo", "action": uuid(9)}),
        complete(SOIL),
    ]
}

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
    let actions = every_kind_of_action();
    let kinds: BTreeSet<_> = actions
        .iter()
        .map(|action| action["type"].to_string())
        .collect();
    assert_eq!(kinds.len(), 22);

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
