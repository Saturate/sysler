#![allow(
    dead_code,
    reason = "each test file uses its own part of these helpers"
)]
#![allow(clippy::unwrap_used, reason = "a broken fixture should fail the test")]

pub mod actions;
pub mod app;
pub mod calendar_host;
pub mod gate;
pub mod issuer;
pub mod logs;
pub mod ntfy;
pub mod push;
pub mod tls;

use std::time::Duration;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode},
};
use issuer::{AUDIENCE, TestIssuer};
use serde_json::{Value, json};
use server::{CalendarKey, Channels, KeyRefresh, McpUrl, Ntfy, SignIn, TrustedIssuer};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

pub const ALLAN: u128 = 0xa;
pub const PARTNER: u128 = 0xb;
pub const STRANGER: u128 = 0xc;
pub const EDITOR: u128 = 0xd;
pub const VIEWER: u128 = 0xe;
pub const OUTSIDER: u128 = 0xf;

pub const NTFY_URL: &str = "https://ntfy.example.test/";
pub const MCP_URL: &str = "http://localhost:8080/mcp";

pub const HOME: u128 = 0x100;
pub const PLANTS: u128 = 0x200;

pub fn uuid(n: u128) -> String {
    Uuid::from_u128(n).to_string()
}

#[derive(Clone)]
pub struct Api {
    router: Router,
    pub issuer: TestIssuer,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

pub fn calendar_key() -> CalendarKey {
    CalendarKey::new(&"5a".repeat(32)).unwrap()
}

pub fn eager() -> KeyRefresh {
    KeyRefresh {
        retry_after: Duration::ZERO,
        ..KeyRefresh::default()
    }
}

fn routes(pool: PgPool, issuer: &TestIssuer, refresh: KeyRefresh, channels: Channels) -> Router {
    let trusted = TrustedIssuer::new(&issuer.url, [AUDIENCE]).unwrap();
    let mcp_url = McpUrl::new(MCP_URL).unwrap();
    let sign_in = SignIn::new(vec![trusted], mcp_url, refresh).unwrap();
    server::router(pool, sign_in, channels, calendar_key())
}

impl Api {
    pub async fn new(pool: PgPool) -> Self {
        let issuer = TestIssuer::start().await;
        for user in [ALLAN, PARTNER, STRANGER, EDITOR, VIEWER, OUTSIDER] {
            sqlx::query("INSERT INTO users (id, issuer, kind, external_id, label) VALUES ($1, $2, 'person', $3, $3)")
                .bind(Uuid::from_u128(user))
                .bind(&issuer.url)
                .bind(uuid(user))
                .execute(&pool)
                .await
                .unwrap();
        }
        Self::with_issuer(pool, issuer, eager())
    }

    pub fn with_issuer(pool: PgPool, issuer: TestIssuer, refresh: KeyRefresh) -> Self {
        let channels = Channels {
            ntfy: Some(Ntfy::new(NTFY_URL, None).unwrap()),
            push: Some(push::push()),
        };
        Self {
            router: routes(pool, &issuer, refresh, channels),
            issuer,
        }
    }

    pub fn with_channels(self, pool: PgPool, channels: Channels) -> Self {
        let router = routes(pool, &self.issuer, eager(), channels);
        self.served_by(router)
    }

    pub fn served_by(self, router: Router) -> Self {
        Self { router, ..self }
    }

    pub fn token(&self, user: u128) -> String {
        self.issuer.token(&self.issuer.claims(&uuid(user)))
    }

    pub async fn get_with(&self, token: &str, path: &str) -> Reply {
        let request = Request::get(path)
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        self.send(request).await
    }

    pub async fn act_with(&self, token: &str, id: u128, action: Value) -> Reply {
        let request = Request::post("/v1/actions")
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(Body::from(
                json!({"id": uuid(id), "action": action}).to_string(),
            ))
            .unwrap();
        self.send(request).await
    }

    pub async fn call(&self, user: u128, method: Method, path: &str, body: Option<Value>) -> Reply {
        self.call_with(&self.token(user), method, path, body).await
    }

    pub async fn call_with(
        &self,
        token: &str,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Reply {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("Bearer {token}"))
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        self.send(request).await
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes)));
        Reply {
            status,
            headers,
            body,
        }
    }

    pub async fn get(&self, user: u128, path: &str) -> Reply {
        let request = Request::get(path)
            .header("authorization", format!("Bearer {}", self.token(user)))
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
            .header("authorization", format!("Bearer {}", self.token(user)))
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

pub fn move_task(task: u128, from: u128, to: u128) -> Value {
    json!({
        "type": "move_task", "task": uuid(task),
        "project": {"seen": uuid(from), "to": uuid(to)},
    })
}

pub fn complete(task: u128) -> Value {
    json!({"type": "complete_task", "task": uuid(task), "completed_at": "2026-12-01T12:00:00Z"})
}

pub async fn shared_home(pool: PgPool) -> Api {
    let api = Api::new(pool).await;
    api.must(ALLAN, 1, create_project(HOME, "Home")).await;
    api.must(ALLAN, 2, share(HOME, PARTNER, "editor")).await;
    api.must(ALLAN, 3, create_task(HOME, PLANTS, "Water plants"))
        .await;
    api
}
