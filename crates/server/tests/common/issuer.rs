use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    routing::get,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, dangerous::insecure_decode, encode, jwk::Jwk};
use serde_json::{Value, json};

pub const AUDIENCE: &str = "sysler-web";
pub const ED25519_PKCS8_PREFIX: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

#[derive(Clone)]
pub struct Signer {
    pub key_id: String,
    pub key: EncodingKey,
}

impl Signer {
    pub fn numbered(seed: u8) -> Self {
        let der = [ED25519_PKCS8_PREFIX.as_slice(), &[seed; 32]].concat();
        Self {
            key_id: format!("key-{seed}"),
            key: EncodingKey::from_ed_der(&der),
        }
    }

    pub fn jwk(&self) -> Value {
        let mut jwk = Jwk::from_encoding_key(&self.key, Algorithm::EdDSA).unwrap();
        jwk.common.key_id = Some(self.key_id.clone());
        serde_json::to_value(jwk).unwrap()
    }

    pub fn sign(&self, kind: Option<&str>, claims: &Value) -> String {
        let mut header = Header::new(Algorithm::EdDSA);
        header.kid = Some(self.key_id.clone());
        header.typ = kind.map(str::to_owned);
        encode(&header, claims, &self.key).unwrap()
    }
}

#[derive(Clone)]
pub struct TestIssuer {
    pub url: String,
    pub signer: Signer,
    served: Arc<Served>,
}

struct Served {
    url: String,
    keys: Mutex<Vec<Value>>,
    is_down: AtomicBool,
    is_stuck: AtomicBool,
    key_requests: AtomicUsize,
    people: Mutex<HashMap<String, Value>>,
    questions_about_people: AtomicUsize,
    pictures: Mutex<HashMap<String, Vec<u8>>>,
    picture_requests: AtomicUsize,
}

impl TestIssuer {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/auth/", listener.local_addr().unwrap());
        let signer = Signer::numbered(1);
        let key_of_an_unknown_type = json!({"kty": "AKP", "alg": "ML-DSA-65", "kid": "new"});
        let served = Arc::new(Served {
            url: url.clone(),
            keys: Mutex::new(vec![key_of_an_unknown_type, signer.jwk()]),
            is_down: AtomicBool::new(false),
            is_stuck: AtomicBool::new(false),
            key_requests: AtomicUsize::new(0),
            people: Mutex::default(),
            questions_about_people: AtomicUsize::new(0),
            pictures: Mutex::default(),
            picture_requests: AtomicUsize::new(0),
        });
        let app = Router::new()
            .route("/auth/.well-known/openid-configuration", get(discovery))
            .route("/auth/certs", get(certificates))
            .route("/auth/userinfo", get(person))
            .route("/auth/pictures/{picture}", get(picture))
            .with_state(served.clone());
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self {
            url,
            signer,
            served,
        }
    }

    pub fn publish(&self, signer: &Signer) {
        *self.served.keys.lock().unwrap() = vec![signer.jwk()];
    }

    pub fn go_down(&self) {
        self.served.is_down.store(true, Ordering::SeqCst);
    }

    pub fn stop_answering(&self) {
        self.served.is_stuck.store(true, Ordering::SeqCst);
    }

    pub fn answers_about(&self, subject: &str, answer: Value) {
        let mut people = self.served.people.lock().unwrap();
        people.insert(subject.to_owned(), answer);
    }

    pub fn questions_about_people(&self) -> usize {
        self.served.questions_about_people.load(Ordering::SeqCst)
    }

    pub fn has_picture(&self, id: &str, bytes: &[u8]) -> String {
        let mut pictures = self.served.pictures.lock().unwrap();
        pictures.insert(id.to_owned(), bytes.to_vec());
        format!("{}pictures/{id}", self.url)
    }

    pub fn picture_requests(&self) -> usize {
        self.served.picture_requests.load(Ordering::SeqCst)
    }

    pub fn key_requests(&self) -> usize {
        self.served.key_requests.load(Ordering::SeqCst)
    }

    pub fn claims(&self, subject: &str) -> Value {
        let now = jsonwebtoken::get_current_timestamp();
        json!({
            "iss": self.url, "aud": AUDIENCE, "sub": subject, "client_id": AUDIENCE,
            "iat": now, "nbf": now, "exp": now + 600,
            "scope": "openid sysler:read sysler:write sysler:share sysler:calendar", "email": format!("{subject}@example.test"),
            "email_verified": true,
        })
    }

    pub fn token(&self, claims: &Value) -> String {
        self.signer.sign(Some("at+jwt"), claims)
    }
}

async fn discovery(State(served): State<Arc<Served>>) -> Json<Value> {
    Json(json!({
        "issuer": served.url,
        "jwks_uri": format!("{}certs", served.url),
        "userinfo_endpoint": format!("{}userinfo", served.url),
    }))
}

async fn person(
    State(served): State<Arc<Served>>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    served.questions_about_people.fetch_add(1, Ordering::SeqCst);
    if served.is_stuck.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    let header = headers.get(AUTHORIZATION).ok_or(StatusCode::UNAUTHORIZED)?;
    let token = header.to_str().unwrap().strip_prefix("Bearer ").unwrap();
    let claims = insecure_decode::<Value>(token).unwrap().claims;
    let people = served.people.lock().unwrap();
    let answer = people.get(claims["sub"].as_str().unwrap()).cloned();
    answer.map(Json).ok_or(StatusCode::NOT_FOUND)
}

async fn picture(
    State(served): State<Arc<Served>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Vec<u8>, StatusCode> {
    served.picture_requests.fetch_add(1, Ordering::SeqCst);
    headers.get(AUTHORIZATION).ok_or(StatusCode::UNAUTHORIZED)?;
    let pictures = served.pictures.lock().unwrap();
    pictures.get(&id).cloned().ok_or(StatusCode::NOT_FOUND)
}

async fn certificates(State(served): State<Arc<Served>>) -> Result<Json<Value>, StatusCode> {
    served.key_requests.fetch_add(1, Ordering::SeqCst);
    if served.is_stuck.load(Ordering::SeqCst) {
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    if served.is_down.load(Ordering::SeqCst) {
        return Err(StatusCode::INTERNAL_SERVER_ERROR);
    }
    Ok(Json(json!({"keys": *served.keys.lock().unwrap()})))
}
