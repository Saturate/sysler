use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde_json::{Value, json};
use server::Push;
use web_push_native::{decrypt, p256::SecretKey};

use super::{Api, tls::Outside};

pub const PUSH_CONTACT: &str = "https://sysler.example.test";
pub const GOOGLE: &str = "fcm.googleapis.com";
pub const APPLE: &str = "web.push.apple.com";

#[derive(Clone)]
pub struct Device {
    pub host: &'static str,
    pub path: String,
    secret: SecretKey,
    auth: [u8; 16],
}

#[derive(Clone)]
pub struct FakePush {
    pub outside: Outside,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    devices: Mutex<BTreeMap<String, Device>>,
    answers: Mutex<BTreeMap<String, StatusCode>>,
    requests: Mutex<Vec<Delivery>>,
}

struct Delivery {
    path: String,
    headers: HeaderMap,
    body: Vec<u8>,
}

#[derive(Debug, PartialEq)]
pub struct Delivered {
    pub to: String,
    pub message: Value,
    pub topic: String,
    pub claims: Value,
}

pub fn push_key(digits: &str) -> String {
    digits.repeat(32)
}

pub fn push() -> Push {
    Push::new(
        &push_key("6b"),
        PUSH_CONTACT,
        server::OutsideSettings::default(),
    )
    .unwrap()
}

pub fn device(number: u8) -> Device {
    device_at(GOOGLE, number)
}

pub fn device_at(host: &'static str, number: u8) -> Device {
    Device {
        host,
        path: format!("/send/secret-of-device-{number}"),
        secret: SecretKey::from_slice(&[number; 32]).unwrap(),
        auth: [number; 16],
    }
}

impl Device {
    pub fn registration(&self) -> Value {
        let point = self.secret.public_key().to_sec1_bytes();
        json!({
            "endpoint": format!("https://{}{}", self.host, self.path),
            "keys": {"p256dh": base64url(&point), "auth": base64url(&self.auth)},
        })
    }

    pub async fn register(&self, api: &Api, user: u128) -> String {
        let reply = api
            .call(
                user,
                Method::PUT,
                "/v1/me/devices",
                Some(self.registration()),
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body["id"].as_str().unwrap().to_owned()
    }
}

impl FakePush {
    pub async fn start() -> Self {
        let shared = Arc::new(Shared::default());
        let app = Router::new().fallback(receive).with_state(shared.clone());
        let outside = Outside::serve(app).await;
        for host in [GOOGLE, APPLE] {
            outside.name(host, outside.address);
        }
        Self { outside, shared }
    }

    pub fn client(&self) -> Push {
        Push::new(&push_key("6b"), PUSH_CONTACT, self.outside.settings()).unwrap()
    }

    pub fn knows(&self, device: &Device) {
        let mut devices = self.shared.devices.lock().unwrap();
        devices.insert(device.path.clone(), device.clone());
    }

    pub fn answers(&self, device: &Device, status: u16) {
        let mut answers = self.shared.answers.lock().unwrap();
        answers.insert(device.path.clone(), StatusCode::from_u16(status).unwrap());
    }

    pub fn attempts(&self) -> usize {
        std::mem::take(&mut *self.shared.requests.lock().unwrap()).len()
    }

    pub fn take(&self, api_key: &str) -> Vec<Delivered> {
        let requests = std::mem::take(&mut *self.shared.requests.lock().unwrap());
        let devices = self.shared.devices.lock().unwrap();
        requests
            .into_iter()
            .map(|delivery| read(delivery, &devices, api_key))
            .collect()
    }

    pub fn titles(&self) -> Vec<(String, String)> {
        let requests = std::mem::take(&mut *self.shared.requests.lock().unwrap());
        let devices = self.shared.devices.lock().unwrap();
        requests
            .into_iter()
            .map(|delivery| {
                let message = opened(&delivery, &devices);
                (delivery.path, message["title"].as_str().unwrap().to_owned())
            })
            .collect()
    }
}

fn read(delivery: Delivery, devices: &BTreeMap<String, Device>, api_key: &str) -> Delivered {
    let header = |name: &str| delivery.headers[name].to_str().unwrap().to_owned();
    assert_eq!(header("content-encoding"), "aes128gcm");
    assert_eq!(header("urgency"), "high");
    assert!(header("ttl").parse::<u32>().unwrap() > 0);
    let pass = header("authorization");
    let pass = pass.strip_prefix("vapid t=").unwrap();
    let (token, key) = pass.split_once(", k=").unwrap();
    assert_eq!(key, api_key);
    let mut rules = Validation::new(Algorithm::ES256);
    rules.validate_exp = false;
    rules.validate_aud = false;
    let claims = decode::<Value>(token, &DecodingKey::from_ec_der(&unbase64url(key)), &rules);
    Delivered {
        message: opened(&delivery, devices),
        topic: header("topic"),
        claims: claims.unwrap().claims,
        to: delivery.path,
    }
}

fn opened(delivery: &Delivery, devices: &BTreeMap<String, Device>) -> Value {
    let device = &devices[&delivery.path];
    let message = decrypt(delivery.body.clone(), &device.secret, &device.auth).unwrap();
    serde_json::from_slice(&message).unwrap()
}

async fn receive(
    State(shared): State<Arc<Shared>>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> StatusCode {
    let path = uri.path().to_owned();
    let answer = shared.answers.lock().unwrap().get(&path).copied();
    shared.requests.lock().unwrap().push(Delivery {
        path,
        headers,
        body: body.to_vec(),
    });
    answer.unwrap_or(StatusCode::CREATED)
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub fn base64url(bytes: &[u8]) -> String {
    let bits: Vec<u8> = bytes
        .iter()
        .flat_map(|byte| (0..8).rev().map(move |bit| byte >> bit & 1))
        .collect();
    bits.chunks(6)
        .map(|six| {
            let digit = (0..6).fold(0, |sum, at| sum << 1 | six.get(at).copied().unwrap_or(0));
            char::from(DIGITS[usize::from(digit)])
        })
        .collect()
}

pub fn base64(bytes: &[u8]) -> String {
    let mut text = base64url(bytes).replace('-', "+").replace('_', "/");
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    text
}

fn unbase64url(text: &str) -> Vec<u8> {
    let bits: Vec<u8> = text
        .bytes()
        .map(|digit| DIGITS.iter().position(|known| *known == digit).unwrap())
        .flat_map(|digit| (0..6).rev().map(move |bit| (digit >> bit & 1) as u8))
        .collect();
    let bytes = bits.chunks_exact(8);
    bytes
        .map(|eight| eight.iter().fold(0, |sum, bit| sum << 1 | bit))
        .collect()
}
