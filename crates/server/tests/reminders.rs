#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::{collections::BTreeSet, time::Duration};

use axum::http::Method;
use common::{actions::GARDEN, ntfy::FakeNtfy, *};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use serde_json::{Value, json};
use server::{Ntfy, Reminders};
use sqlx::PgPool;
use uuid::Uuid;

const BINS: u128 = 0x300;
const ON_TIME: &str = "2027-01-05T06:30:00Z";

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn due(task: u128, date: &str, time: &str) -> Value {
    let to = json!({"date": date, "time": time, "zone": "Europe/Copenhagen"});
    json!({"type": "set_due", "task": uuid(task), "due": {"seen": null, "to": to}, "applies_to": "this_occurrence"})
}

fn remind(task: u128, nag_every: Option<u16>) -> Value {
    let to = json!({"minutes_before": 30, "nag_every_minutes": nag_every});
    json!({"type": "set_reminder", "task": uuid(task), "reminder": {"seen": null, "to": to}})
}

async fn home_with_reminder(pool: PgPool, nag_every: Option<u16>) -> (Api, FakeNtfy, Reminders) {
    let api = shared_home(pool.clone()).await;
    for (id, action) in (50..).zip([
        due(PLANTS, "2027-01-05", "08:00"),
        remind(PLANTS, nag_every),
        json!({"type": "set_assignee", "task": uuid(PLANTS), "user": uuid(ALLAN), "assigned": true}),
    ]) {
        api.must(ALLAN, id, action).await;
    }
    let ntfy = FakeNtfy::start().await;
    let reminders = Reminders::new(pool, ntfy.channels());
    (api, ntfy, reminders)
}

