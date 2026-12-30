#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

use axum::http::{Method, StatusCode};
use common::{
    actions::{GARDEN, every_kind_of_action},
    calendar_host::with_calendars,
    push::device,
    *,
};
use jiff::Timestamp;
use serde_json::{Value, json};
use server::{Everything, ImportError};
use sqlx::PgPool;
use uuid::Uuid;

const LAST_COMPLETION: u128 = 0x990;

async fn lived_in(pool: PgPool) -> Api {
    let api = Api::new(pool).await;
    for (id, action) in (1..).zip(every_kind_of_action()) {
        api.must(ALLAN, id, action).await;
    }
    let task = create_task(HOME, 0x900, "Bins");
    api.must(ALLAN, 0x980, task).await;
    let completion = json!({"type": "complete_task", "task": uuid(0x900), "completed_at": "2027-01-05T08:00:00Z"});
    api.must(PARTNER, LAST_COMPLETION, completion).await;
    api
}

async fn wipe(pool: &PgPool) {
    sqlx::query("TRUNCATE users, projects, tasks, actions, calendars CASCADE")
        .execute(pool)
        .await
        .unwrap();
}

async fn exported(pool: &PgPool) -> Value {
    let mut file = Vec::new();
    let everything = Everything::export(pool).await.unwrap();
    everything.write(&mut file).unwrap();
    serde_json::from_slice(&file).unwrap()
}

async fn import(pool: &PgPool, file: &Value) -> Result<(), ImportError> {
    let everything = Everything::read(file.to_string().as_bytes())?;
    everything.import(pool, Timestamp::now()).await
}

