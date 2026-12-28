#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

mod common;

use axum::http::StatusCode;
use common::{actions::*, *};
use domain::{Action, Role};
use serde_json::Value;
use sqlx::PgPool;

fn lowest_role(action: &Value) -> Role {
    match serde_json::from_value::<Action>(action.clone()).unwrap() {
        Action::RenameProject { .. }
        | Action::ArchiveProject { .. }
        | Action::SetUnassignedReminders { .. }
        | Action::SetWholeDayReminderTime { .. }
        | Action::SetMember { .. }
        | Action::RemoveMember { .. } => Role::Owner,
        _ => Role::Editor,
    }
}

async fn everything(api: &Api) -> Vec<Value> {
    let mut all = vec![api.get(ALLAN, "/v1/projects").await.body];
    for project in [HOME, GARDEN] {
        let path = format!("/v1/projects/{}/sync", uuid(project));
        all.push(api.get(ALLAN, &path).await.body);
    }
    all
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn the_permission_table_holds_for_every_action_over_rest(pool: PgPool) {
    let api = Api::new(pool).await;
    let mut actions = every_kind_of_action().into_iter().zip(1_u128..);
    for (create, id) in actions.by_ref().take(2) {
        api.must(ALLAN, id, create).await;
    }
    for (project, id) in [HOME, GARDEN].into_iter().zip([901, 902]) {
        api.must(ALLAN, id, share(project, EDITOR, "editor")).await;
        api.must(ALLAN, id + 10, share(project, VIEWER, "viewer"))
            .await;
    }
    for (action, id) in actions {
        let is_undo = action["type"] == "undo";
        let (hidden, refused) = if is_undo {
            (StatusCode::CONFLICT, StatusCode::CONFLICT)
        } else {
            (StatusCode::NOT_FOUND, StatusCode::FORBIDDEN)
        };
        let needs_owner = lowest_role(&action) == Role::Owner;
        let mut attempts = vec![(OUTSIDER, hidden), (VIEWER, refused)];
        if needs_owner {
            attempts.push((EDITOR, refused));
        }
        let before = everything(&api).await;
        for (actor, expected) in attempts {
            let reply = api.act(actor, 5000 + id, action.clone()).await;
            assert_eq!(reply.status, expected, "{actor:x} {action}");
        }
        assert_eq!(everything(&api).await, before, "{action}");
        let allowed = if needs_owner { ALLAN } else { EDITOR };
        api.must(allowed, id, action).await;
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn members_can_read_everything_and_outsiders_nothing(pool: PgPool) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 10, share(HOME, VIEWER, "viewer")).await;
    let project = format!("/v1/projects/{}", uuid(HOME));
    for path in [
        format!("{project}/tasks"),
        format!("{project}/sync"),
        format!("{project}/sync?after=1"),
        format!("/v1/tasks/{}", uuid(PLANTS)),
    ] {
        for (reader, expected) in [
            (ALLAN, StatusCode::OK),
            (PARTNER, StatusCode::OK),
            (VIEWER, StatusCode::OK),
            (OUTSIDER, StatusCode::NOT_FOUND),
        ] {
            assert_eq!(api.get(reader, &path).await.status, expected, "{path}");
        }
    }
    for path in ["/v1/projects", "/v1/search?q=plants"] {
        for (reader, expected) in [(PARTNER, 1), (VIEWER, 1), (OUTSIDER, 0)] {
            let found = api.get(reader, path).await.body;
            assert_eq!(found.as_array().unwrap().len(), expected, "{path}");
        }
    }
}

#[sqlx::test(migrator = "server::MIGRATOR")]
async fn search_never_returns_another_persons_private_task(pool: PgPool) {
    let api = shared_home(pool).await;
    api.must(ALLAN, 10, create_project(GARDEN, "Surprise"))
        .await;
    api.must(ALLAN, 11, create_task(GARDEN, SOIL, "Buy plants"))
        .await;
    let titles = async |user, query: &str| {
        let reply = api.get(user, &format!("/v1/search?q={query}")).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        let found = reply.body.as_array().unwrap().clone();
        found
            .iter()
            .map(|task| task["title"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(PARTNER, "plants").await, ["Water plants"]);
    assert_eq!(titles(PARTNER, "buy").await, [""; 0]);
    assert_eq!(
        titles(ALLAN, "PLANTS").await,
        ["Buy plants", "Water plants"]
    );
    assert_eq!(titles(ALLAN, "%25").await, [""; 0]);
    for query in ["", "?q", "?q=a&project=b"] {
        let reply = api.get(ALLAN, &format!("/v1/search{query}")).await;
        let expected = if query == "?q" { 200 } else { 400 };
        assert_eq!(reply.status.as_u16(), expected, "{query}");
    }
}
