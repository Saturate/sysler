#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::time::{Duration, Instant};

use axum::http::{Method, StatusCode};
use common::{
    calendar_host::{Answer, CalendarHost, calendar_file},
    logs::everything_logged,
    *,
};
use jiff::Timestamp;
use serde_json::{Value, json};
use server::{CalendarFetcher, CalendarLink, Problem, is_public};
use sqlx::PgPool;
use uuid::Uuid;

const WORK: u128 = 0x400;
const FAMILY: u128 = 0x401;
const MORNING: &str = "2027-01-05T06:00:00Z";
const LARGEST_FILE: usize = 10 * 1024 * 1024;

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn on_host(path: &str) -> String {
    format!("https://calendar.example.test{path}")
}

async fn add(api: &Api, id: u128, link: &str) {
    let calendar = json!({"id": uuid(id), "name": "Work", "link": link});
    let reply = api
        .call(ALLAN, Method::POST, "/v1/calendars", Some(calendar))
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

async fn change(api: &Api, id: u128, change: Value) {
    let path = format!("/v1/calendars/{}", uuid(id));
    let reply = api.call(ALLAN, Method::PATCH, &path, Some(change)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

async fn status(api: &Api, id: u128) -> (Value, Value) {
    let calendars = api.get(ALLAN, "/v1/calendars").await.body;
    let calendars = calendars.as_array().unwrap();
    let calendar = calendars.iter().find(|one| one["id"] == uuid(id)).unwrap();
    (calendar["updated_at"].clone(), calendar["problem"].clone())
}

async fn stored(pool: &PgPool, id: u128) -> Option<String> {
    let sealed: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT sealed_file FROM calendars WHERE id = $1")
            .bind(Uuid::from_u128(id))
            .fetch_one(pool)
            .await
            .unwrap();
    sealed.map(|sealed| {
        calendar_key()
            .open_file(
                &sealed,
                Uuid::from_u128(id).into(),
                Uuid::from_u128(ALLAN).into(),
            )
            .unwrap()
    })
}

async fn started(pool: &PgPool) -> (Api, CalendarHost, CalendarFetcher) {
    let api = Api::new(pool.clone()).await;
    let host = CalendarHost::start().await;
    let fetcher = CalendarFetcher::new(pool.clone(), calendar_key(), host.client());
    (api, host, fetcher)
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_calendar_is_fetched_at_once_and_then_every_fifteen_minutes(pool: PgPool) {
    let (api, host, fetcher) = started(&pool).await;
    host.answer("/a.ics", Answer::File(calendar_file("Standup")));
    add(&api, WORK, &on_host("/a.ics")).await;
    assert_eq!(status(&api, WORK).await, (Value::Null, Value::Null));
    for (now, requests) in [
        (MORNING, 1),
        ("2027-01-05T06:14:59Z", 0),
        ("2027-01-05T06:15:00Z", 1),
        ("2027-01-05T06:16:00Z", 0),
    ] {
        fetcher.fetch_due(at(now)).await.unwrap();
        assert_eq!(host.requests().len(), requests, "{now}");
    }
    assert_eq!(
        status(&api, WORK).await,
        (json!("2027-01-05T06:15:00Z"), Value::Null)
    );
    assert_eq!(stored(&pool, WORK).await, Some(calendar_file("Standup")));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_failed_fetch_keeps_the_last_good_copy_and_says_since_when(pool: PgPool) {
    let (api, host, fetcher) = started(&pool).await;
    host.answer("/a.ics", Answer::File(calendar_file("Standup")));
    add(&api, WORK, &on_host("/a.ics")).await;
    fetcher.fetch_due(at(MORNING)).await.unwrap();
    let cut_short = calendar_file("Half").replace("END:VCALENDAR\r\n", "");
    let after_a_warning = format!("Warning: slow\r\n{}", calendar_file("Late"));
    for (hour, (answer, problem)) in (7..).zip([
        (Answer::Status(404), "link_not_accepted"),
        (Answer::Status(503), "server_trouble"),
        (
            Answer::File("<html>Sign in</html>".into()),
            "not_a_calendar",
        ),
        (Answer::File(cut_short), "not_a_calendar"),
        (Answer::File(after_a_warning), "not_a_calendar"),
        (Answer::File(String::new()), "not_a_calendar"),
        (Answer::Never, "too_slow"),
    ]) {
        host.answer("/a.ics", answer);
        let now = format!("2027-01-05T{hour:02}:00:00Z");
        fetcher.fetch_due(at(&now)).await.unwrap();
        assert_eq!(status(&api, WORK).await, (json!(MORNING), json!(problem)));
        assert_eq!(stored(&pool, WORK).await, Some(calendar_file("Standup")));
    }
    host.answer("/a.ics", Answer::File(calendar_file("Lunch")));
    let later = "2027-01-05T20:00:00Z";
    fetcher.fetch_due(at(later)).await.unwrap();
    assert_eq!(status(&api, WORK).await, (json!(later), Value::Null));
    assert_eq!(stored(&pool, WORK).await, Some(calendar_file("Lunch")));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_slow_calendar_does_not_hold_up_the_others(pool: PgPool) {
    let (api, host, fetcher) = started(&pool).await;
    for number in 0..6 {
        host.answer(&format!("/slow{number}.ics"), Answer::Never);
        add(
            &api,
            WORK + 10 + number,
            &on_host(&format!("/slow{number}.ics")),
        )
        .await;
    }
    host.answer("/a.ics", Answer::File(calendar_file("Standup")));
    add(&api, FAMILY, &on_host("/a.ics")).await;
    let begun = Instant::now();
    let fetching = tokio::spawn(async move { fetcher.fetch_due(at(MORNING)).await });
    while status(&api, FAMILY).await.0.is_null() {
        assert!(begun.elapsed() < Duration::from_millis(1500));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    fetching.await.unwrap().unwrap();
    assert!(begun.elapsed() < Duration::from_secs(4));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_link_forgets_the_old_events_and_is_fetched_at_once(pool: PgPool) {
    let (api, host, fetcher) = started(&pool).await;
    host.answer("/a.ics", Answer::File(calendar_file("Old")));
    host.answer("/b.ics", Answer::File(calendar_file("New")));
    add(&api, WORK, &on_host("/a.ics")).await;
    fetcher.fetch_due(at(MORNING)).await.unwrap();
    change(&api, WORK, json!({"name": "Office"})).await;
    assert_eq!(stored(&pool, WORK).await, Some(calendar_file("Old")));
    change(&api, WORK, json!({"link": on_host("/b.ics")})).await;
    assert_eq!(stored(&pool, WORK).await, None);
    assert_eq!(status(&api, WORK).await, (Value::Null, Value::Null));
    fetcher.fetch_due(at(MORNING)).await.unwrap();
    assert_eq!(stored(&pool, WORK).await, Some(calendar_file("New")));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_link_changed_during_a_fetch_does_not_get_the_old_events(pool: PgPool) {
    let (api, host, fetcher) = started(&pool).await;
    host.answer("/a.ics", Answer::Never);
    add(&api, WORK, &on_host("/a.ics")).await;
    let fetching = tokio::spawn(async move { fetcher.fetch_due(at(MORNING)).await });
    while host.requests().is_empty() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    change(&api, WORK, json!({"link": on_host("/b.ics")})).await;
    fetching.await.unwrap().unwrap();
    assert_eq!(status(&api, WORK).await, (Value::Null, Value::Null));
}

#[tokio::test]
async fn addresses_inside_the_network_are_refused_by_name_number_and_redirect() {
    let host = CalendarHost::start().await;
    let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = host.address.port();
    host.name("home.example.test", "192.168.1.1:443".parse().unwrap());
    host.name("other.example.test", other.local_addr().unwrap());
    host.name("six.example.test", "[::1]:443".parse().unwrap());
    let client = host.client();
    for link in [
        "https://home.example.test/".to_owned(),
        "https://other.example.test/".to_owned(),
        "https://six.example.test/".to_owned(),
        format!("https://127.0.0.1:{port}/a.ics"),
        format!("https://2130706433:{port}/a.ics"),
        format!("https://0x7f.1:{port}/a.ics"),
        format!("https://[::ffff:127.0.0.1]:{port}/a.ics"),
        "https://[::1]/".to_owned(),
        "https://169.254.169.254/latest/meta-data".to_owned(),
    ] {
        let direct = client.fetch(&CalendarLink::new(&link).unwrap()).await;
        assert_eq!(direct, Err(Problem::NotPublic), "{link}");
        host.answer("/moved.ics", Answer::Redirect(link.clone()));
        let moved = CalendarLink::new(&on_host("/moved.ics")).unwrap();
        assert_eq!(
            client.fetch(&moved).await,
            Err(Problem::NotPublic),
            "{link}"
        );
    }
    assert!(host.requests().iter().all(|path| path == "/moved.ics"));
    let nobody_connected = tokio::time::timeout(Duration::from_millis(50), other.accept()).await;
    assert!(nobody_connected.is_err());
}

#[tokio::test]
async fn a_name_with_a_public_and_a_private_address_never_reaches_the_private_one() {
    let host = CalendarHost::start().await;
    let private = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    host.name("mixed.example.test", private.local_addr().unwrap());
    host.name("mixed.example.test", host.address);
    host.answer("/a.ics", Answer::File(calendar_file("Standup")));
    let link = CalendarLink::new("https://mixed.example.test/a.ics").unwrap();
    assert!(host.client().fetch(&link).await.is_ok());
    let nobody_connected = tokio::time::timeout(Duration::from_millis(50), private.accept()).await;
    assert!(nobody_connected.is_err());
}

#[tokio::test]
async fn redirects_are_followed_a_few_times_and_only_over_https() {
    let host = CalendarHost::start().await;
    let client = host.client();
    let fetch = async |path: &str| {
        let link = CalendarLink::new(&on_host(path)).unwrap();
        client.fetch(&link).await
    };
    host.answer("/a.ics", Answer::File(calendar_file("Standup")));
    host.answer("/1", Answer::Redirect("/2".into()));
    host.answer("/2", Answer::Redirect(on_host("/a.ics")));
    assert_eq!(fetch("/1").await, Ok(calendar_file("Standup")));
    host.answer("/loop", Answer::Redirect("/loop".into()));
    assert_eq!(fetch("/loop").await, Err(Problem::TooManyRedirects));
    let insecure = format!("http://calendar.example.test:{}/a.ics", host.address.port());
    host.answer("/insecure", Answer::Redirect(insecure));
    assert_eq!(fetch("/insecure").await, Err(Problem::UnsafeRedirect));
}

#[tokio::test]
async fn a_file_over_the_size_limit_is_dropped_while_it_arrives() {
    let host = CalendarHost::start().await;
    let filled_to = |size: usize| {
        let empty = calendar_file("").len();
        calendar_file(&"x".repeat(size - empty))
    };
    let link = CalendarLink::new(&on_host("/a.ics")).unwrap();
    host.answer("/a.ics", Answer::File(filled_to(LARGEST_FILE)));
    assert!(host.client().fetch(&link).await.is_ok());
    host.answer("/a.ics", Answer::File(filled_to(LARGEST_FILE + 1)));
    assert_eq!(host.client().fetch(&link).await, Err(Problem::TooLarge));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn fetching_never_logs_a_link(pool: PgPool) {
    let logged = everything_logged();
    let (api, host, fetcher) = started(&pool).await;
    host.answer(
        "/do-not-show-me/ok.ics",
        Answer::File(calendar_file("Standup")),
    );
    let elsewhere = on_host("/do-not-show-me/missing.ics");
    host.answer("/do-not-show-me/moved.ics", Answer::Redirect(elsewhere));
    host.answer("/do-not-show-me/slow.ics", Answer::Never);
    for (id, link) in (WORK..).zip([
        on_host("/do-not-show-me/ok.ics"),
        on_host("/do-not-show-me/moved.ics"),
        on_host("/do-not-show-me/slow.ics"),
        "https://unknown.example.test/do-not-show-me".to_owned(),
        "https://10.0.0.1/do-not-show-me".to_owned(),
    ]) {
        add(&api, id, &link).await;
    }
    fetcher.fetch_due(at(MORNING)).await.unwrap();
    let logged = logged.text();
    assert!(logged.contains("cannot fetch a calendar"));
    let ours = logged.lines().filter(|line| !line.contains("axum"));
    for line in ours {
        assert!(!line.contains("do-not-show-me"), "{line}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_link_sealed_with_another_key_is_reported_and_kept(pool: PgPool) {
    let (api, host, _) = started(&pool).await;
    add(&api, WORK, &on_host("/a.ics")).await;
    let other_key = server::CalendarKey::new(&"77".repeat(32)).unwrap();
    let fetcher = CalendarFetcher::new(pool.clone(), other_key, host.client());
    fetcher.fetch_due(at(MORNING)).await.unwrap();
    assert_eq!(
        status(&api, WORK).await,
        (Value::Null, json!("link_unreadable"))
    );
}

#[test]
fn only_addresses_on_the_public_internet_count_as_public() {
    for address in [
        "0.0.0.0",
        "10.1.2.3",
        "100.64.0.1",
        "100.127.255.255",
        "127.0.0.1",
        "169.254.169.254",
        "172.16.0.1",
        "172.31.255.255",
        "192.0.0.1",
        "192.0.2.1",
        "192.88.99.1",
        "192.168.0.1",
        "198.18.0.1",
        "198.19.255.255",
        "198.51.100.1",
        "203.0.113.1",
        "224.0.0.1",
        "240.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "::ffff:10.0.0.1",
        "::ffff:8.8.8.8",
        "::7f00:1",
        "64:ff9b::a00:1",
        "64:ff9b:1::1",
        "100::1",
        "2001::1",
        "2001:db8::1",
        "2002:a00:1::1",
        "3fff::1",
        "5f00::1",
        "fc00::1",
        "fd12:3456::1",
        "fe80::1",
        "fec0::1",
        "ff02::1",
    ] {
        assert!(!is_public(address.parse().unwrap()), "{address}");
    }
    for address in [
        "1.1.1.1",
        "100.63.255.255",
        "100.128.0.1",
        "172.15.0.1",
        "172.32.0.1",
        "192.0.1.1",
        "198.17.0.1",
        "198.20.0.1",
        "223.255.255.255",
        "2001:4860:4860::8888",
        "2606:4700::1111",
        "2a00:1450::1",
    ] {
        assert!(is_public(address.parse().unwrap()), "{address}");
    }
}
