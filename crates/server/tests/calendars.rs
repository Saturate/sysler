#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::http::{Method, StatusCode};
use common::{logs::everything_logged, *};
use domain::{CalendarId, UserId};
use serde_json::{Value, json};
use server::{CalendarKey, CalendarLink};
use sqlx::PgPool;
use uuid::Uuid;

const WORK: u128 = 0x400;
const FAMILY: u128 = 0x401;
const SECRET: &str = "do-not-show-me";
const LINK: &str = "https://calendar.example.test/do-not-show-me/calendar.ics";
const ALL_PERMISSIONS: &str = "sysler:read sysler:write sysler:share sysler:calendar";

fn new_calendar(id: u128, name: &str) -> Value {
    json!({"id": uuid(id), "name": name, "link": LINK})
}

fn path(id: u128) -> String {
    format!("/v1/calendars/{}", uuid(id))
}

async fn add(api: &Api, user: u128, calendar: Value) -> Reply {
    api.call(user, Method::POST, "/v1/calendars", Some(calendar))
        .await
}

async fn change(api: &Api, user: u128, id: u128, change: Value) -> Reply {
    api.call(user, Method::PATCH, &path(id), Some(change)).await
}

async fn remove(api: &Api, user: u128, id: u128) -> Reply {
    api.call(user, Method::DELETE, &path(id), None).await
}

