#![allow(
    dead_code,
    reason = "each test file uses its own part of these helpers"
)]
#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

pub const ALLAN: u128 = 0xa;
pub const PARTNER: u128 = 0xb;
pub const STRANGER: u128 = 0xc;

pub const HOME: u128 = 0x100;
pub const PLANTS: u128 = 0x200;

pub fn uuid(n: u128) -> String {
    Uuid::from_u128(n).to_string()
}

#[derive(Clone)]
pub struct Api(Router);

pub struct Reply {
    pub status: StatusCode,
    pub body: Value,
}

impl Api {
    pub fn new(pool: PgPool) -> Self {
        Self(server::router(pool))
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.0.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes)));
        Reply { status, body }
    }

    pub async fn get(&self, user: u128, path: &str) -> Reply {
        let request = Request::get(path)
            .header("x-dev-user", uuid(user))
            .body(Body::empty())
            .unwrap();
        self.send(request).await
    }

    pub async fn act(&self, user: u128, id: u128, action: Value) -> Reply {
        self.post(user, json!({"id": uuid(id), "action": action}).to_string())
            .await
    }

    pub async fn post(&self, user: u128, body: String) -> Reply {
        let request = Request::post("/v1/actions")
            .header("x-dev-user", uuid(user))
            .header("content-type", "application/json")
            .body(Body::from(body))
            .unwrap();
        self.send(request).await
    }

    pub async fn must(&self, user: u128, id: u128, action: Value) -> Value {
        let reply = self.act(user, id, action).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    pub async fn task(&self, user: u128, task: u128) -> Reply {
        self.get(user, &format!("/v1/tasks/{}", uuid(task))).await
    }

    pub async fn tasks(&self, user: u128, project: u128) -> Vec<Value> {
        let path = format!("/v1/projects/{}/tasks", uuid(project));
        let reply = self.get(user, &path).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body.as_array().unwrap().clone()
    }
}

pub fn create_project(project: u128, name: &str) -> Value {
    json!({"type": "create_project", "project": uuid(project), "name": name})
}

pub fn share(project: u128, user: u128, role: &str) -> Value {
    json!({"type": "set_member", "project": uuid(project), "user": uuid(user), "role": role})
}

pub fn create_task(project: u128, task: u128, title: &str) -> Value {
    json!({"type": "create_task", "project": uuid(project), "task": uuid(task), "title": title})
}

pub fn rename(task: u128, seen: &str, to: &str) -> Value {
    json!({"type": "set_title", "task": uuid(task), "title": {"seen": seen, "to": to}})
}

pub fn set_due(task: u128, date: &str) -> Value {
    json!({
        "type": "set_due", "task": uuid(task), "applies_to": "this_occurrence",
        "due": {"seen": null, "to": {"date": date, "time": null, "zone": "Europe/Copenhagen"}},
    })
}

pub fn repeat_daily(task: u128) -> Value {
    json!({
        "type": "set_repeat", "task": uuid(task),
        "repeat": {"seen": null, "to": {"from": "due", "every": 1, "cadence": {"type": "daily"}}},
    })
}

pub fn complete(task: u128) -> Value {
    json!({"type": "complete_task", "task": uuid(task), "completed_at": "2026-12-01T12:00:00Z"})
}

pub async fn shared_home(pool: PgPool) -> Api {
    let api = Api::new(pool);
    api.must(ALLAN, 1, create_project(HOME, "Home")).await;
    api.must(ALLAN, 2, share(HOME, PARTNER, "editor")).await;
    api.must(ALLAN, 3, create_task(HOME, PLANTS, "Water plants"))
        .await;
    api
}