async fn topic(api: &Api, user: u128) -> String {
    let channel = api.get(user, "/v1/me/reminders").await.body;
    channel["ntfy"]["topic"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_reminder_fires_with_no_client_open(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    let soon = Timestamp::now() + SignedDuration::from_secs(1);
    let clock = TimeZone::UTC.to_datetime(soon);
    let to = json!({"date": clock.date(), "time": clock.time(), "zone": "UTC"});
    let set_due = json!({"type": "set_due", "task": uuid(PLANTS), "due": {"seen": null, "to": to}, "applies_to": "this_occurrence"});
    api.must(ALLAN, 50, set_due).await;
    let at_once = json!({"type": "set_reminder", "task": uuid(PLANTS), "reminder": {"seen": null, "to": {"minutes_before": 0}}});
    api.must(ALLAN, 51, at_once).await;
    let ntfy = FakeNtfy::start().await;
    tokio::spawn(Reminders::new(pool, ntfy.channels()).run(Duration::from_millis(50)));
    tokio::time::timeout(Duration::from_secs(20), ntfy.message_arrived())
        .await
        .unwrap();
    assert!(Timestamp::now() >= soon);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_reminder_names_the_task_its_project_and_when_it_is_due(pool: PgPool) {
    let (api, ntfy, mut reminders) = home_with_reminder(pool, None).await;
    reminders
        .send_due(at("2027-01-05T06:29:59Z"))
        .await
        .unwrap();
    assert_eq!(ntfy.take(), Vec::<Value>::new());
    reminders.send_due(at(ON_TIME)).await.unwrap();
    let expected = json!({
        "topic": topic(&api, ALLAN).await,
        "title": "Water plants",
        "message": "Due Tue 5 Jan at 08:00\nHome",
    });
    assert_eq!(ntfy.take(), [expected]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_reminder_is_in_the_language_the_person_picked(pool: PgPool) {
    let (api, ntfy, mut reminders) = home_with_reminder(pool, Some(10)).await;
    let danish = Some(json!({"language": "da"}));
    api.call(ALLAN, Method::PATCH, "/v1/me", danish).await;
    reminders.send_due(at(ON_TIME)).await.unwrap();
    let [on_time] = ntfy.take().try_into().unwrap();
    assert_eq!(on_time["title"], "Water plants");
    assert_eq!(on_time["message"], "Frist tirs. 5. jan. kl. 08:00\nHome");
    let later = at("2027-01-05T06:45:00Z");
    reminders.send_due(later).await.unwrap();
    assert_eq!(ntfy.titles(), ["Mangler stadig: Water plants"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_completed_or_deleted_task_sends_no_reminder(pool: PgPool) {
    let (api, ntfy, mut reminders) = home_with_reminder(pool, Some(10)).await;
    api.must(ALLAN, 60, complete(PLANTS)).await;
    reminders.send_due(at(ON_TIME)).await.unwrap();
    assert_eq!(ntfy.titles(), [""; 0]);

    api.must(
        ALLAN,
        61,
        json!({"type": "reopen_task", "task": uuid(PLANTS)}),
    )
    .await;
    api.must(
        ALLAN,
        62,
        json!({"type": "delete_task", "task": uuid(PLANTS)}),
    )
    .await;
    reminders.send_due(at(ON_TIME)).await.unwrap();
    assert_eq!(ntfy.titles(), [""; 0]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn moving_the_date_cancels_the_old_reminder_and_sends_the_new_one(pool: PgPool) {
    let (api, ntfy, mut reminders) = home_with_reminder(pool, None).await;
    api.must(ALLAN, 60, due(PLANTS, "2027-01-08", "08:00"))
        .await;
    reminders.send_due(at(ON_TIME)).await.unwrap();
    assert_eq!(ntfy.titles(), [""; 0]);
    reminders
        .send_due(at("2027-01-08T06:30:00Z"))
        .await
        .unwrap();
    assert_eq!(ntfy.titles(), ["Water plants"]);
    api.must(ALLAN, 61, due(PLANTS, "2027-01-09", "08:00"))
        .await;
    reminders
        .send_due(at("2027-01-09T06:30:00Z"))
        .await
        .unwrap();
    assert_eq!(ntfy.titles(), ["Water plants"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn after_downtime_one_late_reminder_is_sent_and_a_restart_does_not_repeat_it(pool: PgPool) {
    let (_, ntfy, mut reminders) = home_with_reminder(pool.clone(), None).await;
    for hour in ["12", "13"] {
        let now = at(&format!("2027-01-05T{hour}:00:00Z"));
        reminders.send_due(now).await.unwrap();
    }
    let mut restarted = Reminders::new(pool, ntfy.channels());
    restarted
        .send_due(at("2027-01-05T14:00:00Z"))
        .await
        .unwrap();
    assert_eq!(ntfy.titles(), ["Late: Water plants"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn nagging_repeats_until_the_task_is_done(pool: PgPool) {
    let (api, ntfy, mut reminders) = home_with_reminder(pool, Some(10)).await;
    for minute in 30..55 {
        let now = at(&format!("2027-01-05T06:{minute}:00Z"));
        reminders.send_due(now).await.unwrap();
    }
    let again = "Still open: Water plants";
    assert_eq!(ntfy.titles(), ["Water plants", again, again]);
    api.must(ALLAN, 60, complete(PLANTS)).await;
    reminders
        .send_due(at("2027-01-05T09:00:00Z"))
        .await
        .unwrap();
    assert_eq!(ntfy.titles(), [""; 0]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_reminder_survives_ntfy_being_down_without_flooding_it(pool: PgPool) {
    let (api, ntfy, mut reminders) = home_with_reminder(pool, None).await;
    api.must(ALLAN, 60, create_task(HOME, BINS, "Bins")).await;
    api.must(ALLAN, 61, due(BINS, "2027-01-05", "08:00")).await;
    api.must(ALLAN, 62, remind(BINS, None)).await;
    let assign =
        json!({"type": "set_assignee", "task": uuid(BINS), "user": uuid(ALLAN), "assigned": true});
    api.must(ALLAN, 63, assign).await;
    ntfy.set_down(true);
    let mut attempts = 0;
    for second in (0..60).step_by(10) {
        let now = at(&format!("2027-01-05T06:30:{second:02}Z"));
        reminders.send_due(now).await.unwrap();
        while let Ok(()) = tokio::time::timeout(Duration::ZERO, ntfy.message_arrived()).await {
            attempts += 1;
        }
    }
    assert_eq!(attempts, 2);
    ntfy.set_down(false);
    reminders
        .send_due(at("2027-01-05T06:32:00Z"))
        .await
        .unwrap();
    let sent: BTreeSet<_> = ntfy.titles().into_iter().collect();
    assert_eq!(sent, BTreeSet::from(["Bins".into(), "Water plants".into()]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_task_completed_while_another_reminder_is_being_sent_stays_quiet(pool: PgPool) {
    let (api, ntfy, mut reminders) = home_with_reminder(pool, None).await;
    api.must(ALLAN, 60, create_task(HOME, BINS, "Bins")).await;
    api.must(ALLAN, 61, due(BINS, "2027-01-05", "08:00")).await;
    api.must(ALLAN, 62, remind(BINS, None)).await;
    let assign =
        json!({"type": "set_assignee", "task": uuid(BINS), "user": uuid(ALLAN), "assigned": true});
    api.must(ALLAN, 63, assign).await;
    ntfy.hold_answers();
    let sending = tokio::spawn(async move { reminders.send_due(at(ON_TIME)).await });
    ntfy.message_arrived().await;
    let complete_both = async {
        api.must(ALLAN, 70, complete(PLANTS)).await;
        api.must(ALLAN, 71, complete(BINS)).await;
    };
    tokio::time::timeout(Duration::from_secs(3), complete_both)
        .await
        .unwrap();
    ntfy.answer();
    sending.await.unwrap().unwrap();
    assert_eq!(ntfy.take().len(), 1);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn reminders_reach_only_people_in_the_project_each_on_their_own_topic(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    for (id, action) in (50..).zip([
        share(HOME, VIEWER, "viewer"),
        share(HOME, EDITOR, "editor"),
        due(PLANTS, "2027-01-05", "08:00"),
        remind(PLANTS, None),
        create_project(GARDEN, "Surprise"),
        create_task(GARDEN, BINS, "Plan the party"),
        due(BINS, "2027-01-05", "08:00"),
        remind(BINS, None),
    ]) {
        api.must(ALLAN, id, action).await;
    }
    sqlx::query("UPDATE users SET kind = 'script' WHERE id = $1")
        .bind(Uuid::from_u128(EDITOR))
        .execute(&pool)
        .await
        .unwrap();
    let ntfy = FakeNtfy::start().await;
    let mut reminders = Reminders::new(pool, ntfy.channels());
    reminders.send_due(at(ON_TIME)).await.unwrap();
    let sent: BTreeSet<_> = ntfy
        .take()
        .into_iter()
        .map(|message| (message["topic"].to_string(), message["title"].to_string()))
        .collect();
    let (allan, partner) = (topic(&api, ALLAN).await, topic(&api, PARTNER).await);
    let expected = [
        (allan.clone(), "Water plants"),
        (allan, "Plan the party"),
        (partner, "Water plants"),
    ];
    let expected =
        expected.map(|(topic, title)| (json!(topic).to_string(), json!(title).to_string()));
    assert_eq!(sent, BTreeSet::from(expected));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_project_decides_when_and_whom_its_unassigned_tasks_remind(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    let due = json!({"date": "2027-01-05", "time": null, "zone": "Europe/Copenhagen"});
    let set_due = json!({"type": "set_due", "task": uuid(PLANTS), "due": {"seen": null, "to": due}, "applies_to": "this_occurrence"});
    api.must(ALLAN, 50, set_due).await;
    api.must(PARTNER, 51, remind(PLANTS, None)).await;
    let who = json!({"type": "set_unassigned_reminders", "project": uuid(HOME), "remind": {"seen": "everyone", "to": "whoever_set_it"}});
    api.must(ALLAN, 52, who).await;
    let time = json!({"type": "set_whole_day_reminder_time", "project": uuid(HOME), "time": {"seen": "09:00", "to": "17:00"}});
    api.must(ALLAN, 53, time).await;
    let ntfy = FakeNtfy::start().await;
    let mut reminders = Reminders::new(pool, ntfy.channels());
    reminders
        .send_due(at("2027-01-05T15:29:59Z"))
        .await
        .unwrap();
    assert_eq!(ntfy.titles(), [""; 0]);
    reminders
        .send_due(at("2027-01-05T15:30:00Z"))
        .await
        .unwrap();
    let topics: Vec<_> = ntfy
        .take()
        .into_iter()
        .map(|message| message["topic"].clone())
        .collect();
    assert_eq!(topics, [json!(topic(&api, PARTNER).await)]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_topic_is_unguessable_stays_the_same_and_is_shown_only_to_its_owner(pool: PgPool) {
    let api = shared_home(pool).await;
    let mine = topic(&api, ALLAN).await;
    assert_eq!(mine.len(), "sysler-".len() + 32);
    assert_eq!(topic(&api, ALLAN).await, mine);
    assert_ne!(topic(&api, PARTNER).await, mine);
    for path in ["/v1/people", "/v1/me", "/v1/projects"] {
        let seen = api.get(PARTNER, path).await.body.to_string();
        assert!(!seen.contains(&mine), "{path}");
    }
}

#[test]
fn ntfy_must_be_a_server_over_https_with_the_token_kept_out_of_the_address() {
    for url in [
        "http://ntfy.test/",
        "https://ntfy.test/topic",
        "https://me:secret@ntfy.test/",
        "https://ntfy.test/?auth=x",
        "ntfy",
    ] {
        assert!(Ntfy::new(url, None).is_err(), "{url}");
    }
    assert!(Ntfy::new("https://ntfy.test", None).is_ok());
}
