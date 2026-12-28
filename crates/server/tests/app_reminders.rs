#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use common::{
    logs::everything_logged,
    ntfy::FakeNtfy,
    push::{APPLE, Device, FakePush, PUSH_CONTACT, device, device_at, push_key},
    *,
};
use jiff::Timestamp;
use serde_json::{Value, json};
use server::{Channels, OutsideSettings, Push, Reminders};
use sqlx::PgPool;
use uuid::Uuid;

const ON_TIME: &str = "2027-01-05T06:30:00Z";
const LATER: &str = "2027-01-05T12:00:00Z";
const NOTHING: [(String, String); 0] = [];

struct Household {
    api: Api,
    ntfy: FakeNtfy,
    push: FakePush,
    reminders: Reminders,
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn titled(device: &Device, title: &str) -> (String, String) {
    (device.path.clone(), title.to_owned())
}

impl Household {
    async fn new(pool: PgPool) -> Self {
        let api = shared_home(pool.clone()).await;
        let due = json!({"date": "2027-01-05", "time": "08:00", "zone": "Europe/Copenhagen"});
        for (id, action) in (50..).zip([
            json!({"type": "set_due", "task": uuid(PLANTS), "due": {"seen": null, "to": due}, "applies_to": "this_occurrence"}),
            json!({"type": "set_reminder", "task": uuid(PLANTS), "reminder": {"seen": null, "to": {"minutes_before": 30}}}),
            json!({"type": "set_assignee", "task": uuid(PLANTS), "user": uuid(ALLAN), "assigned": true}),
        ]) {
            api.must(ALLAN, id, action).await;
        }
        let (ntfy, push) = (FakeNtfy::start().await, FakePush::start().await);
        let channels = Channels {
            ntfy: Some(ntfy.client()),
            push: Some(push.client()),
        };
        Self {
            api,
            ntfy,
            push,
            reminders: Reminders::new(pool, channels),
        }
    }

    async fn add(&self, user: u128, device: &Device) -> String {
        self.push.knows(device);
        device.register(&self.api, user).await
    }

    async fn remove(&self, user: u128, id: &str) -> StatusCode {
        let path = format!("/v1/me/devices/{id}");
        self.api
            .call(user, Method::DELETE, &path, None)
            .await
            .status
    }

    async fn use_ntfy(&self, user: u128, wanted: bool) {
        let change = Some(json!({"ntfy": wanted}));
        let reply = self
            .api
            .call(user, Method::PATCH, "/v1/me/reminders", change)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.body["ntfy"]["on"], wanted);
    }

    async fn channels(&self, user: u128) -> Value {
        self.api.get(user, "/v1/me/reminders").await.body
    }

