#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::http::{Method, StatusCode};
use common::{actions::GARDEN, *};
use serde_json::{Value, json};
use sqlx::PgPool;

const KITCHEN: u128 = 0x700;

async fn quick_add(api: &Api, user: u128, body: Value) -> Reply {
    api.call(user, Method::POST, "/v1/quick-add", Some(body))
        .await
}

fn line(text: &str) -> Value {
    json!({"text": text, "zone": "Europe/Copenhagen", "project": uuid(HOME)})
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_proposal_can_be_submitted_as_ordinary_actions(pool: PgPool) {
    let api = shared_home(pool).await;
    let label = json!({"type": "add_label", "project": uuid(HOME), "label": uuid(KITCHEN), "name": "Køkken"});
    api.must(ALLAN, 50, label).await;
    let text = "skift filter hver 3. måned d. 1/2/2027 kl. 8 !høj #køkken #nyt";
    let reply = quick_add(&api, ALLAN, line(text)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let proposal = reply.body;
    assert_eq!(proposal["title"], "skift filter");
    assert_eq!(
        proposal["labels"],
        json!([{"name": "køkken", "id": uuid(KITCHEN)}, {"name": "nyt", "id": null}])
    );

    let task = uuid(0x900);
    for (id, action) in (60..).zip([
        create_task(HOME, 0x900, proposal["title"].as_str().unwrap()),
        json!({"type": "set_due", "task": task, "due": {"seen": null, "to": proposal["due"]}, "applies_to": "this_occurrence"}),
        json!({"type": "set_repeat", "task": task, "repeat": {"seen": null, "to": proposal["repeat"]}}),
        json!({"type": "set_priority", "task": task, "priority": {"seen": "normal", "to": proposal["priority"]}}),
        json!({"type": "set_label", "task": task, "label": proposal["labels"][0]["id"], "on": true}),
    ]) {
        api.must(ALLAN, id, action).await;
    }
    let saved = api.get(ALLAN, &format!("/v1/tasks/{task}")).await.body;
    assert_eq!(saved["due"]["date"], "2027-02-01");
    assert_eq!(saved["due"]["time"], "08:00:00");
    assert_eq!(saved["repeat"]["rule"]["every"], 3);
    assert_eq!(saved["priority"], "high");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn quick_add_saves_nothing(pool: PgPool) {
    let api = shared_home(pool).await;
    let path = format!("/v1/projects/{}/sync", uuid(HOME));
    let before = api.get(ALLAN, &path).await.body;
    quick_add(&api, ALLAN, line("bins every monday #new")).await;
    assert_eq!(api.get(ALLAN, &path).await.body, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_hidden_project_looks_like_one_that_does_not_exist(pool: PgPool) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 50, create_project(GARDEN, "Surprise"))
        .await;
    let mut hidden = line("bins #home");
    hidden["project"] = json!(uuid(GARDEN));
    let mut missing = hidden.clone();
    missing["project"] = json!(uuid(0xdead));
    let hidden = quick_add(&api, PARTNER, hidden).await;
    let missing = quick_add(&api, PARTNER, missing).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    assert_eq!(hidden.body, missing.body);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn quick_add_refuses_an_empty_or_endless_line(pool: PgPool) {
    let api = shared_home(pool).await;
    for text in [" ", &"a ".repeat(300)] {
        let reply = quick_add(&api, ALLAN, line(text)).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}
