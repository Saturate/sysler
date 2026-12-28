use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use axum::{Json, Router, extract::State, http::HeaderMap, http::StatusCode, routing::post};
use serde_json::Value;
use server::{Channels, Ntfy};
use tokio::sync::Semaphore;

pub const NTFY_TOKEN: &str = "tk_test";

#[derive(Clone)]
pub struct FakeNtfy {
    pub url: String,
    shared: Arc<Shared>,
}

struct Shared {
    messages: Mutex<Vec<Value>>,
    is_down: AtomicBool,
    may_answer: Semaphore,
    arrived: Semaphore,
}

impl FakeNtfy {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let shared = Arc::new(Shared {
            messages: Mutex::default(),
            is_down: AtomicBool::new(false),
            may_answer: Semaphore::new(1000),
            arrived: Semaphore::new(0),
        });
        let app = Router::new()
            .route("/", post(receive))
            .with_state(shared.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self { url, shared }
    }

    pub fn client(&self) -> Ntfy {
        Ntfy::new(&self.url, Some(NTFY_TOKEN.to_owned())).unwrap()
    }

    pub fn channels(&self) -> Channels {
        Channels {
            ntfy: Some(self.client()),
            push: None,
        }
    }

    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut self.shared.messages.lock().unwrap())
    }

    pub fn titles(&self) -> Vec<String> {
        let titles = self.take().into_iter();
        titles
            .map(|message| message["title"].as_str().unwrap().to_owned())
            .collect()
    }

    pub fn set_down(&self, is_down: bool) {
        self.shared.is_down.store(is_down, Ordering::SeqCst);
    }

    pub fn hold_answers(&self) {
        self.shared.may_answer.forget_permits(1000);
    }

    pub fn answer(&self) {
        self.shared.may_answer.add_permits(1000);
    }

    pub async fn message_arrived(&self) {
        self.shared.arrived.acquire().await.unwrap().forget();
    }
}

async fn receive(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(message): Json<Value>,
) -> StatusCode {
    if headers["authorization"] != format!("Bearer {NTFY_TOKEN}") {
        return StatusCode::UNAUTHORIZED;
    }
    shared.arrived.add_permits(1);
    shared.may_answer.acquire().await.unwrap().forget();
    if shared.is_down.load(Ordering::SeqCst) {
        return StatusCode::INTERNAL_SERVER_ERROR;
    }
    shared.messages.lock().unwrap().push(message);
    StatusCode::OK
}
