#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use std::collections::BTreeMap;

use axum::http::StatusCode;
use common::{
    gate::{Gate, HELD},
    *,
};
use serde_json::{Value, json};
use sqlx::PgPool;

const GARDEN: u128 = 0x101;
const SECRET: u128 = 0x102;
const SLOW: u128 = 0x301;
const FAST: u128 = 0x302;

#[derive(Debug, Clone, PartialEq)]
struct Copy {
    sequence: i64,
    project: Value,
    tasks: BTreeMap<String, Value>,
}

#[derive(Debug, Clone)]
struct Client {
    user: u128,
    projects: BTreeMap<String, Copy>,
}

impl Client {
    fn new(user: u128) -> Self {
        Self {
            user,
            projects: BTreeMap::new(),
        }
    }

    async fn sync(&mut self, api: &Api) {
        let listed = api.get(self.user, "/v1/projects").await.body;
        let listed: Vec<String> = listed
            .as_array()
            .unwrap()
            .iter()
            .map(|project| project["id"].as_str().unwrap().to_owned())
            .collect();
        self.projects.retain(|id, _| listed.contains(id));
        for id in listed {
            self.pull(api, &id).await;
        }
    }

    async fn pull(&mut self, api: &Api, id: &str) -> Value {
        let after = match self.projects.get(id) {
            Some(copy) => format!("?after={}", copy.sequence),
            None => String::new(),
        };
        let reply = api
            .get(self.user, &format!("/v1/projects/{id}/sync{after}"))
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        let body = reply.body;
        let known = self
            .projects
            .remove(id)
            .filter(|_| body["is_snapshot"] == false);
        let mut tasks = known.map(|copy| copy.tasks).unwrap_or_default();
        for task in body["removed"].as_array().unwrap() {
            tasks.remove(task.as_str().unwrap());
        }
        for task in body["tasks"].as_array().unwrap() {
            tasks.insert(task["id"].as_str().unwrap().to_owned(), task.clone());
        }
        let copy = Copy {
            sequence: body["sequence"].as_i64().unwrap(),
            project: body["project"].clone(),
            tasks,
        };
        self.projects.insert(id.to_owned(), copy);
        body
    }

    fn titles(&self, project: u128) -> Vec<&str> {
        let copy = &self.projects[&uuid(project)];
        let mut titles: Vec<_> = copy
            .tasks
            .values()
            .map(|task| task["title"].as_str().unwrap())
            .collect();
        titles.sort_unstable();
        titles
    }
}

fn move_task(task: u128, from: u128, to: u128) -> Value {
    json!({
        "type": "move_task", "task": uuid(task),
        "project": {"seen": uuid(from), "to": uuid(to)},
    })
}

fn of_task(kind: &str, task: u128) -> Value {
    json!({"type": kind, "task": uuid(task)})
}

