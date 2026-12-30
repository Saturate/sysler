#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_task_can_be_created_and_read_back(pool: PgPool) {
    let api = shared_home(pool).await;
    let task = api.task(ALLAN, PLANTS).await;
    assert_eq!(task.status, StatusCode::OK);
    assert_eq!(task.body["title"], "Water plants");
    assert_eq!(task.body["status"], json!({"state": "open"}));
    assert_eq!(api.tasks(PARTNER, HOME).await.len(), 1);

    let projects = api.get(ALLAN, "/v1/projects").await.body;
    assert_eq!(projects[0]["name"], "Home");
    assert_eq!(projects[0]["members"][uuid(PARTNER)], "editor");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn data_survives_a_restart(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    let restarted = Api::with_issuer(pool, api.issuer, eager());
    assert_eq!(restarted.task(ALLAN, PLANTS).await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_hidden_task_and_a_missing_one_get_the_same_reply(pool: PgPool) {
    let api = shared_home(pool).await;
    let missing_task = 0x999;
    let hidden = api.task(STRANGER, PLANTS).await;
    let missing = api.task(STRANGER, missing_task).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    assert_eq!((hidden.status, hidden.body), (missing.status, missing.body));

    let hidden = api.act(STRANGER, 50, complete(PLANTS)).await;
    let missing = api.act(STRANGER, 51, complete(missing_task)).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    assert_eq!((hidden.status, hidden.body), (missing.status, missing.body));

    let tasks_of = |project| format!("/v1/projects/{}/tasks", uuid(project));
    let hidden = api.get(STRANGER, &tasks_of(HOME)).await;
    let missing = api.get(STRANGER, &tasks_of(0x998)).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    assert_eq!(hidden.body, missing.body);
    assert_eq!(api.get(STRANGER, "/v1/projects").await.body, json!([]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_viewer_can_read_but_not_change(pool: PgPool) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 10, share(HOME, STRANGER, "viewer")).await;
    assert_eq!(api.task(STRANGER, PLANTS).await.status, StatusCode::OK);
    let refused = api.act(STRANGER, 11, complete(PLANTS)).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(refused.body["error"], "not_allowed");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_create_resent_many_times_at_once_makes_one_task(pool: PgPool) {
    let api = shared_home(pool).await;
    let send = || {
        let api = api.clone();
        tokio::spawn(async move { api.act(ALLAN, 20, create_task(HOME, 0x201, "Milk")).await })
    };
    let sent: Vec<_> = (0..8).map(|_| send()).collect();
    let mut bodies = Vec::new();
    for reply in sent {
        let reply = reply.await.unwrap();
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        bodies.push(reply.body);
    }
    assert!(bodies.iter().all(|body| *body == bodies[0]));
    assert_eq!(api.tasks(ALLAN, HOME).await.len(), 2);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_project_resent_many_times_at_once_is_made_once(pool: PgPool) {
    let api = Api::new(pool).await;
    let sent: Vec<_> = (0..8)
        .map(|_| {
            let api = api.clone();
            tokio::spawn(async move { api.act(ALLAN, 1, create_project(HOME, "Home")).await })
        })
        .collect();
    for reply in sent {
        let reply = reply.await.unwrap();
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }
    assert_eq!(
        api.get(ALLAN, "/v1/projects")
            .await
            .body
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn two_people_completing_the_same_repeat_at_once_create_one_next_task(pool: PgPool) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 10, set_due(PLANTS, "2026-12-01")).await;
    api.must(ALLAN, 11, repeat_daily(PLANTS)).await;
    let (first, second) = tokio::join!(
        api.act(ALLAN, 12, complete(PLANTS)),
        api.act(PARTNER, 13, complete(PLANTS)),
    );
    assert_eq!(
        (first.status, second.status),
        (StatusCode::OK, StatusCode::OK)
    );
    let tasks = api.tasks(ALLAN, HOME).await;
    let open: Vec<&Value> = tasks
        .iter()
        .filter(|task| task["status"]["state"] == "open")
        .collect();
    assert_eq!(tasks.len(), 2);
    assert_eq!(open.len(), 1);
    assert_eq!(open[0]["due"]["date"], "2026-12-02");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn concurrent_changes_to_different_fields_are_both_kept(pool: PgPool) {
    let api = shared_home(pool).await;
    let (renamed, dated) = tokio::join!(
        api.act(ALLAN, 10, rename(PLANTS, "Water plants", "Water cactus")),
        api.act(PARTNER, 11, set_due(PLANTS, "2027-01-08")),
    );
    assert_eq!(renamed.body["conflicts"], json!([]));
    assert_eq!(dated.body["conflicts"], json!([]));
    let task = api.task(ALLAN, PLANTS).await.body;
    assert_eq!(task["title"], "Water cactus");
    assert_eq!(task["due"]["date"], "2027-01-08");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn moving_the_same_task_two_ways_at_once_leaves_it_in_one_project(pool: PgPool) {
    let api = shared_home(pool).await;
    for (id, project) in [(10, 0x101), (11, 0x102)] {
        api.must(ALLAN, id, create_project(project, "Other")).await;
    }
    let move_to = |project| {
        json!({
            "type": "move_task", "task": uuid(PLANTS),
            "project": {"seen": uuid(HOME), "to": uuid(project)},
        })
    };
    let (one, other) = tokio::join!(
        api.act(ALLAN, 12, move_to(0x101)),
        api.act(ALLAN, 13, move_to(0x102)),
    );
    assert_eq!((one.status, other.status), (StatusCode::OK, StatusCode::OK));
    let count = api.tasks(ALLAN, 0x101).await.len() + api.tasks(ALLAN, 0x102).await.len();
    assert_eq!(count, 1);
    assert_eq!(
        api.task(PARTNER, PLANTS).await.status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_completed_repeat_can_be_undone(pool: PgPool) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 10, set_due(PLANTS, "2026-12-01")).await;
    api.must(ALLAN, 11, repeat_daily(PLANTS)).await;
    let before = api.tasks(ALLAN, HOME).await;
    api.must(ALLAN, 12, complete(PLANTS)).await;
    let undo = json!({"type": "undo", "action": uuid(12)});
    api.must(ALLAN, 13, undo.clone()).await;
    assert_eq!(api.tasks(ALLAN, HOME).await, before);
    let again = api.act(ALLAN, 14, undo).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.body["error"], "nothing_to_undo");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_reused_id_is_refused(pool: PgPool) {
    let api = shared_home(pool).await;
    let action = api.act(ALLAN, 3, create_task(HOME, 0x300, "Other")).await;
    assert_eq!(action.status, StatusCode::CONFLICT);
    assert_eq!(action.body["error"], "action_id_reused");
    let task = api.act(ALLAN, 20, create_task(HOME, PLANTS, "Other")).await;
    assert_eq!(task.status, StatusCode::CONFLICT);
    assert_eq!(task.body["error"], "id_taken");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn bad_input_gets_a_json_error_and_never_a_500(pool: PgPool) {
    let api = shared_home(pool).await;
    let long_title = "x".repeat(501);
    let envelope = |title: &str| {
        json!({"id": uuid(30), "action": create_task(HOME, 0x301, title)}).to_string()
    };
    let bodies = [
        "{".to_owned(),
        "[]".to_owned(),
        json!({"id": "nope", "action": complete(PLANTS)}).to_string(),
        json!({"id": uuid(30), "action": {"type": "drop_table"}}).to_string(),
        envelope(" "),
        envelope("null \0 character"),
        envelope(&long_title),
    ];
    for body in bodies {
        let reply = api.post(ALLAN, body.clone()).await;
        assert!(reply.status.is_client_error(), "{body}: {}", reply.status);
        assert_eq!(reply.body["error"], "invalid_request", "{body}");
    }
    let bad_path = api.get(ALLAN, "/v1/tasks/nope").await;
    assert_eq!(bad_path.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad_path.body["error"], "invalid_request");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_request_that_is_too_big_is_refused(pool: PgPool) {
    let reply = Api::new(pool)
        .await
        .post(ALLAN, "x".repeat(2_000_000))
        .await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn every_data_path_needs_a_signed_in_person(pool: PgPool) {
    let api = shared_home(pool).await;
    let document = api.get(ALLAN, "/openapi.json").await.body;
    let mut checked = 0;
    for (path, methods) in document["paths"].as_object().unwrap() {
        for method in methods.as_object().unwrap().keys() {
            let request = Request::builder()
                .method(method.to_uppercase().as_str())
                .uri(
                    path.replace("{task}", &uuid(PLANTS))
                        .replace("{project}", &uuid(HOME)),
                )
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"id": uuid(40), "action": complete(PLANTS)}).to_string(),
                ))
                .unwrap();
            let reply = api.send(request).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {path}");
            checked += 1;
        }
    }
    assert!(checked >= 6);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_openapi_document_describes_the_actions(pool: PgPool) {
    let document = Api::new(pool).await.get(ALLAN, "/openapi.json").await.body;
    let schemas = &document["components"]["schemas"];
    let actions = schemas["Action"]["oneOf"].as_array().unwrap();
    assert_eq!(actions.len(), 38);
    assert!(document["paths"]["/v1/actions"]["post"].is_object());
    assert_eq!(schemas["Title"]["maxLength"], 500);
    let missing: Vec<String> = references(&document)
        .into_iter()
        .filter(|name| schemas.get(name).is_none())
        .collect();
    assert_eq!(missing, Vec::<String>::new());
}

fn references(value: &Value) -> Vec<String> {
    match value {
        Value::Object(fields) => fields
            .iter()
            .flat_map(|(key, value)| match (key.as_str(), value.as_str()) {
                ("$ref", Some(target)) => {
                    vec![target.replace("#/components/schemas/", "")]
                }
                _ => references(value),
            })
            .collect(),
        Value::Array(items) => items.iter().flat_map(references).collect(),
        _ => Vec::new(),
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_theme_belongs_to_the_person_who_picked_it(pool: PgPool) {
    let api = shared_home(pool).await;
    let pick = async |theme: Value| {
        let choice = Some(json!({"theme": theme}));
        api.call(ALLAN, Method::PATCH, "/v1/me", choice).await
    };
    let before = api.get(ALLAN, "/v1/me").await.body;
    assert_eq!(before["theme"], Value::Null);
    let picked = pick(json!("clementine")).await;
    assert_eq!(picked.status, StatusCode::OK, "{}", picked.body);
    let mine = api.get(ALLAN, "/v1/me").await.body;
    assert_eq!(mine, picked.body);
    assert_eq!(mine["theme"], "clementine");
    assert_eq!(mine["id"], before["id"]);
    let theirs = api.get(PARTNER, "/v1/me").await.body;
    assert_eq!(theirs["theme"], Value::Null);
    assert!(pick(json!("neon")).await.status.is_client_error());
    let nothing = api
        .call(ALLAN, Method::PATCH, "/v1/me", Some(json!({})))
        .await;
    assert!(nothing.status.is_client_error());
    assert_eq!(api.get(ALLAN, "/v1/me").await.body, mine);
    assert_eq!(pick(Value::Null).await.body, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn people_are_shown_by_the_name_they_picked(pool: PgPool) {
    let api = shared_home(pool).await;
    let call_me = async |name: Value| {
        let choice = Some(json!({"name": name}));
        api.call(PARTNER, Method::PUT, "/v1/me/name", choice).await
    };
    let seen_by_allan = async || {
        let people = api.get(ALLAN, "/v1/people").await.body;
        let people = people.as_array().unwrap().clone();
        people
            .into_iter()
            .find(|person| person["id"] == uuid(PARTNER))
            .unwrap()["label"]
            .clone()
    };
    api.get(PARTNER, "/v1/me").await;
    let before = seen_by_allan().await;
    let named = call_me(json!("  Tine ")).await;
    assert_eq!(named.status, StatusCode::OK, "{}", named.body);
    assert_eq!(named.body["label"], "Tine");
    assert_eq!(seen_by_allan().await, "Tine");
    assert_eq!(api.get(PARTNER, "/v1/me").await.body, named.body);
    for unusable in [json!(" "), json!("x".repeat(61)), json!("Ti\nne"), json!(7)] {
        let refused = call_me(unusable).await;
        assert!(refused.status.is_client_error());
        assert_eq!(refused.body["error"], "invalid_request");
    }
    assert_eq!(seen_by_allan().await, "Tine");
    call_me(Value::Null).await;
    assert_eq!(seen_by_allan().await, before);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn picking_a_name_needs_permission_to_write(pool: PgPool) {
    let api = shared_home(pool).await;
    for scope in ["sysler:read", "sysler:share"] {
        let mut claims = api.issuer.claims(&uuid(ALLAN));
        claims["scope"] = json!(scope);
        let token = api.issuer.token(&claims);
        let choice = Some(json!({"name": "Allan"}));
        let refused = api
            .call_with(&token, Method::PUT, "/v1/me/name", choice)
            .await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{scope}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_language_and_a_theme_are_picked_without_changing_each_other(pool: PgPool) {
    let api = shared_home(pool).await;
    let pick = async |choice: Value| api.call(ALLAN, Method::PATCH, "/v1/me", Some(choice)).await;
    let before = api.get(ALLAN, "/v1/me").await.body;
    assert_eq!(before["language"], Value::Null);
    pick(json!({"theme": "clementine"})).await;
    let danish = pick(json!({"language": "da"})).await.body;
    assert_eq!(danish["language"], "da");
    assert_eq!(danish["theme"], "clementine");
    let freesia = pick(json!({"theme": "freesia"})).await.body;
    assert_eq!(freesia["language"], "da");
    let cleared = pick(json!({"language": null})).await.body;
    assert_eq!(cleared["language"], Value::Null);
    assert_eq!(cleared["theme"], "freesia");
    assert!(
        pick(json!({"language": "tlh"}))
            .await
            .status
            .is_client_error()
    );
    let theirs = api.get(PARTNER, "/v1/me").await.body;
    assert_eq!(theirs["language"], Value::Null);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn picking_a_theme_needs_permission_to_write(pool: PgPool) {
    let api = shared_home(pool).await;
    for scope in ["sysler:read", "sysler:share"] {
        let mut claims = api.issuer.claims(&uuid(ALLAN));
        claims["scope"] = json!(scope);
        let token = api.issuer.token(&claims);
        let choice = Some(json!({"theme": "clementine"}));
        let refused = api.call_with(&token, Method::PATCH, "/v1/me", choice).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{scope}");
    }
}
