#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use common::{app::App, logs::everything_logged, *};
use serde_json::{Value, json};
use sqlx::PgPool;

const FASTMAIL: u128 = 0x700;
const PHONE: u128 = 0x701;
const ENOUGH_TO_MAKE_ONE: &str = "sysler:read sysler:write sysler:calendar";

async fn make(api: &Api, user: u128, id: u128, name: &str) -> Reply {
    let new = json!({"id": uuid(id), "name": name});
    api.call(user, Method::POST, "/v1/app-passwords", Some(new))
        .await
}

async fn remove(api: &Api, user: u128, id: u128) -> StatusCode {
    let path = format!("/v1/app-passwords/{}", uuid(id));
    api.call(user, Method::DELETE, &path, None).await.status
}

async fn list(api: &Api, user: u128) -> Vec<Value> {
    let reply = api.get(user, "/v1/app-passwords").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body.as_array().unwrap().clone()
}

async fn opens(api: &Api, app: &App) -> StatusCode {
    app.get(api, "/dav/").await.status
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_password_opens_the_calendars_and_nothing_else(pool: PgPool) {
    let api = shared_home(pool).await;
    let app = App::of(&make(&api, ALLAN, FASTMAIL, "Fastmail").await);
    assert_eq!(opens(&api, &app).await, StatusCode::OK);
    for path in ["/v1/me", "/v1/projects", "/v1/export", "/v1/app-passwords"] {
        assert_eq!(app.get(&api, path).await.status, StatusCode::UNAUTHORIZED);
        let as_token = api.get_with(&app.password, path).await;
        assert_eq!(as_token.status, StatusCode::UNAUTHORIZED);
    }
    let mcp = Request::post("/mcp")
        .header("host", "localhost:8080")
        .header("authorization", app.header())
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(Body::from(
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}}).to_string(),
        ))
        .unwrap();
    assert_eq!(api.send(mcp).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_sign_in_token_does_not_open_the_calendars_for_apps(pool: PgPool) {
    let api = Api::new(pool).await;
    let reply = api.get(ALLAN, "/dav/").await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let asks_for = reply.headers["www-authenticate"].to_str().unwrap();
    assert!(asks_for.starts_with("Basic "), "{asks_for}");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_password_is_shown_once_and_never_stored_or_logged(pool: PgPool) {
    let logged = everything_logged();
    let api = Api::new(pool.clone()).await;
    let app = App::of(&make(&api, ALLAN, FASTMAIL, "Fastmail").await);
    assert_eq!(opens(&api, &app).await, StatusCode::OK);
    let bare = app.password.replace('-', "");
    let shown = json!(list(&api, ALLAN).await).to_string();
    let row: String = sqlx::query_scalar("SELECT app_passwords::text FROM app_passwords")
        .fetch_one(&pool)
        .await
        .unwrap();
    let logged = logged.text();
    assert!(logged.contains("INSERT INTO app_passwords"));
    let secrets = [&app.password, &bare, &app.header()];
    for (place, text) in [("list", &shown), ("database", &row), ("log", &logged)] {
        assert!(
            secrets.iter().all(|secret| !text.contains(*secret)),
            "in the {place}"
        );
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn making_one_needs_every_permission_it_gives(pool: PgPool) {
    let api = Api::new(pool).await;
    let try_with = async |scope: &str| {
        let mut claims = api.issuer.claims(&uuid(ALLAN));
        claims["scope"] = json!(scope);
        let token = api.issuer.token(&claims);
        let new = json!({"id": uuid(FASTMAIL), "name": "Fastmail"});
        let path = "/v1/app-passwords";
        api.call_with(&token, Method::POST, path, Some(new))
            .await
            .status
    };
    for scope in [
        "sysler:calendar",
        "sysler:read sysler:write",
        "sysler:read sysler:calendar",
        "sysler:write sysler:calendar",
    ] {
        assert_eq!(try_with(scope).await, StatusCode::FORBIDDEN, "{scope}");
    }
    assert_eq!(try_with(ENOUGH_TO_MAKE_ONE).await, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn removing_one_stops_that_app_at_once_and_no_other(pool: PgPool) {
    let api = Api::new(pool).await;
    let fastmail = App::of(&make(&api, ALLAN, FASTMAIL, "Fastmail").await);
    let phone = App::of(&make(&api, ALLAN, PHONE, "Phone").await);
    assert_eq!(opens(&api, &fastmail).await, StatusCode::OK);
    assert_eq!(remove(&api, ALLAN, FASTMAIL).await, StatusCode::NO_CONTENT);
    assert_eq!(opens(&api, &fastmail).await, StatusCode::UNAUTHORIZED);
    assert_eq!(opens(&api, &phone).await, StatusCode::OK);
    assert_eq!(remove(&api, ALLAN, FASTMAIL).await, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn nobody_sees_or_removes_the_app_passwords_of_somebody_else(pool: PgPool) {
    let api = Api::new(pool).await;
    let app = App::of(&make(&api, ALLAN, FASTMAIL, "Fastmail").await);
    assert_eq!(list(&api, PARTNER).await, [Value::Null; 0]);
    assert_eq!(remove(&api, PARTNER, FASTMAIL).await, StatusCode::NOT_FOUND);
    let taken = make(&api, PARTNER, FASTMAIL, "Mine").await;
    assert_eq!(taken.status, StatusCode::CONFLICT, "{}", taken.body);
    assert_eq!(opens(&api, &app).await, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_list_says_when_each_app_was_last_used(pool: PgPool) {
    let api = Api::new(pool).await;
    let app = App::of(&make(&api, ALLAN, FASTMAIL, "Fastmail").await);
    let before = list(&api, ALLAN).await;
    assert_eq!(before[0]["name"], "Fastmail");
    assert_eq!(before[0]["username"], app.username.as_str());
    assert_eq!(before[0]["last_used_on"], Value::Null);
    opens(&api, &app).await;
    let after = list(&api, ALLAN).await;
    assert_eq!(after[0]["last_used_on"], after[0]["made_on"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn ten_wrong_tries_in_a_row_must_wait_but_the_right_password_always_opens(pool: PgPool) {
    let api = Api::new(pool).await;
    let app = App::of(&make(&api, ALLAN, FASTMAIL, "Fastmail").await);
    let phone = App::of(&make(&api, ALLAN, PHONE, "Phone").await);
    let wrong = App {
        password: phone.password.clone(),
        ..app.clone()
    };
    for _ in 0..9 {
        assert_eq!(opens(&api, &wrong).await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(opens(&api, &app).await, StatusCode::OK);
    for _ in 0..10 {
        assert_eq!(opens(&api, &wrong).await, StatusCode::UNAUTHORIZED);
    }
    let reply = wrong.get(&api, "/dav/").await;
    assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(reply.headers.contains_key("retry-after"));
    assert_eq!(opens(&api, &phone).await, StatusCode::OK);
    assert_eq!(opens(&api, &app).await, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_password_typed_by_hand_may_lack_its_dashes(pool: PgPool) {
    let api = Api::new(pool).await;
    let app = App::of(&make(&api, ALLAN, FASTMAIL, "Fastmail").await);
    for password in [
        app.password.replace('-', ""),
        app.password.replace('-', " "),
        app.password.to_uppercase(),
    ] {
        let typed = App {
            password,
            ..app.clone()
        };
        assert_eq!(opens(&api, &typed).await, StatusCode::OK);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn unreadable_sign_ins_are_refused(pool: PgPool) {
    let api = Api::new(pool).await;
    for header in [
        "Basic",
        "Basic ",
        "Basic !!!!",
        "Basic YWJj",
        "Basic /////w==",
        "Basic Og==",
        "Basic ADp4",
        "Basic c3lzbGVyLQA6eA==",
    ] {
        let request = Request::get("/dav/")
            .header("authorization", header)
            .body(Body::empty())
            .unwrap();
        let reply = api.send(request).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{header}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_person_can_have_twenty_app_passwords(pool: PgPool) {
    let api = Api::new(pool).await;
    for number in 0..20 {
        let made = make(&api, ALLAN, FASTMAIL + number, "App").await;
        assert_eq!(made.status, StatusCode::OK, "{}", made.body);
    }
    let one_more = make(&api, ALLAN, FASTMAIL + 20, "App").await;
    assert_eq!(one_more.status, StatusCode::BAD_REQUEST);
    let theirs = make(&api, PARTNER, FASTMAIL + 21, "App").await;
    assert_eq!(theirs.status, StatusCode::OK);
}
