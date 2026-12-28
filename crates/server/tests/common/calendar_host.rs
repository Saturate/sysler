use std::{
    collections::BTreeMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    extract::{Request, State},
    http::{Method, StatusCode, header::LOCATION},
    response::{IntoResponse, Response},
};
use jiff::Timestamp;
use reqwest::{
    Certificate,
    dns::{Addrs, Name, Resolve, Resolving},
};
use serde_json::json;
use server::{CalendarClient, CalendarFetcher, OutsideSettings};
use sqlx::PgPool;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        ServerConfig,
        crypto::aws_lc_rs,
        pki_types::{CertificateDer, PrivatePkcs8KeyDer, pem::PemObject},
    },
};

use super::{ALLAN, Api, calendar_key, issuer::ED25519_PKCS8_PREFIX, shared_home, uuid};

pub const WORK: u128 = 0x400;
pub const FAMILY: u128 = 0x401;
const CERTIFICATE: &[u8] = include_bytes!("example.test.pem");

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
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    answers: Mutex<BTreeMap<String, Answer>>,
    requests: Mutex<Vec<String>>,
    names: Mutex<BTreeMap<String, Vec<SocketAddr>>>,
}

pub fn calendar_file(title: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:1\r\nDTSTART:20270105T080000Z\r\nSUMMARY:{title}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    )
}

impl CalendarHost {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let shared = Arc::new(Shared::default());
        let app = Router::new().fallback(answer).with_state(shared.clone());
        let plain = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let behind = plain.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(plain, app).await });
        let tls = acceptor();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(pass_on(tls.clone(), stream, behind));
            }
        });
        let host = Self { address, shared };
        host.name("calendar.example.test", address);
        host
    }

    pub fn name(&self, name: &str, address: SocketAddr) {
        let mut names = self.shared.names.lock().unwrap();
        names.entry(name.to_owned()).or_default().push(address);
    }

    pub fn answer(&self, path: &str, answer: Answer) {
        let mut answers = self.shared.answers.lock().unwrap();
        answers.insert(path.to_owned(), answer);
    }

    pub fn requests(&self) -> Vec<String> {
        std::mem::take(&mut self.shared.requests.lock().unwrap())
    }

    pub fn client(&self) -> CalendarClient {
        CalendarClient::new(OutsideSettings {
            names: Arc::new(Names(self.shared.clone())),
            also_allowed: Some(self.address),
            only_certificate: Some(Certificate::from_pem(CERTIFICATE).unwrap()),
            time_limit: Duration::from_secs(2),
        })
        .unwrap()
    }
}

struct Names(Arc<Shared>);

impl Resolve for Names {
    fn resolve(&self, name: Name) -> Resolving {
        let found = self.0.names.lock().unwrap().get(name.as_str()).cloned();
        Box::pin(async move {
            let addresses: Addrs = Box::new(found.ok_or("no such name")?.into_iter());
            Ok(addresses)
        })
    }
}

fn acceptor() -> TlsAcceptor {
    let key = [ED25519_PKCS8_PREFIX.as_slice(), &[7; 32]].concat();
    let certificate = CertificateDer::from_pem_slice(CERTIFICATE).unwrap();
    let provider = Arc::new(aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], PrivatePkcs8KeyDer::from(key).into())
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

async fn pass_on(tls: TlsAcceptor, stream: TcpStream, to: SocketAddr) {
    let Ok(outside) = tls.accept(stream).await else {
        return;
    };
    let inside = TcpStream::connect(to).await.unwrap();
    let (mut from_client, mut to_client) = tokio::io::split(outside);
    let (mut from_app, mut to_app) = inside.into_split();
    tokio::spawn(async move {
        let mut buffer = [0; 8192];
        while let Ok(read @ 1..) = from_client.read(&mut buffer).await {
            if to_app.write_all(&buffer[..read]).await.is_err() {
                break;
            }
        }
    });
    let _ = tokio::io::copy(&mut from_app, &mut to_client).await;
    let _ = to_client.shutdown().await;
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
