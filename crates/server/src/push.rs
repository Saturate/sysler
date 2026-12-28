use std::{collections::BTreeMap, fmt, sync::Arc};

use aws_lc_rs::{
    digest::{SHA256, digest},
    hkdf::{HKDF_SHA256, KeyType, Salt},
};
use domain::{DeviceId, TaskId, UserId};
use jiff::{SignedDuration, Timestamp};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use reqwest::{
    Client, Request, StatusCode, Url,
    header::{AUTHORIZATION, HeaderValue},
};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use utoipa::ToSchema;
use web_push_native::{
    WebPushBuilder,
    p256::{SecretKey, pkcs8::EncodePrivateKey},
};

use crate::{
    outside::OutsideSettings,
    sealing::{KEY_LENGTH, Seal, key_from},
};

const LONGEST_ADDRESS: usize = 2048;
const LONGEST_KEY: usize = 128;
const LONGEST_LINE: usize = 200;
const KEEP_TRYING_FOR: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);
const PASS_IS_VALID_FOR: SignedDuration = SignedDuration::from_hours(12);
const PASS_IS_USED_FOR: SignedDuration = SignedDuration::from_hours(11);

const EXACT_SERVICES: [&str; 2] = ["fcm.googleapis.com", "push.services.mozilla.com"];
const SERVICE_DOMAINS: [&str; 3] = [
    ".push.services.mozilla.com",
    ".notify.windows.com",
    ".push.apple.com",
];

#[derive(Clone)]
pub struct Push(Arc<Service>);

struct Service {
    http: Client,
    seal: Seal,
    signing_key: EncodingKey,
    public_key: String,
    contact: String,
    passes: Mutex<BTreeMap<String, Pass>>,
}

#[derive(Clone)]
struct Pass {
    made_at: Timestamp,
    header: HeaderValue,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, max_length = 2048, example = "https://fcm.googleapis.com/fcm/send/abc")]
pub struct DeviceAddress(Url);

#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewDevice {
    endpoint: DeviceAddress,
    keys: DeviceKeys,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct DeviceKeys {
    p256dh: DeviceKey,
    auth: DeviceKey,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "String", into = "String")]
#[schema(value_type = String, max_length = 128)]
struct DeviceKey(String);

pub struct SealedDevice {
    pub id: DeviceId,
    pub address: Vec<u8>,
}

#[derive(Serialize)]
pub struct Notification {
    pub title: String,
    pub body: String,
    pub task: TaskId,
}

#[derive(Serialize)]
struct Claims<'a> {
    aud: &'a str,
    exp: i64,
    sub: &'a str,
}

