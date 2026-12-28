#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::http::{Method, StatusCode};
use common::{
    calendar_host::{FAMILY, WORK, with_calendars},
    *,
};
use jiff::{Timestamp, tz::TimeZone};
use serde_json::{Value, json};
use sqlx::PgPool;

const TODAY: &str = "/v1/today?zone=Europe/Copenhagen&date=2027-01-05";
const JANUARY: &str = "/v1/events?zone=Europe/Copenhagen&from=2027-01-01&to=2027-01-31";

fn titles(items: &Value) -> Vec<Value> {
    let items = items.as_array().unwrap();
    items.iter().map(|item| item["title"].clone()).collect()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn today_shows_overdue_tasks_tasks_due_and_events_together(pool: PgPool) {
    let api = with_calendars(pool).await;
    api.must(ALLAN, 50, create_task(HOME, 0x300, "Bins")).await;
    api.must(ALLAN, 51, set_due(0x300, "2027-01-04")).await;
    api.must(ALLAN, 52, set_due(PLANTS, "2027-01-05")).await;
    let today = api.get(ALLAN, TODAY).await;
    assert_eq!(today.status, StatusCode::OK, "{}", today.body);
    assert_eq!(today.body["date"], "2027-01-05");
    assert_eq!(titles(&today.body["overdue"]), ["Bins"]);
    assert_eq!(titles(&today.body["due"]), ["Water plants"]);
    let calendars = &today.body["calendar_events"];
    let (doctor, standup) = (&calendars["events"][0], &calendars["events"][1]);
    assert_eq!(standup["title"], "Standup");
    assert_eq!(standup["calendar"], uuid(WORK));
    assert_eq!(
        standup["starts"],
        json!({"date": "2027-01-05", "time": "09:00:00"})
    );
    assert_eq!(doctor["title"], "Doctor");
    assert_eq!(calendars["calendars"].as_array().unwrap().len(), 2);
    assert_eq!(calendars["incomplete"], json!([]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn others_see_only_shared_calendars_and_no_details_of_private_events(pool: PgPool) {
    let api = with_calendars(pool).await;
    for (path, pointer) in [(TODAY, "/calendar_events"), (JANUARY, "")] {
        let seen = api.get(PARTNER, path).await.body;
        let calendars = seen.pointer(pointer).unwrap();
        assert_eq!(titles(&calendars["events"]), [Value::Null], "{path}");
        assert_eq!(calendars["calendars"][0]["id"], uuid(FAMILY));
        assert!(!seen.to_string().contains("Doctor"));
        assert!(!seen.to_string().contains(&uuid(WORK)));
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn without_the_calendar_permission_today_has_tasks_and_no_events(pool: PgPool) {
    let api = with_calendars(pool).await;
    api.must(ALLAN, 50, set_due(PLANTS, "2027-01-05")).await;
    let mut claims = api.issuer.claims(&uuid(ALLAN));
    claims["scope"] = json!("sysler:read");
    let token = api.issuer.token(&claims);
    let today = api.get_with(&token, TODAY).await;
    assert_eq!(titles(&today.body["due"]), ["Water plants"]);
    assert_eq!(today.body["calendar_events"], Value::Null);
    assert_eq!(
        api.get_with(&token, JANUARY).await.status,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_calendar_that_was_never_fetched_is_reported_as_incomplete(pool: PgPool) {
    let api = Api::new(pool).await;
    let link = "https://calendar.example.test/a.ics";
    let calendar = json!({"id": uuid(WORK), "name": "Work", "link": link});
    api.call(ALLAN, Method::POST, "/v1/calendars", Some(calendar))
        .await;
    let events = api.get(ALLAN, JANUARY).await.body;
    assert_eq!(events["events"], json!([]));
    assert_eq!(events["incomplete"], json!([uuid(WORK)]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn today_follows_the_clock_in_the_zone_that_was_asked_for(pool: PgPool) {
    let api = Api::new(pool).await;
    for zone in ["Pacific/Kiritimati", "Pacific/Pago_Pago"] {
        let date = || {
            let zone = TimeZone::get(zone).unwrap();
            zone.to_datetime(Timestamp::now()).date().to_string()
        };
        let before = date();
        let today = api.get(ALLAN, &format!("/v1/today?zone={zone}")).await.body;
        assert!([before, date()].contains(&today["date"].as_str().unwrap().to_owned()));
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_question_without_a_real_zone_or_period_is_refused(pool: PgPool) {
    let api = Api::new(pool).await;
    for path in [
        "/v1/today",
        "/v1/today?zone=Home",
        "/v1/today?zone=Europe/Copenhagen&date=tomorrow",
        "/v1/events?zone=Europe/Copenhagen&from=2027-01-02",
        "/v1/events?zone=Europe/Copenhagen&from=2027-01-02&to=2027-01-01",
        "/v1/events?zone=Europe/Copenhagen&from=2027-01-01&to=2029-01-01",
    ] {
        let reply = api.get(ALLAN, path).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{path}");
    }
}