    async fn send(&mut self, now: &str) {
        self.reminders.send_due(at(now)).await.unwrap();
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_device_gets_the_reminder_encrypted_for_it_alone(pool: PgPool) {
    let mut home = Household::new(pool).await;
    let (phone, laptop) = (device_at(APPLE, 1), device(2));
    home.add(ALLAN, &phone).await;
    home.add(ALLAN, &laptop).await;
    home.send("2027-01-05T06:29:59Z").await;
    assert_eq!(home.push.attempts(), 0);
    home.send(ON_TIME).await;
    let key = home.channels(ALLAN).await["app"]["key"].clone();
    let mut delivered = home.push.take(key.as_str().unwrap());
    delivered.sort_by(|a, b| a.to.cmp(&b.to));
    assert_eq!(delivered.len(), 2);
    for (delivered, device) in delivered.iter().zip([phone, laptop]) {
        assert_eq!(delivered.to, device.path);
        let expected = json!({
            "title": "Water plants",
            "body": "Due Tue 5 Jan at 08:00\nHome",
            "task": uuid(PLANTS),
        });
        assert_eq!(delivered.message, expected);
        assert_eq!(delivered.topic, uuid(PLANTS).replace('-', ""));
        let claims = &delivered.claims;
        assert_eq!(claims["aud"], format!("https://{}", device.host));
        assert_eq!(claims["sub"], PUSH_CONTACT);
        let valid_for = claims["exp"].as_i64().unwrap() - at(ON_TIME).as_second();
        assert!((1..=24 * 60 * 60).contains(&valid_for), "{valid_for}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_person_picks_ntfy_the_app_both_or_neither(pool: PgPool) {
    for (ntfy, app) in [(true, true), (true, false), (false, true), (false, false)] {
        sqlx::query("TRUNCATE users, projects, actions CASCADE")
            .execute(&pool)
            .await
            .unwrap();
        let mut home = Household::new(pool.clone()).await;
        let phone = device(1);
        if app {
            home.add(ALLAN, &phone).await;
        }
        home.use_ntfy(ALLAN, ntfy).await;
        home.send(ON_TIME).await;
        home.send(LATER).await;
        assert_eq!(home.ntfy.titles().len(), usize::from(ntfy), "{ntfy} {app}");
        assert_eq!(home.push.titles().len(), usize::from(app), "{ntfy} {app}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_retry_goes_only_to_the_channel_that_failed(pool: PgPool) {
    let mut home = Household::new(pool).await;
    let (phone, laptop) = (device(1), device(2));
    home.add(ALLAN, &phone).await;
    home.add(ALLAN, &laptop).await;
    home.push.answers(&laptop, 503);
    home.send(ON_TIME).await;
    home.send("2027-01-05T06:30:10Z").await;
    assert_eq!(home.ntfy.titles(), ["Water plants"]);
    let tried: BTreeSet<_> = home.push.titles().into_iter().collect();
    let title = "Water plants";
    assert_eq!(
        tried,
        BTreeSet::from([titled(&phone, title), titled(&laptop, title)])
    );
    home.push.answers(&laptop, 201);
    home.send("2027-01-05T06:31:00Z").await;
    assert_eq!(home.push.titles(), [titled(&laptop, title)]);
    assert_eq!(home.ntfy.titles(), [""; 0]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_new_device_is_not_told_what_the_person_already_heard(pool: PgPool) {
    let mut home = Household::new(pool).await;
    home.send(ON_TIME).await;
    assert_eq!(home.ntfy.titles().len(), 1);
    let (phone, laptop) = (device(1), device(2));
    let first = home.add(ALLAN, &phone).await;
    home.send(LATER).await;
    assert_eq!(home.push.titles(), NOTHING);

    home.use_ntfy(ALLAN, false).await;
    let due = |seen: &str, to: &str| {
        let day = |date: &str| json!({"date": date, "time": "08:00", "zone": "Europe/Copenhagen"});
        json!({"type": "set_due", "task": uuid(PLANTS), "due": {"seen": day(seen), "to": day(to)}, "applies_to": "this_occurrence"})
    };
    home.api
        .must(ALLAN, 60, due("2027-01-05", "2027-01-08"))
        .await;
    home.send("2027-01-08T06:30:00Z").await;
    assert_eq!(home.push.titles(), [titled(&phone, "Water plants")]);
    assert_eq!(home.remove(ALLAN, &first).await, StatusCode::NO_CONTENT);
    home.add(ALLAN, &laptop).await;
    home.use_ntfy(ALLAN, true).await;
    home.send("2027-01-08T12:00:00Z").await;
    assert_eq!(home.push.titles(), NOTHING);
    assert_eq!(home.ntfy.titles(), [""; 0]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_device_the_push_service_no_longer_knows_is_forgotten(pool: PgPool) {
    let mut home = Household::new(pool).await;
    let (gone, missing, kept) = (device(1), device(2), device(3));
    let mut ids = Vec::new();
    for device in [&gone, &missing, &kept] {
        ids.push(home.add(ALLAN, device).await);
    }
    home.push.answers(&gone, 410);
    home.push.answers(&missing, 404);
    home.push.answers(&kept, 403);
    home.send(ON_TIME).await;
    let left = home.channels(ALLAN).await["app"]["devices"].clone();
    assert_eq!(left, json!([ids[2]]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_removed_device_gets_nothing(pool: PgPool) {
    let mut home = Household::new(pool).await;
    let id = home.add(ALLAN, &device(1)).await;
    assert_eq!(home.remove(PARTNER, &id).await, StatusCode::NOT_FOUND);
    let theirs = home.channels(PARTNER).await["app"]["devices"].clone();
    assert_eq!(theirs, json!([]));
    assert_eq!(home.remove(ALLAN, &id).await, StatusCode::NO_CONTENT);
    assert_eq!(home.remove(ALLAN, &id).await, StatusCode::NOT_FOUND);
    home.send(ON_TIME).await;
    assert_eq!(home.push.attempts(), 0);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_browser_shows_only_the_reminders_of_who_used_it_last(pool: PgPool) {
    let mut home = Household::new(pool).await;
    let shared = device(1);
    let first = home.add(PARTNER, &shared).await;
    assert_eq!(home.add(PARTNER, &shared).await, first);
    assert_eq!(home.add(ALLAN, &shared).await, first);
    let devices = async |user: u128| {
        home.channels(user).await["app"]["devices"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!((devices(PARTNER).await, devices(ALLAN).await), (0, 1));
    home.add(PARTNER, &shared).await;
    home.send(ON_TIME).await;
    assert_eq!(home.push.attempts(), 0);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn only_addresses_of_known_push_services_are_accepted(pool: PgPool) {
    let api = shared_home(pool).await;
    let put = async |change: &dyn Fn(&mut Value)| {
        let mut registration = device(1).registration();
        change(&mut registration);
        api.call(ALLAN, Method::PUT, "/v1/me/devices", Some(registration))
            .await
    };
    for endpoint in [
        "http://fcm.googleapis.com/send/secret",
        "https://fcm.googleapis.com:8443/send/secret",
        "https://me:secret@fcm.googleapis.com/send",
        "https://fcm.googleapis.com.evil.test/secret",
        "https://evil.test/fcm.googleapis.com/secret",
        "https://evilpush.apple.com/secret",
        "https://notify.windows.com.evil.test/secret",
        "https://127.0.0.1/secret",
        "https://[::1]/secret",
        "https://ntfy.example.test/secret",
        "secret",
        "",
    ] {
        let reply = put(&|registration| registration["endpoint"] = json!(endpoint)).await;
        assert!(reply.status.is_client_error(), "{endpoint}");
        assert!(!reply.body.to_string().contains("secret"), "{}", reply.body);
    }
    for endpoint in [
        "https://fcm.googleapis.com/fcm/send/a:b",
        "https://updates.push.services.mozilla.com/wpush/v2/a",
        "https://web.push.apple.com/a",
        "https://wns2-db5p.notify.windows.com/w/?token=a",
    ] {
        let reply = put(&|registration| registration["endpoint"] = json!(endpoint)).await;
        assert_eq!(reply.status, StatusCode::OK, "{endpoint}: {}", reply.body);
    }
    for (key, wrong) in [
        ("p256dh", "AAAA"),
        ("p256dh", "not base64!"),
        ("auth", "AAAA"),
        ("auth", ""),
    ] {
        let reply = put(&|registration| registration["keys"][key] = json!(wrong)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{key} {wrong}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_push_service_name_that_points_inside_the_network_is_never_contacted(pool: PgPool) {
    let mut home = Household::new(pool.clone()).await;
    home.add(ALLAN, &device(1)).await;
    let settings = OutsideSettings {
        also_allowed: None,
        ..home.push.outside.settings()
    };
    let push = Push::new(&push_key("6b"), PUSH_CONTACT, settings).unwrap();
    let channels = Channels {
        ntfy: None,
        push: Some(push),
    };
    home.reminders = Reminders::new(pool, channels);
    home.send(ON_TIME).await;
    assert_eq!(home.push.attempts(), 0);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_person_can_have_twenty_devices(pool: PgPool) {
    let api = shared_home(pool).await;
    for number in 1..=20 {
        device(number).register(&api, ALLAN).await;
    }
    device(1).register(&api, ALLAN).await;
    device(21).register(&api, PARTNER).await;
    let one_more = Some(device(22).registration());
    let refused = api
        .call(ALLAN, Method::PUT, "/v1/me/devices", one_more)
        .await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_device_address_is_encrypted_and_never_logged(pool: PgPool) {
    let logged = everything_logged();
    let mut home = Household::new(pool.clone()).await;
    let (works, fails) = (device(1), device(2));
    let unreachable = device_at("updates.push.services.mozilla.com", 3);
    for device in [&works, &fails, &unreachable] {
        home.add(ALLAN, device).await;
    }
    home.push.answers(&fails, 500);
    home.send(ON_TIME).await;
    assert_eq!(home.push.attempts(), 2);
    let rows: Vec<(Uuid, Vec<u8>)> = sqlx::query_as("SELECT id, sealed_address FROM devices")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    for (_, sealed) in rows {
        assert!(!String::from_utf8_lossy(&sealed).contains("secret-of-device"));
    }
    let logged = logged.text();
    assert!(logged.contains("the push service answered 500"));
    assert!(logged.contains("no answer from the push service"));
    assert!(!logged.contains("secret-of-device"));
    for line in logged.lines() {
        assert!(!line.contains("vapid t="), "{line}");
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn choosing_where_reminders_go_needs_permission_to_write(pool: PgPool) {
    let api = shared_home(pool).await;
    let id = device(1).register(&api, ALLAN).await;
    let removed = format!("/v1/me/devices/{id}");
    for scope in ["sysler:read", "sysler:share"] {
        let mut claims = api.issuer.claims(&uuid(ALLAN));
        claims["scope"] = json!(scope);
        let token = api.issuer.token(&claims);
        for (method, path, body) in [
            (
                Method::PUT,
                "/v1/me/devices",
                Some(device(2).registration()),
            ),
            (Method::DELETE, removed.as_str(), None),
            (
                Method::PATCH,
                "/v1/me/reminders",
                Some(json!({"ntfy": false})),
            ),
        ] {
            let reply = api.call_with(&token, method, path, body).await;
            assert_eq!(reply.status, StatusCode::FORBIDDEN, "{scope} {path}");
        }
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_server_without_push_says_so(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    let api = api.with_channels(pool, Channels::default());
    let channels = api.get(ALLAN, "/v1/me/reminders").await.body;
    assert_eq!(channels, json!({"ntfy": null, "app": null}));
    let registration = Some(device(1).registration());
    let refused = api
        .call(ALLAN, Method::PUT, "/v1/me/devices", registration)
        .await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
}

#[test]
fn the_push_key_and_contact_are_checked_at_the_start() {
    let push =
        |key: &str, contact: &str| Push::new(key, contact, OutsideSettings::default()).is_ok();
    let key = push_key("6b");
    assert!(push(&key, "https://sysler.example.test"));
    assert!(push(&key, "mailto:someone@example.test"));
    assert!(!push(&key[2..], PUSH_CONTACT));
    assert!(!push("", PUSH_CONTACT));
    for contact in ["", "someone@example.test", "http://sysler.example.test"] {
        assert!(!push(&key, contact), "{contact}");
    }
}