#[derive(Debug)]
pub enum InvalidPush {
    Key,
    Contact,
    HttpClient(reqwest::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidDevice {
    NotAPushService,
    Key,
    CannotSeal,
}

#[derive(Debug)]
pub enum NotPushed {
    DeviceIsGone,
    CannotOpenAddress,
    CannotPrepare,
    NoAnswer(reqwest::Error),
    Answered(StatusCode),
}

struct Length(usize);

impl KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

impl Push {
    pub fn new(key: &str, contact: &str, settings: OutsideSettings) -> Result<Self, InvalidPush> {
        let secret = key_from(key).ok_or(InvalidPush::Key)?;
        let is_web_or_mail =
            Url::parse(contact).is_ok_and(|contact| matches!(contact.scheme(), "https" | "mailto"));
        if !is_web_or_mail {
            return Err(InvalidPush::Contact);
        }
        let signing = derived(&secret, b"push signing").ok_or(InvalidPush::Key)?;
        let signing = SecretKey::from_slice(&signing).map_err(|_| InvalidPush::Key)?;
        let sealing = derived(&secret, b"device addresses").ok_or(InvalidPush::Key)?;
        let der = signing.to_pkcs8_der().map_err(|_| InvalidPush::Key)?;
        let time_limit = settings.time_limit;
        let http = settings
            .client()
            .user_agent("reminders")
            .timeout(time_limit)
            .build()
            .map_err(InvalidPush::HttpClient)?;
        Ok(Self(Arc::new(Service {
            http,
            seal: Seal::new(&sealing).ok_or(InvalidPush::Key)?,
            signing_key: EncodingKey::from_ec_der(der.as_bytes()),
            public_key: base64url(&signing.public_key().to_sec1_bytes()),
            contact: contact.to_owned(),
            passes: Mutex::default(),
        })))
    }

    pub(crate) fn public_key(&self) -> &str {
        &self.0.public_key
    }

    pub(crate) fn seal(
        &self,
        device: &NewDevice,
        owner: UserId,
    ) -> Result<SealedDevice, InvalidDevice> {
        let text = serde_json::to_string(device).map_err(|_| InvalidDevice::Key)?;
        serde_json::from_str::<WebPushBuilder>(&text).map_err(|_| InvalidDevice::Key)?;
        let id = device.endpoint.id();
        let address = self
            .0
            .seal
            .seal(&text, &belonging(id, owner))
            .map_err(|_| InvalidDevice::CannotSeal)?;
        Ok(SealedDevice { id, address })
    }

    pub(crate) async fn send(
        &self,
        device: &SealedDevice,
        owner: UserId,
        notification: &Notification,
        now: Timestamp,
    ) -> Result<(), NotPushed> {
        let request = self.request(device, owner, notification, now).await?;
        let response = self
            .0
            .http
            .execute(request)
            .await
            .map_err(|error| NotPushed::NoAnswer(error.without_url()))?;
        match response.status() {
            status if status.is_success() => Ok(()),
            StatusCode::NOT_FOUND | StatusCode::GONE => Err(NotPushed::DeviceIsGone),
            status => Err(NotPushed::Answered(status)),
        }
    }

    async fn request(
        &self,
        device: &SealedDevice,
        owner: UserId,
        notification: &Notification,
        now: Timestamp,
    ) -> Result<Request, NotPushed> {
        let address = self
            .0
            .seal
            .open(&device.address, &belonging(device.id, owner))
            .map_err(|_| NotPushed::CannotOpenAddress)?;
        let to: NewDevice =
            serde_json::from_str(&address).map_err(|_| NotPushed::CannotOpenAddress)?;
        let encrypting: WebPushBuilder =
            serde_json::from_str(&address).map_err(|_| NotPushed::CannotOpenAddress)?;
        let message = serde_json::to_vec(notification).map_err(|_| NotPushed::CannotPrepare)?;
        let request = encrypting
            .with_valid_duration(KEEP_TRYING_FOR)
            .build(message)
            .map_err(|_| NotPushed::CannotPrepare)?;
        let mut request = Request::try_from(request).map_err(|_| NotPushed::CannotPrepare)?;
        let replaces = notification.task.as_uuid().simple().to_string();
        let replaces = HeaderValue::try_from(replaces).map_err(|_| NotPushed::CannotPrepare)?;
        let pass = self.pass_for(&to.endpoint, now).await?;
        let headers = request.headers_mut();
        headers.insert("urgency", HeaderValue::from_static("high"));
        headers.insert("topic", replaces);
        headers.insert(AUTHORIZATION, pass);
        Ok(request)
    }

    async fn pass_for(
        &self,
        address: &DeviceAddress,
        now: Timestamp,
    ) -> Result<HeaderValue, NotPushed> {
        let service = address.0.origin().ascii_serialization();
        let mut passes = self.0.passes.lock().await;
        if let Some(pass) = passes.get(&service)
            && (SignedDuration::ZERO..PASS_IS_USED_FOR).contains(&now.duration_since(pass.made_at))
        {
            return Ok(pass.header.clone());
        }
        let claims = Claims {
            aud: &service,
            exp: now.as_second() + PASS_IS_VALID_FOR.as_secs(),
            sub: &self.0.contact,
        };
        let token = encode(&Header::new(Algorithm::ES256), &claims, &self.0.signing_key)
            .map_err(|_| NotPushed::CannotPrepare)?;
        let header = format!("vapid t={token}, k={}", self.0.public_key);
        let mut header = HeaderValue::try_from(header).map_err(|_| NotPushed::CannotPrepare)?;
        header.set_sensitive(true);
        let pass = Pass {
            made_at: now,
            header: header.clone(),
        };
        passes.insert(service, pass);
        Ok(header)
    }
}

impl Notification {
    pub fn new(title: &str, body: &str, task: TaskId) -> Self {
        Self {
            title: shortened(title),
            body: shortened(body),
            task,
        }
    }
}

impl DeviceAddress {
    fn new(address: &str) -> Result<Self, InvalidDevice> {
        if address.len() > LONGEST_ADDRESS {
            return Err(InvalidDevice::NotAPushService);
        }
        let url = Url::parse(address).map_err(|_| InvalidDevice::NotAPushService)?;
        let host = url.host_str().unwrap_or_default();
        let is_known = EXACT_SERVICES.contains(&host)
            || SERVICE_DOMAINS.iter().any(|domain| host.ends_with(domain));
        let has_no_login = url.username().is_empty() && url.password().is_none();
        if is_known && has_no_login && url.scheme() == "https" && url.port().is_none() {
            Ok(Self(url))
        } else {
            Err(InvalidDevice::NotAPushService)
        }
    }

    fn id(&self) -> DeviceId {
        let hash = digest(&SHA256, self.0.as_str().as_bytes());
        let mut bytes = [0; 16];
        for (byte, hashed) in bytes.iter_mut().zip(hash.as_ref()) {
            *byte = *hashed;
        }
        DeviceId::from(uuid::Builder::from_custom_bytes(bytes).into_uuid())
    }
}

fn derived(secret: &[u8; KEY_LENGTH], purpose: &[u8]) -> Option<[u8; KEY_LENGTH]> {
    let mut key = [0; KEY_LENGTH];
    Salt::new(HKDF_SHA256, b"sysler")
        .extract(secret)
        .expand(&[purpose], Length(KEY_LENGTH))
        .ok()?
        .fill(&mut key)
        .ok()?;
    Some(key)
}

fn belonging(device: DeviceId, owner: UserId) -> Vec<u8> {
    let (device, owner) = (device.as_uuid(), owner.as_uuid());
    [device.as_bytes().as_slice(), owner.as_bytes()].concat()
}

fn shortened(text: &str) -> String {
    match text.char_indices().nth(LONGEST_LINE) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

fn base64url(bytes: &[u8]) -> String {
    const DIGITS: [char; 64] = [
        'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R',
        'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j',
        'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '0', '1',
        '2', '3', '4', '5', '6', '7', '8', '9', '-', '_',
    ];
    bytes
        .chunks(3)
        .flat_map(|chunk| {
            let bits = (0..3).fold(0, |bits, at| {
                bits << 8 | usize::from(chunk.get(at).copied().unwrap_or(0))
            });
            [18, 12, 6, 0]
                .into_iter()
                .take(chunk.len() + 1)
                .map(move |shift| DIGITS[bits >> shift & 63])
        })
        .collect()
}

impl TryFrom<String> for DeviceAddress {
    type Error = InvalidDevice;

    fn try_from(address: String) -> Result<Self, InvalidDevice> {
        Self::new(&address)
    }
}

impl From<DeviceAddress> for String {
    fn from(address: DeviceAddress) -> Self {
        address.0.into()
    }
}

impl TryFrom<String> for DeviceKey {
    type Error = InvalidDevice;

    fn try_from(key: String) -> Result<Self, InvalidDevice> {
        if key.len() > LONGEST_KEY {
            return Err(InvalidDevice::Key);
        }
        Ok(Self(key))
    }
}

impl From<DeviceKey> for String {
    fn from(key: DeviceKey) -> Self {
        key.0
    }
}

impl fmt::Display for InvalidPush {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Key => "PUSH_KEY must be 64 hexadecimal digits, as from: openssl rand -hex 32",
            Self::Contact => {
                "PUSH_CONTACT must start with https:// or mailto:, and is sent to push services"
            }
            Self::HttpClient(_) => "cannot set up the HTTP client",
        })
    }
}