async fn seen_by(api: &Api, user: u128) -> Vec<Value> {
    let mut seen = vec![api.get(user, "/v1/me").await.body];
    for project in [HOME, GARDEN] {
        let path = format!("/v1/projects/{}/tasks", uuid(project));
        seen.push(api.get(user, &path).await.body);
    }
    let mut download = api.get(user, "/v1/export").await.body;
    download["exported_at"] = Value::Null;
    seen.push(download);
    seen
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn export_wipe_and_import_gives_the_same_data(pool: PgPool) {
    let api = lived_in(pool.clone()).await;
    let reminded = json!({"about": "2027-01-05T08:00:00Z", "at": "2027-01-05T08:00:01Z"});
    sqlx::query("INSERT INTO reminders_sent (task_id, user_id, last) VALUES ($1, $2, $3)")
        .bind(Uuid::from_u128(PLANTS))
        .bind(Uuid::from_u128(ALLAN))
        .bind(reminded)
        .execute(&pool)
        .await
        .unwrap();
    let theme = Some(json!({"theme": "clementine", "language": "da"}));
    api.call(ALLAN, Method::PATCH, "/v1/me", theme).await;
    let name = Some(json!({"name": "Tine"}));
    api.call(PARTNER, Method::PUT, "/v1/me/name", name).await;
    let before = exported(&pool).await;
    let mut seen = Vec::new();
    for user in [ALLAN, PARTNER, STRANGER] {
        seen.push(seen_by(&api, user).await);
    }
    wipe(&pool).await;
    import(&pool, &before).await.unwrap();
    assert_eq!(exported(&pool).await, before);
    for (user, seen) in [ALLAN, PARTNER, STRANGER].into_iter().zip(seen) {
        assert_eq!(seen_by(&api, user).await, seen);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn undo_and_resending_still_work_after_an_import(pool: PgPool) {
    let api = lived_in(pool.clone()).await;
    let file = exported(&pool).await;
    wipe(&pool).await;
    import(&pool, &file).await.unwrap();
    let again = api
        .act(ALLAN, 0x980, create_task(HOME, 0x900, "Bins"))
        .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    let undo = json!({"type": "undo", "action": uuid(LAST_COMPLETION)});
    api.must(PARTNER, 0x991, undo.clone()).await;
    let bins = api.task(ALLAN, 0x900).await.body;
    assert_eq!(bins["status"]["state"], "open");
    let twice = api.act(PARTNER, 0x992, undo).await;
    assert_ne!(twice.status, StatusCode::OK);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn import_refuses_a_database_that_is_not_empty(pool: PgPool) {
    let api = lived_in(pool.clone()).await;
    let file = exported(&pool).await;
    let refused = import(&pool, &file).await;
    assert!(matches!(refused, Err(ImportError::NotEmpty)));
    assert_eq!(exported(&pool).await, file);
    wipe(&pool).await;
    api.get(ALLAN, "/v1/me").await;
    let refused = import(&pool, &file).await;
    assert!(matches!(refused, Err(ImportError::NotEmpty)));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_file_that_is_damaged_changes_nothing(pool: PgPool) {
    lived_in(pool.clone()).await;
    let file = exported(&pool).await;
    wipe(&pool).await;
    let empty = exported(&pool).await;
    let changed = |change: fn(&mut Value)| {
        let mut file = file.clone();
        change(&mut file);
        file
    };
    let damaged = [
        json!({"hello": "world"}),
        changed(|file| file["sysler_export"] = json!(2)),
        changed(|file| file["users"] = json!([])),
        changed(|file| file["projects"] = json!([])),
        changed(|file| file["tasks"][0]["title"] = json!("")),
        changed(|file| file["extra"] = json!([])),
    ];
    for file in damaged {
        assert!(import(&pool, &file).await.is_err());
        assert_eq!(exported(&pool).await, empty);
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_app_that_was_ahead_of_the_backup_gets_everything_again(pool: PgPool) {
    let api = lived_in(pool.clone()).await;
    let file = exported(&pool).await;
    api.must(ALLAN, 0x993, create_task(HOME, 0x901, "After the backup"))
        .await;
    let sync = format!("/v1/projects/{}/sync", uuid(HOME));
    let ahead = api.get(ALLAN, &sync).await.body["sequence"].clone();
    wipe(&pool).await;
    import(&pool, &file).await.unwrap();
    for id in 0x994..0x99c {
        api.must(ALLAN, id, create_task(HOME, id, "New")).await;
    }
    let reply = api.get(ALLAN, &format!("{sync}?after={ahead}")).await.body;
    assert_eq!(reply["is_snapshot"], true);
    let next = api
        .get(ALLAN, &format!("{sync}?after={}", reply["sequence"]))
        .await
        .body;
    assert_eq!(next["is_snapshot"], false);
    assert_eq!(next["tasks"], json!([]));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn no_file_holds_a_calendar_link_or_where_reminders_are_sent(pool: PgPool) {
    let api = with_calendars(pool.clone()).await;
    let id = device(1).register(&api, ALLAN).await;
    let topic = api.get(ALLAN, "/v1/me/reminders").await.body["ntfy"]["topic"].clone();
    let everything = exported(&pool).await.to_string();
    let mine = api.get(ALLAN, "/v1/export").await.body;
    for file in [everything, mine.to_string()] {
        assert!(!file.contains(topic.as_str().unwrap()));
        assert!(!file.contains(&id) && !file.contains("device"));
        assert!(!file.contains("calendar.example.test") && !file.contains("sealed"));
    }
    assert_eq!(mine["calendars"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_download_never_holds_another_persons_private_project(pool: PgPool) {
    let api = with_calendars(pool).await;
    api.must(ALLAN, 50, create_project(GARDEN, "Surprise"))
        .await;
    api.must(ALLAN, 51, create_task(GARDEN, 0x900, "Buy a ring"))
        .await;
    let rename = rename(0x900, "Buy a ring", "Buy cake");
    api.must(ALLAN, 52, rename).await;
    let to_home = json!({"type": "move_task", "task": uuid(0x900), "project": {"seen": uuid(GARDEN), "to": uuid(HOME)}});
    api.must(ALLAN, 53, to_home.clone()).await;
    let away = json!({"type": "move_task", "task": uuid(0x900), "project": {"seen": uuid(HOME), "to": uuid(GARDEN)}});
    api.must(ALLAN, 54, away).await;
    api.must(ALLAN, 55, to_home).await;
    let theirs = api.get(PARTNER, "/v1/export").await.body;
    let text = theirs.to_string();
    assert!(text.contains("Buy cake") && text.contains(&uuid(HOME)));
    for hidden in ["Surprise", "Buy a ring", &uuid(GARDEN), "work"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
    assert_eq!(theirs["people"].as_array().unwrap().len(), 2);
    assert_eq!(theirs["calendars"], json!([]));

    let mine = api.get(ALLAN, "/v1/export").await.body.to_string();
    assert!(mine.contains("Surprise") && mine.contains("Buy a ring"));
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_download_has_calendars_only_with_their_permission(pool: PgPool) {
    let api = with_calendars(pool).await;
    let mut claims = api.issuer.claims(&uuid(ALLAN));
    claims["scope"] = json!("sysler:read");
    let token = api.issuer.token(&claims);
    let download = api.get_with(&token, "/v1/export").await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(download.body["calendars"], Value::Null);
}

async fn command(pool: &PgPool, argument: &str, input: &[u8]) -> Output {
    let name: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(pool)
        .await
        .unwrap();
    let mut url: reqwest::Url = std::env::var("DATABASE_URL").unwrap().parse().unwrap();
    url.set_path(&name);
    let input = input.to_vec();
    let mut command = Command::new(env!("CARGO_BIN_EXE_server"));
    command
        .arg(argument)
        .env_clear()
        .env("DATABASE_URL", url.as_str())
        .env("RUST_LOG", "debug")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    tokio::task::spawn_blocking(move || {
        let mut running = command.spawn().unwrap();
        let _ = running.stdin.take().unwrap().write_all(&input);
        running.wait_with_output().unwrap()
    })
    .await
    .unwrap()
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_commands_need_only_a_database_and_keep_the_log_out_of_the_file(pool: PgPool) {
    lived_in(pool.clone()).await;
    let file = command(&pool, "export", b"").await;
    assert!(file.status.success());
    let before = exported(&pool).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&file.stdout).unwrap(),
        before
    );
    let refused = command(&pool, "import", &file.stdout).await;
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("not empty"));
    wipe(&pool).await;
    let imported = command(&pool, "import", &file.stdout).await;
    assert!(imported.status.success());
    assert_eq!(exported(&pool).await, before);
    assert!(!command(&pool, "improt", b"").await.status.success());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn an_export_holds_the_newest_reminder_of_all_channels_once(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    let id = device(1).register(&api, ALLAN).await;
    let sent = |at: &str| json!({"about": "2027-01-05T08:00:00Z", "at": at});
    for (device, at) in [
        (None, "2027-01-05T08:00:01Z"),
        (Some(id), "2027-01-05T09:00:00Z"),
    ] {
        sqlx::query("INSERT INTO reminders_sent (task_id, user_id, device_id, last) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::from_u128(PLANTS))
            .bind(Uuid::from_u128(ALLAN))
            .bind(device.map(|id| id.parse::<Uuid>().unwrap()))
            .bind(sent(at))
            .execute(&pool)
            .await
            .unwrap();
    }
    let file = exported(&pool).await;
    let expected =
        json!([{"task": uuid(PLANTS), "user": uuid(ALLAN), "last": sent("2027-01-05T09:00:00Z")}]);
    assert_eq!(file["reminders_sent"], expected);
}
