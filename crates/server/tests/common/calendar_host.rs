use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    extract::{Request, State},
    http::{Method, StatusCode, header::LOCATION},
    response::{IntoResponse, Response},
};
use jiff::Timestamp;
use serde_json::json;
use server::{CalendarClient, CalendarFetcher};
use sqlx::PgPool;

use super::{ALLAN, Api, calendar_key, shared_home, tls::Outside, uuid};

pub const WORK: u128 = 0x400;
pub const FAMILY: u128 = 0x401;

#[derive(Clone)]
pub enum Answer {
    File(String),
    Redirect(String),
    Status(u16),
    Never,
}

#[derive(Clone)]
pub struct CalendarHost {
    pub address: SocketAddr,
    outside: Outside,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    answers: Mutex<BTreeMap<String, Answer>>,
    requests: Mutex<Vec<String>>,
}

pub fn calendar_file(title: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART:20270105T080000Z\r\nSUMMARY:{title}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

impl CalendarHost {
    pub async fn start() -> Self {
        let shared = Arc::new(Shared::default());
        let app = Router::new().fallback(answer).with_state(shared.clone());
        let outside = Outside::serve(app).await;
        let address = outside.address;
        let host = Self {
            address,
            outside,
            shared,
        };
        host.name("calendar.example.test", address);
        host
    }

    pub fn name(&self, name: &str, address: SocketAddr) {
        self.outside.name(name, address);
    }

    pub fn answer(&self, path: &str, answer: Answer) {
        let mut answers = self.shared.answers.lock().unwrap();
        answers.insert(path.to_owned(), answer);
    }

    pub fn requests(&self) -> Vec<String> {
        std::mem::take(&mut self.shared.requests.lock().unwrap())
    }

    pub fn client(&self) -> CalendarClient {
        CalendarClient::new(self.outside.settings()).unwrap()
    }
}

async fn answer(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    shared.requests.lock().unwrap().push(path.clone());
    let answer = shared.answers.lock().unwrap().get(&path).cloned();
    match answer {
        Some(Answer::File(text)) => text.into_response(),
        Some(Answer::Redirect(to)) => (StatusCode::FOUND, [(LOCATION, to)]).into_response(),
        Some(Answer::Status(status)) => StatusCode::from_u16(status).unwrap().into_response(),
        Some(Answer::Never) => std::future::pending().await,
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn with_calendars(pool: PgPool) -> Api {
    let private = calendar_file("Doctor").replace("SUMMARY", "CLASS:PRIVATE\r\nSUMMARY");
    with_files(pool, calendar_file("Standup"), private).await
}

pub async fn with_files(pool: PgPool, work: String, family: String) -> Api {
    let api = shared_home(pool.clone()).await;
    let host = CalendarHost::start().await;
    host.answer("/work.ics", Answer::File(work));
    host.answer("/family.ics", Answer::File(family));
    for (id, name, shared) in [(WORK, "work", false), (FAMILY, "family", true)] {
        let link = format!("https://calendar.example.test/{name}.ics");
        let calendar = json!({"id": uuid(id), "name": name, "link": link, "shared": shared});
        let added = api
            .call(ALLAN, Method::POST, "/v1/calendars", Some(calendar))
            .await;
        assert_eq!(added.status, StatusCode::OK, "{}", added.body);
    }
    let fetcher = CalendarFetcher::new(pool, calendar_key(), host.client());
    fetcher.fetch_due(Timestamp::now()).await.unwrap();
    api
}
