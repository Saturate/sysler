#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::http::StatusCode;
use common::{
    gate::{Gate, HELD},
    *,
};
use sqlx::PgPool;

const THEIRS: u128 = 0x101;
const SHARED_ID: u128 = 0x300;

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn two_people_creating_the_same_task_id_at_once_cannot_overwrite_each_other(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    api.must(STRANGER, 10, create_project(THEIRS, "Theirs"))
        .await;
    let mut gate = Gate::holding_commits_that_mention_held(&pool).await;

    let first = api.clone();
    let first = tokio::spawn(async move {
        first
            .act(ALLAN, 11, create_task(HOME, SHARED_ID, HELD))
            .await
            .status
    });
    assert!(gate.wait_until_blocked(1).await);
    let second = api.clone();
    let second = tokio::spawn(async move {
        second
            .act(STRANGER, 12, create_task(THEIRS, SHARED_ID, "Mine"))
            .await
    });
    assert!(gate.wait_until_blocked(2).await);
    gate.open().await;

    assert_eq!(first.await.unwrap(), StatusCode::OK);
    let second = second.await.unwrap();
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert_eq!(second.body["error"], "id_taken");
    assert_eq!(api.task(ALLAN, SHARED_ID).await.body["title"], HELD);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn two_people_creating_the_same_project_id_at_once_cannot_take_it_over(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let mut gate = Gate::holding_commits_that_mention_held(&pool).await;

    let first = api.clone();
    let first = tokio::spawn(async move {
        first
            .act(ALLAN, 11, create_project(SHARED_ID, HELD))
            .await
            .status
    });
    assert!(gate.wait_until_blocked(1).await);
    let second = api.clone();
    let second = tokio::spawn(async move {
        second
            .act(STRANGER, 12, create_project(SHARED_ID, "Mine"))
            .await
    });
    assert!(gate.wait_until_blocked(2).await);
    gate.open().await;

    assert_eq!(first.await.unwrap(), StatusCode::OK);
    assert_eq!(second.await.unwrap().body["error"], "id_taken");
    assert_eq!(api.get(ALLAN, "/v1/projects").await.body[0]["name"], HELD);
    assert_eq!(
        api.get(STRANGER, "/v1/projects")
            .await
            .body
            .as_array()
            .unwrap()
            .len(),
        0
    );
}