fn remove_member(project: u128, user: u128) -> Value {
    json!({"type": "remove_member", "project": uuid(project), "user": uuid(user)})
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn slow_transaction_is_not_skipped_by_a_syncing_client(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    let mut client = Client::new(PARTNER);
    client.sync(&api).await;
    let mut gate = Gate::holding_commits_that_mention_held(&pool).await;

    let slow = api.clone();
    let slow =
        tokio::spawn(async move { slow.act(ALLAN, 10, create_task(HOME, SLOW, HELD)).await });
    assert!(gate.wait_until_blocked(1).await);
    let fast = api.clone();
    let fast =
        tokio::spawn(async move { fast.act(PARTNER, 11, create_task(HOME, FAST, "Fast")).await });
    while !fast.is_finished() && !gate.wait_until_blocked(2).await {}
    client.sync(&api).await;
    gate.open().await;
    assert_eq!(slow.await.unwrap().status, StatusCode::OK);
    assert_eq!(fast.await.unwrap().status, StatusCode::OK);

    client.sync(&api).await;
    assert_eq!(client.titles(HOME), ["Fast", HELD, "Water plants"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_client_gets_only_what_changed_since_its_last_sync(pool: PgPool) {
    let api = shared_home(pool).await;
    let mut client = Client::new(PARTNER);
    let first = client.pull(&api, &uuid(HOME)).await;
    assert_eq!(first["is_snapshot"], true);
    assert_eq!(first["sequence"], 3);

    let nothing = client.pull(&api, &uuid(HOME)).await;
    assert_eq!(
        (&nothing["tasks"], &nothing["removed"]),
        (&json!([]), &json!([]))
    );
    assert_eq!(nothing["is_snapshot"], false);

    api.must(ALLAN, 10, create_task(HOME, FAST, "Buy soil"))
        .await;
    api.must(ALLAN, 10, create_task(HOME, FAST, "Buy soil"))
        .await;
    let news = client.pull(&api, &uuid(HOME)).await;
    assert_eq!(news["sequence"], 4);
    assert_eq!(news["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(news["tasks"][0]["title"], "Buy soil");
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn deleted_task_disappears_from_other_devices(pool: PgPool) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 10, create_task(HOME, FAST, "Mistake"))
        .await;
    let mut client = Client::new(PARTNER);
    client.sync(&api).await;

    api.must(ALLAN, 11, of_task("delete_task", PLANTS)).await;
    api.must(ALLAN, 12, json!({"type": "undo", "action": uuid(10)}))
        .await;
    let news = client.pull(&api, &uuid(HOME)).await;
    assert_eq!(news["removed"], json!([uuid(FAST)]));
    assert!(news["tasks"][0]["trashed_at"].is_string());
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn trash_older_than_thirty_days_is_removed_from_clients(pool: PgPool) {
    let api = shared_home(pool.clone()).await;
    let mut client = Client::new(PARTNER);
    client.sync(&api).await;
    api.must(ALLAN, 10, of_task("delete_task", PLANTS)).await;
    sqlx::query(
        "UPDATE tasks SET body = jsonb_set(body, '{trashed_at}', '\"2020-01-01T00:00:00Z\"')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let news = client.pull(&api, &uuid(HOME)).await;
    assert_eq!(news["removed"], json!([uuid(PLANTS)]));
    assert_eq!(
        Client::new(ALLAN).pull(&api, &uuid(HOME)).await["tasks"],
        json!([])
    );
    assert_eq!(api.task(ALLAN, PLANTS).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn sharing_gives_a_full_copy_and_unsharing_takes_it_away(pool: PgPool) {
    let api = shared_home(pool).await;
    let mut client = Client::new(STRANGER);
    client.sync(&api).await;
    assert!(client.projects.is_empty());

    api.must(ALLAN, 10, share(HOME, STRANGER, "viewer")).await;
    client.sync(&api).await;
    assert_eq!(client.titles(HOME), ["Water plants"]);

    api.must(ALLAN, 11, remove_member(HOME, STRANGER)).await;
    let path = format!("/v1/projects/{}/sync", uuid(HOME));
    let refused = api.get(STRANGER, &format!("{path}?after=4")).await;
    let missing = api
        .get(
            STRANGER,
            &format!("/v1/projects/{}/sync?after=4", uuid(0xdead)),
        )
        .await;
    assert_eq!(refused.status, StatusCode::NOT_FOUND);
    assert_eq!(refused.body, missing.body);

    api.must(ALLAN, 12, rename(PLANTS, "Water plants", "Water cactus"))
        .await;
    api.must(ALLAN, 13, share(HOME, STRANGER, "viewer")).await;
    client.pull(&api, &uuid(HOME)).await;
    assert_eq!(client.titles(HOME), ["Water cactus"]);
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn moving_a_task_away_does_not_reveal_where_it_went(pool: PgPool) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 10, create_project(SECRET, "Surprise party"))
        .await;
    let mut client = Client::new(PARTNER);
    client.sync(&api).await;

    api.must(ALLAN, 11, move_task(PLANTS, HOME, SECRET)).await;
    api.must(ALLAN, 12, rename(PLANTS, "Water plants", "Order cake"))
        .await;
    let news = client.pull(&api, &uuid(HOME)).await;
    assert_eq!(news["removed"], json!([uuid(PLANTS)]));
    assert_eq!(news["tasks"], json!([]));
    let text = news.to_string();
    assert!(
        !text.contains(&uuid(SECRET)) && !text.contains("cake"),
        "{text}"
    );
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn a_position_the_server_never_gave_out_gets_a_full_copy(pool: PgPool) {
    let api = shared_home(pool).await;
    let path = format!("/v1/projects/{}/sync", uuid(HOME));
    for after in ["0", "4", "-1", "9223372036854775807"] {
        let reply = api.get(ALLAN, &format!("{path}?after={after}")).await;
        assert_eq!(reply.body["is_snapshot"], true, "{after}");
        assert_eq!(reply.body["tasks"].as_array().unwrap().len(), 1, "{after}");
    }
    for query in ["after=x", "after=9223372036854775808", "before=1"] {
        let reply = api.get(ALLAN, &format!("{path}?{query}")).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(reply.body["error"], "invalid_request", "{query}");
    }
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u128) -> u128 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u128::from(self.0) % limit
    }
}

fn random_action(dice: &mut Dice, action: u128) -> Value {
    let project = [HOME, GARDEN, SECRET][usize::try_from(dice.below(3)).unwrap()];
    let other = [HOME, GARDEN, SECRET][usize::try_from(dice.below(3)).unwrap()];
    let task = 0x400 + dice.below(8);
    match dice.below(10) {
        0..=2 => create_task(project, task, "New"),
        3 => rename(task, "New", &format!("Name {action}")),
        4 => move_task(task, project, other),
        5 => of_task("delete_task", task),
        6 => of_task("restore_task", task),
        7 => json!({"type": "undo", "action": uuid(100 + dice.below(action - 99))}),
        8 => share(
            project,
            PARTNER,
            ["viewer", "editor"][usize::from(dice.below(2) == 0)],
        ),
        _ => remove_member(project, PARTNER),
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn clients_that_sync_at_different_times_end_up_the_same(pool: PgPool) {
    let api = Api::new(pool).await;
    for (id, project) in (1..).zip([HOME, GARDEN, SECRET]) {
        api.must(ALLAN, id, create_project(project, "Project"))
            .await;
    }
    let mut dice = Dice(0x5eed);
    let mut clients = [ALLAN, ALLAN, PARTNER, PARTNER].map(Client::new);
    let mut applied = 0;
    for action in 100..350 {
        let actor = [ALLAN, ALLAN, PARTNER][usize::try_from(dice.below(3)).unwrap()];
        let reply = api
            .act(actor, action, random_action(&mut dice, action))
            .await;
        applied += u32::from(reply.status == StatusCode::OK);
        for (client, patience) in clients.iter_mut().zip([3, 25, 4, 40]) {
            if dice.below(patience) == 0 {
                client.sync(&api).await;
            }
        }
    }
    assert!(applied > 80, "only {applied} actions were accepted");
    for client in &mut clients {
        client.sync(&api).await;
        let mut fresh = Client::new(client.user);
        fresh.sync(&api).await;
        assert_eq!(client.projects, fresh.projects);
    }
}
