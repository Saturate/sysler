#![cfg(not(debug_assertions))]
#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::http::StatusCode;
use common::*;
use sqlx::PgPool;

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_release_build_ignores_the_development_identity(pool: PgPool) {
    let api = Api::new(pool);
    let reply = api.get(ALLAN, "/v1/projects").await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}