async fn names(api: &Api, user: u128) -> Vec<String> {
    let reply = api.get(user, "/v1/calendars").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let calendars = reply.body.as_array().unwrap().clone();
    calendars
        .iter()
        .map(|calendar| calendar["name"].as_str().unwrap().to_owned())
        .collect()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_calendar_is_private_until_its_owner_shares_it(pool: PgPool) {
    let api = Api::new(pool).await;
    let added = add(&api, ALLAN, new_calendar(WORK, "Work")).await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.body);
    assert_eq!(added.body["owner"], uuid(ALLAN));
    assert_eq!(added.body["shared"], false);
    assert_eq!(names(&api, ALLAN).await, ["Work"]);
    assert_eq!(names(&api, PARTNER).await, [""; 0]);

    let shared = change(&api, ALLAN, WORK, json!({"shared": true})).await;
    assert_eq!(shared.body["shared"], true);
    assert_eq!(names(&api, PARTNER).await, ["Work"]);

    change(&api, ALLAN, WORK, json!({"shared": false})).await;
    assert_eq!(names(&api, PARTNER).await, [""; 0]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn only_its_owner_can_change_or_remove_a_calendar(pool: PgPool) {
    let api = Api::new(pool).await;
    add(&api, ALLAN, new_calendar(WORK, "Work")).await;
    for (shared, expected) in [
        (false, StatusCode::NOT_FOUND),
        (true, StatusCode::FORBIDDEN),
    ] {
        change(&api, ALLAN, WORK, json!({"shared": shared})).await;
        for attempt in [
            json!({"name": "Mine"}),
            json!({"shared": false}),
            json!({"link": "https://other.example.test/"}),
        ] {
            let reply = change(&api, PARTNER, WORK, attempt).await;
            assert_eq!(reply.status, expected, "{}", reply.body);
        }
        assert_eq!(remove(&api, PARTNER, WORK).await.status, expected);
    }
    assert_eq!(names(&api, ALLAN).await, ["Work"]);
    assert_eq!(
        change(&api, ALLAN, FAMILY, json!({"name": "Family"}))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_link_never_leaves_the_server_and_is_unreadable_in_the_database(pool: PgPool) {
    let logged = everything_logged();
    let api = Api::new(pool.clone()).await;
    let replies = [
        add(&api, ALLAN, new_calendar(WORK, "Work")).await,
        change(&api, ALLAN, WORK, json!({"link": LINK, "shared": true})).await,
        api.get(ALLAN, "/v1/calendars").await,
        api.get(PARTNER, "/v1/calendars").await,
    ];
    for reply in replies {
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert!(!reply.body.to_string().contains("example.test"));
    }
    let (row, sealed): (String, Vec<u8>) =
        sqlx::query_as("SELECT calendars::text, sealed_link FROM calendars")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!row.contains(SECRET));
    assert!(!String::from_utf8_lossy(&sealed).contains(SECRET));
    let logged = logged.text();
    assert!(logged.contains("INSERT INTO calendars"));
    assert!(!logged.contains(SECRET));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn removing_a_calendar_removes_its_link_for_good(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    add(&api, ALLAN, new_calendar(WORK, "Work")).await;
    assert_eq!(
        remove(&api, ALLAN, WORK).await.status,
        StatusCode::NO_CONTENT
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM calendars")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
    assert_eq!(
        remove(&api, ALLAN, WORK).await.status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_resent_calendar_is_added_once_and_an_id_is_never_taken_over(pool: PgPool) {
    let api = Api::new(pool).await;
    add(&api, ALLAN, new_calendar(WORK, "Work")).await;
    change(&api, ALLAN, WORK, json!({"name": "Office"})).await;
    let resent = add(&api, ALLAN, new_calendar(WORK, "Work")).await;
    assert_eq!(resent.status, StatusCode::OK);
    assert_eq!(resent.body["name"], "Office");

    let other = json!({"id": uuid(WORK), "name": "Work", "link": "https://other.example.test/"});
    assert_eq!(add(&api, ALLAN, other).await.status, StatusCode::CONFLICT);
    let taken = add(&api, PARTNER, new_calendar(WORK, "Work")).await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert_eq!(names(&api, ALLAN).await, ["Office"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn calendars_need_their_own_permission_and_showing_one_to_others_needs_share(pool: PgPool) {
    let api = Api::new(pool).await;
    add(&api, ALLAN, new_calendar(WORK, "Work")).await;
    let attempt = async |scope: &str, method: Method, path: &str, body: Option<Value>| {
        let mut claims = api.issuer.claims(&uuid(ALLAN));
        claims["scope"] = json!(scope);
        let reply = api
            .call_with(&api.issuer.token(&claims), method, path, body)
            .await;
        (reply.status, reply.body["message"].to_string())
    };
    let everything_else = "sysler:read sysler:write sysler:share";
    for (method, path, body) in [
        (Method::GET, "/v1/calendars", None),
        (
            Method::POST,
            "/v1/calendars",
            Some(new_calendar(FAMILY, "F")),
        ),
        (Method::PATCH, &path(WORK), Some(json!({"name": "W"}))),
        (Method::DELETE, &path(WORK), None),
    ] {
        let (status, message) = attempt(everything_else, method, path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(message.contains("sysler:calendar"), "{message}");
    }

    let mut shared_at_once = new_calendar(FAMILY, "Family");
    shared_at_once["shared"] = json!(true);
    let sharing = [
        (Method::POST, "/v1/calendars".to_owned(), shared_at_once),
        (Method::PATCH, path(WORK), json!({"shared": true})),
    ];
    for (method, path, body) in sharing.clone() {
        let (status, message) = attempt("sysler:calendar", method, &path, Some(body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(message.contains("sysler:share"), "{message}");
    }
    assert_eq!(names(&api, PARTNER).await, [""; 0]);
    for (method, path, body) in sharing {
        let (status, message) = attempt(ALL_PERMISSIONS, method, &path, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{message}");
    }

    for (change, expected) in [
        (
            json!({"link": "https://other.example.test/"}),
            StatusCode::FORBIDDEN,
        ),
        (json!({"name": "Office"}), StatusCode::OK),
        (json!({"shared": false}), StatusCode::OK),
        (
            json!({"link": "https://other.example.test/"}),
            StatusCode::OK,
        ),
    ] {
        let (status, _) = attempt(
            "sysler:calendar",
            Method::PATCH,
            &path(WORK),
            Some(change.clone()),
        )
        .await;
        assert_eq!(status, expected, "{change}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_link_that_cannot_be_a_calendar_is_refused_without_repeating_it(pool: PgPool) {
    let api = Api::new(pool).await;
    let too_long = format!("https://calendar.example.test/{}", "x".repeat(3000));
    for link in [
        "",
        "do-not-show-me",
        "http://calendar.example.test/do-not-show-me",
        "file:///do-not-show-me",
        "https://me:do-not-show-me@calendar.example.test/",
        &too_long,
    ] {
        let calendar = json!({"id": uuid(WORK), "name": "Work", "link": link});
        let reply = add(&api, ALLAN, calendar).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{link}");
        assert!(!reply.body.to_string().contains(SECRET), "{}", reply.body);
    }
    let from_outlook =
        json!({"id": uuid(WORK), "name": "Work", "link": " webcal://outlook.example.test/a.ics "});
    assert_eq!(add(&api, ALLAN, from_outlook).await.status, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn one_person_can_have_twenty_calendars(pool: PgPool) {
    let api = Api::new(pool).await;
    for number in 0..20 {
        let reply = add(&api, ALLAN, new_calendar(WORK + number, "Work")).await;
        assert_eq!(reply.status, StatusCode::OK);
    }
    let one_more = add(&api, ALLAN, new_calendar(WORK + 20, "Work")).await;
    assert_eq!(one_more.status, StatusCode::BAD_REQUEST);
    let resent = add(&api, ALLAN, new_calendar(WORK, "Work")).await;
    assert_eq!(resent.status, StatusCode::OK);
    let partners = add(&api, PARTNER, new_calendar(FAMILY + 100, "Family")).await;
    assert_eq!(partners.status, StatusCode::OK);
}

#[test]
fn a_sealed_link_opens_only_with_its_key_for_its_own_calendar_and_owner() {
    let key = CalendarKey::new(&"a1".repeat(32)).unwrap();
    let other_key = CalendarKey::new(&"a2".repeat(32)).unwrap();
    let link = CalendarLink::new("webcal://calendar.example.test/a.ics").unwrap();
    let id = |n| CalendarId::from(Uuid::from_u128(n));
    let user = |n| UserId::from(Uuid::from_u128(n));
    let sealed = key.seal(&link, id(WORK), user(ALLAN)).unwrap();
    assert_ne!(key.seal(&link, id(WORK), user(ALLAN)).unwrap(), sealed);
    assert_eq!(key.open(&sealed, id(WORK), user(ALLAN)).unwrap(), link);
    assert!(other_key.open(&sealed, id(WORK), user(ALLAN)).is_err());
    assert!(key.open(&sealed, id(FAMILY), user(ALLAN)).is_err());
    assert!(key.open(&sealed, id(WORK), user(PARTNER)).is_err());
    let mut changed = sealed.clone();
    changed[20] ^= 1;
    assert!(key.open(&changed, id(WORK), user(ALLAN)).is_err());
    assert!(key.open(&sealed[..5], id(WORK), user(ALLAN)).is_err());
    assert_eq!(format!("{link:?}"), "CalendarLink");
}

#[test]
fn the_calendar_key_must_be_32_bytes_in_hexadecimal() {
    for key in [
        "",
        "a1",
        &"a1".repeat(31),
        &"a1".repeat(33),
        &"g1".repeat(32),
        &format!("+{}", "a".repeat(63)),
        &format!("{}+{}", "a".repeat(32), "a".repeat(31)),
        &"é".repeat(32),
    ] {
        assert!(CalendarKey::new(key).is_err(), "{key}");
    }
}