impl std::error::Error for InvalidPush {}

impl fmt::Display for InvalidDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAPushService => "the endpoint is not at a push service this server knows",
            Self::Key => "the keys of the device are not valid",
            Self::CannotSeal => "cannot encrypt the address of a device",
        })
    }
}

impl std::error::Error for InvalidDevice {}

impl fmt::Display for NotPushed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeviceIsGone => f.write_str("the push service no longer knows the device"),
            Self::CannotOpenAddress => {
                f.write_str("cannot decrypt the address of a device, was PUSH_KEY changed?")
            }
            Self::CannotPrepare => f.write_str("cannot prepare the message to a device"),
            Self::NoAnswer(error) => write!(f, "no answer from the push service: {error}"),
            Self::Answered(status) => write!(f, "the push service answered {status}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64url_matches_the_examples_of_rfc_4648_without_padding() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg"),
            ("fooba", "Zm9vYmE"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64url(bytes.as_bytes()), text);
        }
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn the_longest_message_fits_what_push_services_accept() {
        let widest = "\u{1}".repeat(5000);
        let task = TaskId::from(uuid::Uuid::from_u128(1));
        let notification = Notification::new(&widest, &widest, task);
        let message = serde_json::to_vec(&notification).unwrap_or_default();
        assert!((1..3900).contains(&message.len()), "{}", message.len());
    }
}
